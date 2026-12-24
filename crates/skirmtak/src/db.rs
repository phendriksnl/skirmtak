//! SQLite-opslag (ingebakken, geen aparte databaseserver): gebruikers, certificaten, apparaten,
//! CoT-geschiedenis, bestanden (data packages), sessies en API-tokens.

use anyhow::{bail, Context};
use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use rusqlite::{params, Connection, OptionalExtension};
pub use skirmtak_api::{CertRow, Eud, FileRow, SpelerProfiel, User};
use std::path::Path;
use std::sync::{Arc, Mutex};

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
-- WAL + NORMAL: geen fsync per commit, wel crashbestendig (hooguit de laatste commits weg bij stroomuitval).
PRAGMA synchronous = NORMAL;
PRAGMA busy_timeout = 5000;
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS sos_taken (
 id INTEGER PRIMARY KEY AUTOINCREMENT, bron TEXT NOT NULL, groepen TEXT NOT NULL,
 naam TEXT NOT NULL, soort TEXT NOT NULL, sinds TEXT NOT NULL,
 laatste INTEGER NOT NULL, vervalt INTEGER NOT NULL, annulering INTEGER NOT NULL,
 bevestigd TEXT, bevestigd_op TEXT, afgerond TEXT, afgerond_op TEXT
);
CREATE INDEX IF NOT EXISTS sos_bron ON sos_taken(bron,id);
CREATE INDEX IF NOT EXISTS sos_open ON sos_taken(id) WHERE annulering=0 AND afgerond IS NULL;
CREATE TABLE IF NOT EXISTS wallboard_projecten (
    id   INTEGER PRIMARY KEY CHECK (id = 1),
    data TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS speler_status (
    username TEXT PRIMARY KEY,
    status   TEXT NOT NULL DEFAULT 'actief',
    sinds    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
CREATE TABLE IF NOT EXISTS evenement_koppelingen (
    host  TEXT PRIMARY KEY,
    regel TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS checklists (
    id             INTEGER PRIMARY KEY AUTOINCREMENT,
    tekst          TEXT NOT NULL,
    klaar          INTEGER NOT NULL DEFAULT 0,
    bijgewerkt_door TEXT NOT NULL DEFAULT '',
    bijgewerkt_op  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
CREATE TABLE IF NOT EXISTS users (
    username   TEXT PRIMARY KEY,
    password   TEXT NOT NULL,
    role       TEXT NOT NULL DEFAULT 'user',      -- user | admin
    groups     TEXT NOT NULL DEFAULT '',          -- komma-lijst; leeg = __ANON__
    active     INTEGER NOT NULL DEFAULT 1,
    created    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
CREATE TABLE IF NOT EXISTS certs (
    serial     TEXT PRIMARY KEY,                  -- hex
    username   TEXT NOT NULL,
    uid        TEXT,
    issued     TEXT NOT NULL,
    expires    TEXT NOT NULL,
    revoked    TEXT                               -- tijdstip van intrekken
);
CREATE TABLE IF NOT EXISTS euds (
    uid        TEXT PRIMARY KEY,
    callsign   TEXT,
    username   TEXT,
    device     TEXT, os TEXT, platform TEXT, version TEXT,
    team       TEXT, role TEXT,
    lat REAL, lon REAL,
    last_seen  TEXT,
    connected  INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS cot (
    id         INTEGER PRIMARY KEY,
    uid        TEXT NOT NULL,
    type       TEXT NOT NULL,
    callsign   TEXT,
    sender     TEXT,
    lat REAL, lon REAL,
    time       TEXT,
    received   TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now')),
    xml        TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS cot_uid ON cot(uid, id);
CREATE INDEX IF NOT EXISTS cot_received ON cot(received);
CREATE TABLE IF NOT EXISTS files (
    hash       TEXT PRIMARY KEY,                  -- sha256 hex
    name       TEXT NOT NULL,
    mime       TEXT NOT NULL,
    size       INTEGER NOT NULL,
    uploader   TEXT,
    creator_uid TEXT,
    keywords   TEXT NOT NULL DEFAULT '',
    tool       TEXT NOT NULL DEFAULT 'public',    -- public | private
    created    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
CREATE TABLE IF NOT EXISTS sessions (
    token      TEXT PRIMARY KEY,
    username   TEXT NOT NULL,
    expires    TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS koppelcodes (
    hash       TEXT PRIMARY KEY,                  -- sha256 van de code
    username   TEXT NOT NULL,
    expires    INTEGER NOT NULL,                  -- unix-tijd
    uses       INTEGER NOT NULL                   -- nog over
);
CREATE TABLE IF NOT EXISTS api_tokens (
    hash       TEXT PRIMARY KEY,                  -- sha256 van het token
    name       TEXT NOT NULL,
    created    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
CREATE TABLE IF NOT EXISTS speler_profielen (
    username     TEXT PRIMARY KEY,
    display      TEXT NOT NULL DEFAULT '',
    bio          TEXT NOT NULL DEFAULT '',
    replica      TEXT NOT NULL DEFAULT '',
    rol_voorkeur TEXT NOT NULL DEFAULT '',
    avatar_url   TEXT NOT NULL DEFAULT '',
    avatar_kleur TEXT NOT NULL DEFAULT '#f2a541',
    publiek      INTEGER NOT NULL DEFAULT 0,
    updated      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
CREATE TABLE IF NOT EXISTS account_aanvragen (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    username   TEXT NOT NULL UNIQUE,
    naam       TEXT NOT NULL DEFAULT '',
    opmerking  TEXT NOT NULL DEFAULT '',
    team       TEXT NOT NULL DEFAULT '',
    status     TEXT NOT NULL DEFAULT 'open',
    created    TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
CREATE TABLE IF NOT EXISTS rol_rechten (
    rol        TEXT PRIMARY KEY,
    rechten    TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS todo_items (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    titel        TEXT NOT NULL,
    beschrijving TEXT NOT NULL DEFAULT '',
    auteur       TEXT NOT NULL DEFAULT '',
    categorie    TEXT NOT NULL DEFAULT 'idee',
    status       TEXT NOT NULL DEFAULT 'open',
    created      TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ','now'))
);
"#;

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
}

pub fn hash_password(pw: &str) -> anyhow::Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Ok(Argon2::default().hash_password(pw.as_bytes(), &salt).map_err(|e| anyhow::anyhow!("{e}"))?.to_string())
}

fn verify_hash(pw: &str, hash: &str) -> bool {
    PasswordHash::new(hash).map(|h| Argon2::default().verify_password(pw.as_bytes(), &h).is_ok()).unwrap_or(false)
}

fn split_groups(s: &str) -> Vec<String> {
    s.split(',').map(str::trim).filter(|g| !g.is_empty()).map(str::to_string).collect()
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// De kijkersrol heet intern (database, API) `kijker`; `viewer` wordt ook geaccepteerd.
fn rol_intern(rol: &str) -> &str {
    if rol == "viewer" {
        "kijker"
    } else {
        rol
    }
}

impl Db {
    pub fn open(path: &Path) -> anyhow::Result<Db> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        let conn = Connection::open(path).with_context(|| format!("database {}", path.display()))?;
        conn.execute_batch(SCHEMA)?;
        let _ = conn.execute("ALTER TABLE speler_profielen ADD COLUMN publiek INTEGER NOT NULL DEFAULT 0", []);
        Ok(Db { conn: Arc::new(Mutex::new(conn)) })
    }

    /// Directe toegang voor modules met eigen tabellen (team).
    pub fn met<R>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<R>) -> anyhow::Result<R> {
        let c = self.conn.lock().unwrap();
        Ok(f(&c)?)
    }

    #[cfg(test)]
    pub fn memory() -> Db {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        Db { conn: Arc::new(Mutex::new(conn)) }
    }

    fn c(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    // ---------- gebruikers ----------

    pub fn add_user(&self, username: &str, password: &str, role: &str, groups: &[String]) -> anyhow::Result<()> {
        valid_username(username)?;
        let role = rol_intern(role);
        if !matches!(role, "user" | "kijker" | "team_lead" | "marshal" | "admin" | "server_admin") {
            bail!("rol moet user, admin of kijker zijn");
        }
        if self.user(username).is_some() {
            bail!("die gebruikersnaam bestaat al");
        }
        let h = hash_password(password)?;
        self.c()
            .execute(
                "INSERT INTO users(username,password,role,groups) VALUES(?1,?2,?3,?4)",
                params![username, h, role, groups.join(",")],
            )
            .map_err(|e| anyhow::anyhow!("creating user {username}: {e}"))?;
        Ok(())
    }

    pub fn set_password(&self, username: &str, password: &str) -> anyhow::Result<()> {
        let h = hash_password(password)?;
        let n = self.c().execute("UPDATE users SET password=?2 WHERE username=?1", params![username, h])?;
        if n == 0 {
            bail!("onbekende gebruiker");
        }
        Ok(())
    }

    pub fn update_user(&self, username: &str, role: Option<&str>, groups: Option<&[String]>, active: Option<bool>) -> anyhow::Result<()> {
        let c = self.c();
        if let Some(r) = role {
            let r = rol_intern(r);
            if !matches!(r, "user" | "kijker" | "team_lead" | "marshal" | "admin" | "server_admin") {
                bail!("rol moet user, admin of kijker zijn");
            }
            c.execute("UPDATE users SET role=?2 WHERE username=?1", params![username, r])?;
        }
        if let Some(g) = groups {
            c.execute("UPDATE users SET groups=?2 WHERE username=?1", params![username, g.join(",")])?;
        }
        if let Some(a) = active {
            c.execute("UPDATE users SET active=?2 WHERE username=?1", params![username, a])?;
        }
        Ok(())
    }

    /// Gebruikersnaam wijzigen, overal tegelijk (certificaten, apparaten, sessies, koppelcodes, bestanden,
    /// team): gekoppelde telefoons blijven werken (het certificaat wordt op serienummer opgezocht).
    pub fn rename_user(&self, oud: &str, nieuw: &str) -> anyhow::Result<()> {
        valid_username(nieuw)?;
        if oud == nieuw {
            return Ok(());
        }
        let mut g = self.c();
        let tx = g.transaction()?;
        if tx.query_row("SELECT 1 FROM users WHERE username=?1", params![nieuw], |_| Ok(())).optional()?.is_some() {
            bail!("die gebruikersnaam bestaat al");
        }
        if tx.execute("UPDATE users SET username=?2 WHERE username=?1", params![oud, nieuw])? == 0 {
            bail!("onbekende gebruiker");
        }
        let kolommen = [
            ("certs", "username"),
            ("euds", "username"),
            ("sessions", "username"),
            ("koppelcodes", "username"),
            ("files", "uploader"),
            ("skirm_stemmen", "username"),
            ("skirm_stemmen", "rijdt_mee"),
            ("skirm_rijders", "username"),
        ];
        for (t, k) in kolommen {
            if let Err(e) = tx.execute(&format!("UPDATE {t} SET {k}=?2 WHERE {k}=?1"), params![oud, nieuw]) {
                if !e.to_string().contains("no such table") {
                    return Err(e.into());
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Federatie: alle accounts met wachtwoord-hash (centrale kant).
    pub fn users_met_hash(&self) -> Vec<(String, String, String, String, bool)> {
        let c = self.c();
        let mut st = c.prepare("SELECT username,password,role,groups,active FROM users ORDER BY username").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).unwrap().flatten().collect()
    }

    /// Federatie: account van de centrale server overnemen (veldkant), met hash.
    pub fn sync_user(&self, username: &str, hash: &str, role: &str, groups: &str, active: bool) -> anyhow::Result<()> {
        valid_username(username)?;
        self.c().execute(
            "INSERT INTO users(username,password,role,groups,active) VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(username) DO UPDATE SET password=excluded.password, role=excluded.role, groups=excluded.groups, active=excluded.active",
            params![username, hash, role, groups, active],
        )?;
        Ok(())
    }

    /// Federatie: certificaat van de centrale server overnemen (veldkant).
    pub fn sync_cert(&self, r: &CertRow) -> anyhow::Result<()> {
        self.c().execute(
            "INSERT OR REPLACE INTO certs(serial,username,uid,issued,expires,revoked) VALUES(?1,?2,?3,?4,?5,?6)",
            params![r.serial, r.username, r.uid, r.issued, r.expires, r.revoked],
        )?;
        Ok(())
    }

    pub fn delete_user(&self, username: &str) -> anyhow::Result<()> {
        let c = self.c();
        c.execute("DELETE FROM users WHERE username=?1", params![username])?;
        c.execute("DELETE FROM sessions WHERE username=?1", params![username])?;
        // certificaten van een verwijderde gebruiker direct intrekken
        c.execute("UPDATE certs SET revoked=?2 WHERE username=?1 AND revoked IS NULL", params![username, now()])?;
        Ok(())
    }

    pub fn user(&self, username: &str) -> Option<User> {
        self.c()
            .query_row("SELECT username,role,groups,active,created FROM users WHERE username=?1", params![username], |r| {
                Ok(User {
                    username: r.get(0)?,
                    role: r.get(1)?,
                    groups: split_groups(&r.get::<_, String>(2)?),
                    active: r.get(3)?,
                    created: r.get(4)?,
                })
            })
            .optional()
            .ok()
            .flatten()
    }

    pub fn users(&self) -> Vec<User> {
        let c = self.c();
        let mut st = c.prepare("SELECT username,role,groups,active,created FROM users ORDER BY username").unwrap();
        st.query_map([], |r| {
            Ok(User {
                username: r.get(0)?,
                role: r.get(1)?,
                groups: split_groups(&r.get::<_, String>(2)?),
                active: r.get(3)?,
                created: r.get(4)?,
            })
        })
        .unwrap()
        .filter_map(Result::ok)
        .collect()
    }

    /// Wachtwoord controleren; alleen actieve gebruikers.
    /// `verify` buiten de async-threads (Argon2 kost tientallen ms), met optioneel de naam in kleine letters
    /// als tweede poging (iOS zet vaak een hoofdletter vooraan).
    pub async fn verify_los(&self, username: &str, password: &str, ook_kleine_letters: bool) -> Option<User> {
        let (db, u, p) = (self.clone(), username.to_string(), password.to_string());
        tokio::task::spawn_blocking(move || {
            db.verify(&u, &p).or_else(|| ook_kleine_letters.then(|| db.verify(&u.to_lowercase(), &p)).flatten())
        })
        .await
        .ok()
        .flatten()
    }

    pub fn verify(&self, username: &str, password: &str) -> Option<User> {
        let hash: Option<String> = self
            .c()
            .query_row("SELECT password FROM users WHERE username=?1 AND active=1", params![username], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        let hash = hash?;
        verify_hash(password, &hash).then(|| self.user(username)).flatten()
    }

    // ---------- certificaten ----------

    pub fn add_cert(&self, serial: &str, username: &str, uid: Option<&str>, issued: &str, expires: &str) -> anyhow::Result<()> {
        self.c().execute(
            "INSERT OR REPLACE INTO certs(serial,username,uid,issued,expires) VALUES(?1,?2,?3,?4,?5)",
            params![serial, username, uid, issued, expires],
        )?;
        Ok(())
    }

    pub fn certs(&self, username: Option<&str>) -> Vec<CertRow> {
        let c = self.c();
        let mut st = c
            .prepare("SELECT serial,username,uid,issued,expires,revoked FROM certs WHERE ?1 IS NULL OR username=?1 ORDER BY issued DESC")
            .unwrap();
        st.query_map(params![username], |r| {
            Ok(CertRow { serial: r.get(0)?, username: r.get(1)?, uid: r.get(2)?, issued: r.get(3)?, expires: r.get(4)?, revoked: r.get(5)? })
        })
        .unwrap()
        .filter_map(Result::ok)
        .collect()
    }

    pub fn revoke_cert(&self, serial: &str) -> anyhow::Result<bool> {
        Ok(self.c().execute("UPDATE certs SET revoked=?2 WHERE serial=?1 AND revoked IS NULL", params![serial, now()])? > 0)
    }

    /// Mag een clientcertificaat verbinden? Bekend, niet ingetrokken en de gebruiker is actief.
    /// Certificaten die niet in de database staan (bijv. door de CLI vóór deze versie uitgegeven) worden geweigerd.
    pub fn cert_ok(&self, serial: &str) -> Option<String> {
        self.c()
            .query_row(
                "SELECT c.username FROM certs c JOIN users u ON u.username=c.username WHERE c.serial=?1 AND c.revoked IS NULL AND u.active=1",
                params![serial],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    // ---------- apparaten (EUD's) ----------

    pub fn upsert_eud(&self, e: &Eud) {
        if let Err(err) = Self::upsert_eud_in(&self.c(), e) {
            tracing::warn!("saving EUD: {err}");
        }
    }

    /// Meerdere toestellen in één transactie (posities uit `Hub::flush_posities`).
    pub fn upsert_euds(&self, rijen: &[Eud]) -> anyhow::Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        for e in rijen {
            Self::upsert_eud_in(&tx, e)?;
        }
        tx.commit()?;
        Ok(())
    }

    fn upsert_eud_in(c: &Connection, e: &Eud) -> rusqlite::Result<usize> {
        c.execute(
            "INSERT INTO euds(uid,callsign,username,device,os,platform,version,team,role,lat,lon,last_seen,connected)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(uid) DO UPDATE SET callsign=excluded.callsign, username=COALESCE(excluded.username,username),
               device=COALESCE(excluded.device,device), os=COALESCE(excluded.os,os), platform=COALESCE(excluded.platform,platform),
               version=COALESCE(excluded.version,version), team=excluded.team, role=excluded.role, lat=excluded.lat, lon=excluded.lon,
               last_seen=excluded.last_seen, connected=excluded.connected",
            params![e.uid, e.callsign, e.username, e.device, e.os, e.platform, e.version, e.team, e.role, e.lat, e.lon, e.last_seen, e.connected],
        )
    }

    pub fn set_eud_connected(&self, uid: &str, connected: bool) {
        let _ = self.c().execute("UPDATE euds SET connected=?2, last_seen=?3 WHERE uid=?1", params![uid, connected, now()]);
    }

    pub fn reset_connected(&self) {
        let _ = self.c().execute("UPDATE euds SET connected=0", []);
    }

    pub fn euds(&self) -> Vec<Eud> {
        let c = self.c();
        let mut st = c
            .prepare("SELECT uid,callsign,username,device,os,platform,version,team,role,lat,lon,last_seen,connected FROM euds ORDER BY callsign")
            .unwrap();
        st.query_map([], |r| {
            Ok(Eud {
                uid: r.get(0)?,
                callsign: r.get(1)?,
                username: r.get(2)?,
                device: r.get(3)?,
                os: r.get(4)?,
                platform: r.get(5)?,
                version: r.get(6)?,
                team: r.get(7)?,
                role: r.get(8)?,
                lat: r.get(9)?,
                lon: r.get(10)?,
                last_seen: r.get(11)?,
                connected: r.get(12)?,
            })
        })
        .unwrap()
        .filter_map(Result::ok)
        .collect()
    }

    // ---------- CoT-geschiedenis ----------

    pub fn insert_cots(&self, rows: &[(crate::cot::Event, Option<String>, String)]) -> rusqlite::Result<()> {
        let mut c = self.c();
        let tx = c.transaction()?;
        {
            let mut st = tx
                .prepare_cached("INSERT INTO cot(uid,type,callsign,sender,lat,lon,time,xml) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")?;
            for (e, sender, xml) in rows {
                st.execute(params![e.uid, e.cot_type, e.callsign, sender, e.lat, e.lon, e.time, xml])?;
            }
        }
        tx.commit()
    }

    pub fn prune_cots(&self, days: u32) -> usize {
        self.c()
            .execute("DELETE FROM cot WHERE received < strftime('%Y-%m-%dT%H:%M:%fZ','now', ?1)", params![format!("-{days} days")])
            .unwrap_or(0)
    }

    /// Laatste bericht per uid (voor `/Marti/api/cot/xml/<uid>`).
    pub fn latest_cot(&self, uid: &str) -> Option<String> {
        self.c()
            .query_row("SELECT xml FROM cot WHERE uid=?1 ORDER BY id DESC LIMIT 1", params![uid], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    /// Spoor van één uid: (tijd, lat, lon), oudste eerst.
    pub fn track(&self, uid: &str, since: Option<&str>, until: Option<&str>) -> Vec<(String, f64, f64)> {
        let c = self.c();
        let mut st = c
            .prepare(
                "SELECT COALESCE(time,received),lat,lon FROM cot WHERE uid=?1 AND type LIKE 'a-%'
                 AND (?2 IS NULL OR received >= ?2) AND (?3 IS NULL OR received <= ?3) ORDER BY id",
            )
            .unwrap();
        st.query_map(params![uid, since, until], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .filter_map(Result::ok)
            .collect()
    }

    // ---------- bestanden ----------

    #[allow(clippy::too_many_arguments)]
    pub fn add_file(&self, hash: &str, name: &str, mime: &str, size: i64, uploader: Option<&str>, creator_uid: Option<&str>, keywords: &str) -> anyhow::Result<()> {
        self.c().execute(
            "INSERT INTO files(hash,name,mime,size,uploader,creator_uid,keywords) VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(hash) DO UPDATE SET name=excluded.name, keywords=excluded.keywords",
            params![hash, name, mime, size, uploader, creator_uid, keywords],
        )?;
        Ok(())
    }

    fn file_from_row(r: &rusqlite::Row) -> rusqlite::Result<FileRow> {
        Ok(FileRow {
            hash: r.get(0)?,
            name: r.get(1)?,
            mime: r.get(2)?,
            size: r.get(3)?,
            uploader: r.get(4)?,
            creator_uid: r.get(5)?,
            keywords: r.get(6)?,
            tool: r.get(7)?,
            created: r.get(8)?,
        })
    }

    pub fn file(&self, hash: &str) -> Option<FileRow> {
        self.c()
            .query_row(
                "SELECT hash,name,mime,size,uploader,creator_uid,keywords,tool,created FROM files WHERE hash=?1",
                params![hash],
                Self::file_from_row,
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn files(&self, keyword: Option<&str>, public_only: bool) -> Vec<FileRow> {
        let c = self.c();
        let mut st = c
            .prepare(
                "SELECT hash,name,mime,size,uploader,creator_uid,keywords,tool,created FROM files
                 WHERE (?1 IS NULL OR keywords LIKE '%' || ?1 || '%' OR name LIKE '%' || ?1 || '%')
                 AND (?2 = 0 OR tool='public') ORDER BY created DESC",
            )
            .unwrap();
        st.query_map(params![keyword, public_only], Self::file_from_row).unwrap().filter_map(Result::ok).collect()
    }

    pub fn set_file_tool(&self, hash: &str, tool: &str) -> bool {
        self.c().execute("UPDATE files SET tool=?2 WHERE hash=?1", params![hash, tool]).unwrap_or(0) > 0
    }

    pub fn delete_file(&self, hash: &str) -> bool {
        self.c().execute("DELETE FROM files WHERE hash=?1", params![hash]).unwrap_or(0) > 0
    }

    // ---------- sessies en API-tokens ----------

    pub fn new_session(&self, username: &str, hours: i64) -> String {
        let token = random_token();
        let exp = (chrono::Utc::now() + chrono::Duration::hours(hours)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let c = self.c();
        let _ = c.execute("DELETE FROM sessions WHERE expires < ?1", params![now()]);
        let _ = c.execute("INSERT INTO sessions(token,username,expires) VALUES(?1,?2,?3)", params![token, username, exp]);
        token
    }

    pub fn session_user(&self, token: &str) -> Option<User> {
        let u: Option<String> = self
            .c()
            .query_row("SELECT username FROM sessions WHERE token=?1 AND expires > ?2", params![token, now()], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        self.user(&u?).filter(|u| u.active)
    }

    pub fn end_session(&self, token: &str) {
        let _ = self.c().execute("DELETE FROM sessions WHERE token=?1", params![token]);
    }

    pub fn new_api_token(&self, name: &str) -> anyhow::Result<String> {
        let token = random_token();
        self.c().execute("INSERT INTO api_tokens(hash,name) VALUES(?1,?2)", params![sha256_hex(token.as_bytes()), name])?;
        Ok(token)
    }

    pub fn api_token_name(&self, token: &str) -> Option<String> {
        self.c()
            .query_row("SELECT name FROM api_tokens WHERE hash=?1", params![sha256_hex(token.as_bytes())], |r| r.get(0))
            .optional()
            .ok()
            .flatten()
    }

    pub fn api_tokens(&self) -> Vec<(String, String)> {
        let c = self.c();
        let mut st = c.prepare("SELECT name,created FROM api_tokens ORDER BY created").unwrap();
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().filter_map(Result::ok).collect()
    }

    pub fn delete_api_token(&self, name: &str) -> bool {
        self.c().execute("DELETE FROM api_tokens WHERE name=?1", params![name]).unwrap_or(0) > 0
    }
    // ---------- koppelcodes ----------
    // Eenmalige code om een telefoon te koppelen (QR, link): werkt als wachtwoord bij inschrijven en geeft
    // toegang tot de verbindingspakketten op /koppel/<code>. Beperkt in tijd en aantal keer.

    pub fn new_koppelcode(&self, username: &str, hours: i64, uses: i64) -> anyhow::Result<(String, i64)> {
        use rand::Rng;
        const W: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
        let mut r = rand::thread_rng();
        let code: String = (0..14).map(|i| if i == 4 || i == 9 { '-' } else { W[r.gen_range(0..W.len())] as char }).collect();
        let exp = chrono::Utc::now().timestamp() + hours * 3600;
        let c = self.c();
        c.execute("DELETE FROM koppelcodes WHERE expires < ?1 OR uses <= 0", params![chrono::Utc::now().timestamp()])?;
        c.execute(
            "INSERT INTO koppelcodes(hash,username,expires,uses) VALUES(?1,?2,?3,?4)",
            params![sha256_hex(code.as_bytes()), username, exp, uses],
        )?;
        Ok((code, exp))
    }

    /// Gebruiker bij een geldige code (niet verlopen, nog bruikbaar, account actief, geen kijker).
    pub fn koppelcode_user(&self, code: &str) -> Option<User> {
        let code = code.trim().to_lowercase();
        let name: String = self
            .c()
            .query_row(
                "SELECT username FROM koppelcodes WHERE hash=?1 AND expires>=?2 AND uses>0",
                params![sha256_hex(code.as_bytes()), chrono::Utc::now().timestamp()],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()?;
        self.user(&name).filter(|u| u.active && !u.is_viewer())
    }

    pub fn use_koppelcode(&self, code: &str) {
        let code = code.trim().to_lowercase();
        let _ = self.c().execute("UPDATE koppelcodes SET uses=uses-1 WHERE hash=?1", params![sha256_hex(code.as_bytes())]);
    }

    pub fn koppelcode_info(&self, code: &str) -> Option<(String, i64, i64)> {
        let code = code.trim().to_lowercase();
        self.c()
            .query_row("SELECT username,expires,uses FROM koppelcodes WHERE hash=?1", params![sha256_hex(code.as_bytes())], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })
            .optional()
            .ok()
            .flatten()
    }

    pub fn speler_profiel(&self, username: &str) -> SpelerProfiel {
        let u = username.trim().to_lowercase();
        self.c()
            .query_row(
                "SELECT username, display, bio, replica, rol_voorkeur, avatar_url, avatar_kleur, publiek, updated FROM speler_profielen WHERE username=?1",
                params![u],
                |r| {
                    Ok(SpelerProfiel {
                        username: r.get(0)?,
                        display: r.get(1)?,
                        bio: r.get(2)?,
                        replica: r.get(3)?,
                        rol_voorkeur: r.get(4)?,
                        avatar_url: r.get(5)?,
                        avatar_kleur: r.get(6)?,
                        publiek: r.get::<_, i64>(7)? != 0,
                        updated: r.get(8)?,
                    })
                },
            )
            .optional()
            .ok()
            .flatten()
            .unwrap_or_else(|| SpelerProfiel { username: u, ..Default::default() })
    }

    pub fn alle_speler_profielen(&self) -> Vec<SpelerProfiel> {
        let c = self.c();
        let Ok(mut st) = c.prepare(
            "SELECT username, display, bio, replica, rol_voorkeur, avatar_url, avatar_kleur, publiek, updated FROM speler_profielen ORDER BY username",
        ) else {
            return vec![];
        };
        st.query_map([], |r| {
            Ok(SpelerProfiel {
                username: r.get(0)?,
                display: r.get(1)?,
                bio: r.get(2)?,
                replica: r.get(3)?,
                rol_voorkeur: r.get(4)?,
                avatar_url: r.get(5)?,
                avatar_kleur: r.get(6)?,
                publiek: r.get::<_, i64>(7)? != 0,
                updated: r.get(8)?,
            })
        })
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }

    pub fn set_speler_profiel(&self, p: &SpelerProfiel) -> anyhow::Result<SpelerProfiel> {
        let u = p.username.trim().to_lowercase();
        valid_username(&u)?;
        let kleur = if p.avatar_kleur.len() == 7
            && p.avatar_kleur.starts_with('#')
            && p.avatar_kleur[1..].chars().all(|c| c.is_ascii_hexdigit())
        {
            p.avatar_kleur.clone()
        } else {
            "#f2a541".into()
        };
        let avatar_url = p.avatar_url.trim();
        let safe_url = if avatar_url.is_empty()
            || avatar_url.starts_with("https://")
            || avatar_url.starts_with("http://")
            || avatar_url.starts_with("/api/avatar/")
        {
            avatar_url.chars().take(500).collect::<String>()
        } else {
            bail!("avatar_url moet http://, https:// of /api/avatar/... zijn (of leeg)");
        };
        let display: String = p.display.trim().chars().take(60).collect();
        let bio: String = p.bio.trim().chars().take(400).collect();
        let replica: String = p.replica.trim().chars().take(80).collect();
        let rol_voorkeur: String = p.rol_voorkeur.trim().chars().take(40).collect();
        self.c().execute(
            "INSERT INTO speler_profielen(username, display, bio, replica, rol_voorkeur, avatar_url, avatar_kleur, publiek, updated)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, strftime('%Y-%m-%dT%H:%M:%SZ','now'))
             ON CONFLICT(username) DO UPDATE SET
               display=excluded.display, bio=excluded.bio, replica=excluded.replica,
               rol_voorkeur=excluded.rol_voorkeur, avatar_url=excluded.avatar_url,
               avatar_kleur=excluded.avatar_kleur, publiek=excluded.publiek, updated=excluded.updated",
            params![u, display, bio, replica, rol_voorkeur, safe_url, kleur, p.publiek as i64],
        )?;
        Ok(self.speler_profiel(&u))
    }

    pub fn nieuwe_aanvraag(&self, username: &str, naam: &str, opmerking: &str, team: &str) -> anyhow::Result<i64> {
        let u = username.trim().to_lowercase();
        valid_username(&u)?;
        if self.user(&u).is_some() {
            bail!("dit callsign bestaat al");
        }
        let n_open: i64 = self
            .c()
            .query_row("SELECT COUNT(*) FROM account_aanvragen WHERE status='open'", [], |r| r.get(0))
            .unwrap_or(0);
        if n_open >= 200 {
            bail!("te veel openstaande aanvragen");
        }
        let naam: String = naam.trim().chars().take(60).collect();
        let opm: String = opmerking.trim().chars().take(300).collect();
        let team: String = team.trim().chars().take(40).collect();
        let c = self.c();
        c.execute(
            "INSERT INTO account_aanvragen(username, naam, opmerking, team, status) VALUES(?1, ?2, ?3, ?4, 'open')",
            params![u, naam, opm, team],
        )
        .map_err(|_| anyhow::anyhow!("er bestaat al een aanvraag voor dit callsign"))?;
        Ok(c.last_insert_rowid())
    }

    pub fn account_aanvragen(&self) -> Vec<serde_json::Value> {
        let c = self.c();
        let Ok(mut st) = c.prepare(
            "SELECT id, username, naam, opmerking, team, status, created FROM account_aanvragen ORDER BY CASE status WHEN 'open' THEN 0 ELSE 1 END, id DESC LIMIT 100",
        ) else {
            return vec![];
        };
        st.query_map([], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "username": r.get::<_, String>(1)?,
                "naam": r.get::<_, String>(2)?,
                "opmerking": r.get::<_, String>(3)?,
                "team": r.get::<_, String>(4)?,
                "status": r.get::<_, String>(5)?,
                "created": r.get::<_, String>(6)?,
            }))
        })
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }

    pub fn aanvraag_by_id(&self, id: i64) -> Option<(String, String, String)> {
        self.c()
            .query_row(
                "SELECT username, team, status FROM account_aanvragen WHERE id=?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .ok()
            .flatten()
    }

    pub fn set_aanvraag_status(&self, id: i64, status: &str) -> anyhow::Result<()> {
        self.c().execute("UPDATE account_aanvragen SET status=?1 WHERE id=?2", params![status, id])?;
        Ok(())
    }

    pub fn alle_rol_rechten(&self) -> Vec<serde_json::Value> {
        let standaarden = [
            ("server_admin", "Serverbeheerder (onderhoud)", true, true, true, true, true, true, true, true),
            ("admin", "Team- / speeldag-admin", true, true, true, true, false, false, true, false),
            ("marshal", "Spelleiding / Marshal", true, true, false, false, false, false, true, false),
            ("team_lead", "Teamleider", false, true, false, false, false, false, true, false),
            ("user", "Speler", false, false, false, false, false, false, false, false),
            ("kijker", "Kijker (alleen lezen)", false, false, false, false, false, false, false, false),
        ];
        let c = self.c();
        standaarden
            .iter()
            .map(|(rol, label, zie, omr, aan, sp, fl, vk, mm, sb)| {
                let saved: Option<String> = c
                    .query_row("SELECT rechten FROM rol_rechten WHERE rol=?1", params![rol], |r| r.get(0))
                    .optional()
                    .ok()
                    .flatten();
                if let Some(s) = saved {
                    if let Ok(mut v) = serde_json::from_str::<serde_json::Value>(&s) {
                        v["rol"] = serde_json::json!(rol);
                        v["label"] = serde_json::json!(label);
                        return v;
                    }
                }
                serde_json::json!({
                    "rol": rol,
                    "label": label,
                    "zie_alles": zie,
                    "omroep": omr,
                    "aanvragen": aan,
                    "spelers": sp,
                    "flows_scripts": fl,
                    "veld_koppelen": vk,
                    "mumble_admin": mm,
                    "server_beheer": sb,
                })
            })
            .collect()
    }

    pub fn set_rol_rechten(&self, rol: &str, rechten: &serde_json::Value) -> anyhow::Result<()> {
        let r = rol.trim().to_lowercase();
        if !["server_admin", "admin", "marshal", "team_lead", "user", "kijker"].contains(&r.as_str()) {
            bail!("onbekende rol: {r}");
        }
        let s = serde_json::to_string(rechten)?;
        self.c().execute(
            "INSERT INTO rol_rechten(rol, rechten) VALUES(?1, ?2) ON CONFLICT(rol) DO UPDATE SET rechten=excluded.rechten",
            params![r, s],
        )?;
        Ok(())
    }

    /// Controleer of `user` een specifiek recht uit de `rol_rechten`-matrix heeft.
    /// `server_admin` heeft altijd alle rechten.
    pub fn mag(&self, user: &User, recht: &str) -> bool {
        if user.is_server_admin() {
            return true;
        }
        self.alle_rol_rechten()
            .into_iter()
            .find(|v| v["rol"].as_str() == Some(user.role.as_str()))
            .and_then(|v| v[recht].as_bool())
            .unwrap_or(false)
    }

    pub fn seed_todo_als_leeg(&self) {
        let n: i64 = self.c().query_row("SELECT COUNT(*) FROM todo_items", [], |r| r.get(0)).unwrap_or(0);
        if n > 0 {
            return;
        }
        let seeds = [
            ("Onboarding testen (/welkom & /aanvraag)", "Open op telefoon, check Open Graph preview en stuur een proefaanvraag in.", "test"),
            ("Profiel, avatar-upload & /team testen", "Sleep een PNG/JPG op Account, vink publiek aan en check /team en /speler/<naam>.", "test"),
            ("Spelers-tegels & Rollen & rechten testen", "Check server_admin vs admin, uitklapbare Opties en kleurbadges.", "test"),
            ("Live Query-Builder (Overzicht → Query)", "Filter op team/rol/SOS, spring naar kaart en kopieer de SurrealQL-query.", "test"),
            ("Kaartpakket-, Data Package- & .zip-viewer", "Open Bestanden → Bekijk op een veldkit en op een .zip-bestand.", "test"),
            ("Mumble admin-console (Spraak)", "Probeer drag-and-drop tussen kanalen en Mute/Deafen/Kick.", "test"),
            ("Meshtastic ATAK Plugin 1.1.42 testen", "Controleer of hij netjes in de plugin-updateserver verschijnt.", "test"),
            ("Team & Agenda (datumprikker) op mobiel", "Check de nieuwe pill-tabs, badges en WhatsApp-deelknop.", "ui"),
        ];
        for (titel, beschr, cat) in seeds {
            let _ = self.add_todo(titel, beschr, "skirmtak", cat);
        }
    }

    pub fn todo_lijst(&self) -> Vec<serde_json::Value> {
        self.seed_todo_als_leeg();
        let c = self.c();
        let Ok(mut st) = c.prepare(
            "SELECT id, titel, beschrijving, auteur, categorie, status, created FROM todo_items ORDER BY CASE status WHEN 'bezig' THEN 0 WHEN 'open' THEN 1 ELSE 2 END, id DESC",
        ) else {
            return vec![];
        };
        st.query_map([], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, i64>(0)?,
                "titel": r.get::<_, String>(1)?,
                "beschrijving": r.get::<_, String>(2)?,
                "auteur": r.get::<_, String>(3)?,
                "categorie": r.get::<_, String>(4)?,
                "status": r.get::<_, String>(5)?,
                "created": r.get::<_, String>(6)?,
            }))
        })
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }

    pub fn add_todo(&self, titel: &str, beschrijving: &str, auteur: &str, categorie: &str) -> anyhow::Result<i64> {
        let t: String = titel.trim().chars().take(120).collect();
        if t.is_empty() {
            bail!("titel mag niet leeg zijn");
        }
        let b: String = beschrijving.trim().chars().take(500).collect();
        let a: String = auteur.trim().chars().take(40).collect();
        let cat = match categorie.trim().to_lowercase().as_str() {
            "bug" => "bug",
            "ui" => "ui",
            "test" => "test",
            _ => "idee",
        };
        let c = self.c();
        c.execute(
            "INSERT INTO todo_items(titel, beschrijving, auteur, categorie, status) VALUES(?1, ?2, ?3, ?4, 'open')",
            params![t, b, a, cat],
        )?;
        Ok(c.last_insert_rowid())
    }

    pub fn set_todo_status(&self, id: i64, status: &str) -> anyhow::Result<()> {
        let st = match status.trim().to_lowercase().as_str() {
            "open" => "open",
            "bezig" => "bezig",
            "klaar" => "klaar",
            _ => bail!("ongeldige status"),
        };
        self.c().execute("UPDATE todo_items SET status=?1 WHERE id=?2", params![st, id])?;
        Ok(())
    }

    pub fn delete_todo(&self, id: i64) -> anyhow::Result<()> {
        self.c().execute("DELETE FROM todo_items WHERE id=?1", params![id])?;
        Ok(())
    }
}

pub fn random_token() -> String {
    use rand::RngCore;
    let mut b = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut b);
    hex::encode(b)
}

pub fn sha256_hex(b: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(sha2::Sha256::digest(b))
}

/// Gebruikersnaam = callsign in kleine letters (Mumble en certificaat-CN letten op hoofdletters).
pub fn valid_username(u: &str) -> anyhow::Result<()> {
    if u.is_empty() || u.len() > 32 || !u.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') {
        bail!("gebruikersnaam: 1-32 tekens, kleine letters, cijfers, - of _");
    }
    Ok(())
}

impl Db {
    pub fn wallboards_load(&self) -> Vec<skirmtak_api::WallboardProject> {
        let raw: Option<String> = self
            .c()
            .query_row("SELECT data FROM wallboard_projecten WHERE id = 1", [], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        raw.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    pub fn wallboards_save(&self, projecten: &[skirmtak_api::WallboardProject]) -> anyhow::Result<()> {
        let s = serde_json::to_string(projecten)?;
        self.c().execute(
            "INSERT INTO wallboard_projecten(id, data) VALUES(1, ?1) ON CONFLICT(id) DO UPDATE SET data = excluded.data",
            params![s],
        )?;
        Ok(())
    }

    pub fn lifestate_lijst(&self) -> Vec<skirmtak_api::SpelerStatusRij> {
        let c = self.c();
        let Ok(mut stmt) = c.prepare("SELECT username, status, sinds FROM speler_status ORDER BY username") else {
            return vec![];
        };
        stmt.query_map([], |r| {
            let st: String = r.get(1)?;
            Ok(skirmtak_api::SpelerStatusRij {
                username: r.get(0)?,
                status: skirmtak_api::SpelerStatus::from_key(&st),
                sinds: r.get(2)?,
            })
        })
        .ok()
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }

    pub fn lifestate_set(&self, username: &str, status: skirmtak_api::SpelerStatus) -> anyhow::Result<skirmtak_api::SpelerStatusRij> {
        let sinds = now();
        self.c().execute(
            "INSERT INTO speler_status(username, status, sinds) VALUES(?1, ?2, ?3) \
             ON CONFLICT(username) DO UPDATE SET status = excluded.status, sinds = excluded.sinds",
            params![username, status.as_key(), sinds],
        )?;
        Ok(skirmtak_api::SpelerStatusRij {
            username: username.to_string(),
            status,
            sinds,
        })
    }

    pub fn evenement_save(&self, host: &str, regel: &crate::evenement::KoppelRegel) -> anyhow::Result<()> {
        let s = serde_json::to_string(regel)?;
        self.c().execute(
            "INSERT INTO evenement_koppelingen(host, regel) VALUES(?1, ?2) \
             ON CONFLICT(host) DO UPDATE SET regel = excluded.regel",
            params![host, s],
        )?;
        Ok(())
    }

    pub fn evenement_load(&self) -> std::collections::BTreeMap<String, crate::evenement::KoppelRegel> {
        let c = self.c();
        let Ok(mut stmt) = c.prepare("SELECT host, regel FROM evenement_koppelingen") else {
            return Default::default();
        };
        stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .ok()
            .map(|rows| {
                rows.filter_map(Result::ok)
                    .filter_map(|(h, raw)| serde_json::from_str(&raw).ok().map(|reg| (h, reg)))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn checklist_seed_als_leeg(&self) {
        let n: i64 = self.c().query_row("SELECT COUNT(*) FROM checklists", [], |r| r.get(0)).unwrap_or(0);
        if n > 0 {
            return;
        }
        for tekst in [
            "Safety-zone & brillen gecontroleerd",
            "Chrono-check klaar",
            "Spawns Blauw & Rood uitgezet",
            "EHBO / medic bereikbaar",
            "Portofoon- & kanaalcheck uitgevoerd",
            "ENDEX-signaal getest",
        ] {
            let _ = self.c().execute("INSERT INTO checklists(tekst) VALUES(?1)", params![tekst]);
        }
    }

    pub fn checklist_lijst(&self) -> Vec<skirmtak_api::ChecklistItem> {
        self.checklist_seed_als_leeg();
        let c = self.c();
        let Ok(mut stmt) = c.prepare("SELECT id, tekst, klaar, bijgewerkt_door, bijgewerkt_op FROM checklists ORDER BY id") else {
            return vec![];
        };
        stmt.query_map([], |r| {
            Ok(skirmtak_api::ChecklistItem {
                id: r.get(0)?,
                tekst: r.get(1)?,
                klaar: r.get::<_, i64>(2)? != 0,
                bijgewerkt_door: r.get(3)?,
                bijgewerkt_op: r.get(4)?,
            })
        })
        .ok()
        .map(|rows| rows.filter_map(Result::ok).collect())
        .unwrap_or_default()
    }

    pub fn checklist_add(&self, tekst: &str, door: &str) -> anyhow::Result<skirmtak_api::ChecklistItem> {
        let t = tekst.trim();
        if t.is_empty() {
            bail!("tekst mag niet leeg zijn");
        }
        let nu = now();
        let c = self.c();
        c.execute(
            "INSERT INTO checklists(tekst, klaar, bijgewerkt_door, bijgewerkt_op) VALUES(?1, 0, ?2, ?3)",
            params![t, door, nu],
        )?;
        let id = c.last_insert_rowid();
        Ok(skirmtak_api::ChecklistItem { id, tekst: t.to_string(), klaar: false, bijgewerkt_door: door.to_string(), bijgewerkt_op: nu })
    }

    pub fn checklist_toggle(&self, id: i64, door: &str) -> anyhow::Result<Option<skirmtak_api::ChecklistItem>> {
        let nu = now();
        let c = self.c();
        let changed = c.execute(
            "UPDATE checklists SET klaar = CASE WHEN klaar = 0 THEN 1 ELSE 0 END, bijgewerkt_door = ?2, bijgewerkt_op = ?3 WHERE id = ?1",
            params![id, door, nu],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        let item = c.query_row(
            "SELECT id, tekst, klaar, bijgewerkt_door, bijgewerkt_op FROM checklists WHERE id = ?1",
            params![id],
            |r| {
                Ok(skirmtak_api::ChecklistItem {
                    id: r.get(0)?,
                    tekst: r.get(1)?,
                    klaar: r.get::<_, i64>(2)? != 0,
                    bijgewerkt_door: r.get(3)?,
                    bijgewerkt_op: r.get(4)?,
                })
            },
        )?;
        Ok(Some(item))
    }

    pub fn checklist_delete(&self, id: i64) -> anyhow::Result<bool> {
        Ok(self.c().execute("DELETE FROM checklists WHERE id = ?1", params![id])? > 0)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn checklist_crud_en_seed() {
        let db = super::Db::memory();
        let items = db.checklist_lijst();
        assert!(items.len() >= 5);
        let nieuw = db.checklist_add("Batterijen checken", "patrick").unwrap();
        let aan = db.checklist_toggle(nieuw.id, "patrick").unwrap().unwrap();
        assert!(aan.klaar);
        assert_eq!(aan.bijgewerkt_door, "patrick");
        assert!(db.checklist_delete(nieuw.id).unwrap());
    }

    #[test]
    fn lifestate_opslaan_en_lezen() {
        let db = super::Db::memory();
        assert!(db.lifestate_lijst().is_empty());
        let r = db.lifestate_set("viper", skirmtak_api::SpelerStatus::Medic).unwrap();
        assert_eq!(r.status, skirmtak_api::SpelerStatus::Medic);
        let list = db.lifestate_lijst();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].username, "viper");
        assert_eq!(list[0].status, skirmtak_api::SpelerStatus::Medic);
    }

    #[test]
    fn wallboards_opslaan_en_laden() {
        let db = super::Db::memory();
        assert!(db.wallboards_load().is_empty());
        let projecten = vec![skirmtak_api::WallboardProject {
            naam: "Speeldag TV".into(),
            schermen: vec!["Kantine-TV".into()],
            dias: vec![skirmtak_api::WallboardDia {
                titel: "Welkom".into(),
                soort: skirmtak_api::WallboardSoort::Tekst,
                tekst: "Hallo!".into(),
                seconden: 15.0,
            }],
        }];
        db.wallboards_save(&projecten).unwrap();
        assert_eq!(db.wallboards_load(), projecten);
    }
    #[test]
    fn hernoemen() {
        let db = Db::memory();
        db.add_user("gol", "geheim123", "user", &["Blauw".into()]).unwrap();
        db.add_user("romeo", "geheim123", "user", &[]).unwrap();
        db.c().execute("INSERT INTO certs(serial,username,issued,expires) VALUES('ab','gol','x','y')", []).unwrap();
        assert!(db.rename_user("gol", "romeo").is_err(), "bestaat al");
        assert!(db.rename_user("gol", "Golf").is_err(), "ongeldige naam");
        assert!(db.rename_user("nobody", "x").is_err());
        db.rename_user("gol", "golf").unwrap();
        assert!(db.user("gol").is_none());
        assert_eq!(db.user("golf").unwrap().groups, ["Blauw"]);
        assert!(db.verify("golf", "geheim123").is_some());
        assert_eq!(db.cert_ok("ab").as_deref(), Some("golf"));
    }

    #[test]
    fn speler_profiel_opslaan() {
        let db = Db::memory();
        db.add_user("viper", "geheim123", "user", &["Blauw".into()]).unwrap();
        let p = db
            .set_speler_profiel(&SpelerProfiel {
                username: "viper".into(),
                display: "Viper NL".into(),
                bio: "Flank & verkenning.".into(),
                replica: "MK18 Mod 1".into(),
                rol_voorkeur: "Team Lead".into(),
                avatar_url: "https://example.org/viper.jpg".into(),
                avatar_kleur: "#4aa3df".into(),
                publiek: true,
                updated: String::new(),
            })
            .unwrap();
        assert_eq!(p.display, "Viper NL");
        assert_eq!(db.speler_profiel("viper").replica, "MK18 Mod 1");
        assert_eq!(db.alle_speler_profielen().len(), 1);
        assert!(db
            .set_speler_profiel(&SpelerProfiel { username: "viper".into(), avatar_url: "javascript:alert(1)".into(), ..Default::default() })
            .is_err());
    }

    #[test]
    fn account_aanvraag_flow() {
        let db = Db::memory();
        let id = db.nieuwe_aanvraag("nieuw-lid", "Jan", "Vriend van Glenn", "Blauw").unwrap();
        assert!(db.nieuwe_aanvraag("nieuw-lid", "Jan", "", "").is_err(), "dubbel");
        assert_eq!(db.account_aanvragen().len(), 1);
        assert_eq!(db.aanvraag_by_id(id).unwrap().2, "open");
        db.set_aanvraag_status(id, "goedgekeurd").unwrap();
        assert_eq!(db.aanvraag_by_id(id).unwrap().2, "goedgekeurd");
    }

    #[test]
    fn rol_rechten_opslaan() {
        let db = Db::memory();
        let rollen = db.alle_rol_rechten();
        assert_eq!(rollen.len(), 6);
        db.set_rol_rechten("marshal", &serde_json::json!({"zie_alles": true, "omroep": true, "aanvragen": true, "spelers": false, "flows_scripts": false, "veld_koppelen": false, "mumble_admin": true})).unwrap();
        let m = db.alle_rol_rechten().into_iter().find(|v| v["rol"] == "marshal").unwrap();
        assert_eq!(m["aanvragen"], true);
        let u_marshal = User { username: "m".into(), role: "marshal".into(), groups: vec![], active: true, created: String::new() };
        let u_sa = User { username: "sa".into(), role: "server_admin".into(), groups: vec![], active: true, created: String::new() };
        let u_user = User { username: "u".into(), role: "user".into(), groups: vec![], active: true, created: String::new() };
        assert!(db.mag(&u_marshal, "aanvragen"));
        assert!(!db.mag(&u_marshal, "server_beheer"));
        assert!(db.mag(&u_sa, "server_beheer"));
        assert!(!db.mag(&u_user, "spelers"));
        assert!(db.set_rol_rechten("onbekend", &serde_json::json!({})).is_err());
    }

    #[test]
    fn todo_bord_flow() {
        let db = Db::memory();
        let seed = db.todo_lijst();
        assert!(seed.len() >= 8);
        let id = db.add_todo("Night mode kaart checken", "Contrast in donker bos.", "ian", "bug").unwrap();
        db.set_todo_status(id, "bezig").unwrap();
        db.set_todo_status(id, "klaar").unwrap();
        assert!(db.set_todo_status(id, "fout").is_err());
        db.delete_todo(id).unwrap();
    }

    #[test]
    fn koppelcode_beperkt() {
        let db = Db::memory();
        db.add_user("viper", "geheim123", "user", &["Blauw".into()]).unwrap();
        db.add_user("kijk", "geheim123", "kijker", &[]).unwrap();
        let (code, _) = db.new_koppelcode("viper", 24, 2).unwrap();
        assert_eq!(code.len(), 14);
        assert_eq!(db.koppelcode_user(&code.to_uppercase()).unwrap().username, "viper");
        db.use_koppelcode(&code);
        assert!(db.koppelcode_user(&code).is_some());
        db.use_koppelcode(&code);
        assert!(db.koppelcode_user(&code).is_none(), "op na 2×");
        let (verlopen, _) = db.new_koppelcode("viper", -1, 3).unwrap();
        assert!(db.koppelcode_user(&verlopen).is_none());
        let (k, _) = db.new_koppelcode("kijk", 24, 3).unwrap();
        assert!(db.koppelcode_user(&k).is_none(), "kijkers niet");
        assert!(db.koppelcode_user("onzin").is_none());
    }

    use super::*;

    #[test]
    fn gebruikers_en_certs() {
        let db = Db::memory();
        db.add_user("romeo", "geheim123", "user", &["Blauw".into()]).unwrap();
        assert!(db.add_user("Romeo", "x", "user", &[]).is_err());
        assert!(db.verify("romeo", "geheim123").is_some());
        assert!(db.verify("romeo", "fout").is_none());
        assert_eq!(db.user("romeo").unwrap().groups, vec!["Blauw"]);

        db.add_cert("0a0b", "romeo", Some("ANDROID-1"), "2026-01-01", "2027-01-01").unwrap();
        assert_eq!(db.cert_ok("0a0b").as_deref(), Some("romeo"));
        assert!(db.cert_ok("ffff").is_none());
        db.update_user("romeo", None, None, Some(false)).unwrap();
        assert!(db.cert_ok("0a0b").is_none(), "gedeactiveerde gebruiker");
        db.update_user("romeo", None, None, Some(true)).unwrap();
        assert!(db.revoke_cert("0a0b").unwrap());
        assert!(db.cert_ok("0a0b").is_none(), "ingetrokken");

        let t = db.new_session("romeo", 1);
        assert_eq!(db.session_user(&t).unwrap().username, "romeo");
        let a = db.new_api_token("node-red").unwrap();
        assert_eq!(db.api_token_name(&a).as_deref(), Some("node-red"));
        db.delete_user("romeo").unwrap();
        assert!(db.session_user(&t).is_none());
    }

}
