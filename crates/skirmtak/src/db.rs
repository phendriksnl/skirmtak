//! SurrealDB-opslag (ingebakken via SurrealKV, geen aparte databaseserver): gebruikers, certificaten, apparaten,
//! CoT-geschiedenis, bestanden (data packages), sessies, API-tokens en de tabellen van de andere modules.
//!
//! Branch `surrealdb`: deze variant gebruikt SurrealDB (BSL 1.1) in plaats van SQLite. Naast gewone tabellen:
//! - **graaf:** `users -> lid_van -> groepen` en `users -> bezit -> euds` (zie [`Db::graaf_groep`]);
//! - **geo:** `euds.pos` en `cot.pos` zijn GeoJSON-punten (zie [`Db::euds_in_straal`]);
//! - **live queries:** `LIVE SELECT` op een tabel (zie `live.rs`).
//!
//! De publieke API is bewust synchroon gebleven (zoals bij SQLite): elke aanroep draait op een eigen
//! Tokio-runtime van de database en de aanroeper wacht op het antwoord. Alle queries lopen achter één slot,
//! net als de ene SQLite-verbinding, zodat schrijfconflicten tussen transacties niet kunnen optreden.

use anyhow::{bail, Context};
use argon2::password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use serde::de::DeserializeOwned;
use serde_json::{json, Value};
pub use skirmtak_api::{CertRow, Eud, FileRow, SpelerProfiel, User};
use std::future::Future;
use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;
use surrealdb::engine::local::Db as Lokaal;
use surrealdb::Surreal;

/// Schema in SurrealQL. Tabellen zijn SCHEMALESS (de Rust-kant valideert, zoals bij SQLite);
/// indexen en de teller-functie maken de rest.
const SCHEMA: &str = r#"
DEFINE TABLE IF NOT EXISTS teller SCHEMALESS;
DEFINE FUNCTION IF NOT EXISTS fn::volgend($t: string) {
    RETURN (UPSERT type::record('teller', $t) SET n = (n ?? 0) + 1 RETURN VALUE n)[0];
};
DEFINE TABLE IF NOT EXISTS users SCHEMALESS;
DEFINE TABLE IF NOT EXISTS groepen SCHEMALESS;
DEFINE TABLE IF NOT EXISTS lid_van TYPE RELATION FROM users TO groepen;
DEFINE TABLE IF NOT EXISTS bezit TYPE RELATION FROM users TO euds;
DEFINE TABLE IF NOT EXISTS certs SCHEMALESS;
DEFINE INDEX IF NOT EXISTS certs_username ON certs FIELDS username;
DEFINE TABLE IF NOT EXISTS euds SCHEMALESS;
DEFINE TABLE IF NOT EXISTS cot SCHEMALESS;
DEFINE INDEX IF NOT EXISTS cot_uid ON cot FIELDS uid;
DEFINE INDEX IF NOT EXISTS cot_received ON cot FIELDS received;
DEFINE TABLE IF NOT EXISTS files SCHEMALESS;
DEFINE TABLE IF NOT EXISTS sessions SCHEMALESS;
DEFINE INDEX IF NOT EXISTS sessions_username ON sessions FIELDS username;
DEFINE TABLE IF NOT EXISTS koppelcodes SCHEMALESS;
DEFINE TABLE IF NOT EXISTS api_tokens SCHEMALESS;
DEFINE INDEX IF NOT EXISTS api_tokens_name ON api_tokens FIELDS name;
DEFINE TABLE IF NOT EXISTS speler_profielen SCHEMALESS;
DEFINE TABLE IF NOT EXISTS account_aanvragen SCHEMALESS;
DEFINE INDEX IF NOT EXISTS aanvragen_username ON account_aanvragen FIELDS username UNIQUE;
DEFINE TABLE IF NOT EXISTS rol_rechten SCHEMALESS;
DEFINE TABLE IF NOT EXISTS todo_items SCHEMALESS;
DEFINE TABLE IF NOT EXISTS checklists SCHEMALESS;
DEFINE TABLE IF NOT EXISTS sos_taken SCHEMALESS;
DEFINE INDEX IF NOT EXISTS sos_bron ON sos_taken FIELDS bron;
DEFINE TABLE IF NOT EXISTS wallboard_projecten SCHEMALESS;
DEFINE TABLE IF NOT EXISTS speler_status SCHEMALESS;
DEFINE TABLE IF NOT EXISTS evenement_koppelingen SCHEMALESS;
DEFINE TABLE IF NOT EXISTS team_meta SCHEMALESS;
DEFINE TABLE IF NOT EXISTS skirms SCHEMALESS;
DEFINE INDEX IF NOT EXISTS skirms_start ON skirms FIELDS start;
DEFINE INDEX IF NOT EXISTS skirms_bron_id ON skirms FIELDS bron_id;
DEFINE TABLE IF NOT EXISTS skirm_stemmen SCHEMALESS;
DEFINE INDEX IF NOT EXISTS stemmen_skirm ON skirm_stemmen FIELDS skirm;
DEFINE TABLE IF NOT EXISTS skirm_rijders SCHEMALESS;
DEFINE INDEX IF NOT EXISTS rijders_skirm ON skirm_rijders FIELDS skirm;
DEFINE TABLE IF NOT EXISTS blokkades SCHEMALESS;
DEFINE TABLE IF NOT EXISTS profielen SCHEMALESS;
"#;

/// Velden van een gebruiker zoals de API ze kent.
const USER_VELDEN: &str = "username, role, groups, active, created";

#[derive(Clone)]
pub struct Db {
    s: Arc<Binnen>,
}

struct Binnen {
    sdb: Surreal<Lokaal>,
    rt: Option<tokio::runtime::Runtime>,
    slot: Arc<tokio::sync::Mutex<()>>,
    /// Volgnummer voor CoT-records (`cot:<n>`), oplopend zoals `INTEGER PRIMARY KEY` bij SQLite.
    cot_seq: AtomicI64,
}

impl Drop for Binnen {
    fn drop(&mut self) {
        // Netjes sluiten (SurrealKV geeft dan zijn LOCK vrij, zodat dezelfde map meteen weer open kan).
        // In een losse thread: blokkerend wachten mag niet binnen een Tokio-runtime.
        if let Some(rt) = self.rt.take() {
            let sdb = self.sdb.clone();
            let _ = std::thread::spawn(move || {
                let _ = rt.block_on(async { tokio::time::timeout(std::time::Duration::from_secs(10), sdb.shutdown()).await });
                rt.shutdown_timeout(std::time::Duration::from_secs(5));
            })
            .join();
        }
    }
}

/// Resultaten per statement van één query.
pub struct Uitkomst(Vec<Value>);

impl Uitkomst {
    /// Alle rijen van statement `i` (een enkele waarde telt als één rij, NONE/NULL als geen).
    pub fn alle<T: DeserializeOwned>(&mut self, i: usize) -> anyhow::Result<Vec<T>> {
        let v = self.0.get_mut(i).map(Value::take).unwrap_or(Value::Null);
        let rijen = match v {
            Value::Array(a) => a,
            Value::Null => vec![],
            v => vec![v],
        };
        rijen.into_iter().map(|r| serde_json::from_value(r).context("databaseantwoord omzetten")).collect()
    }

    /// Eerste rij van statement `i`.
    pub fn eerste<T: DeserializeOwned>(&mut self, i: usize) -> anyhow::Result<Option<T>> {
        Ok(self.alle(i)?.into_iter().next())
    }

    /// Ruwe waarde van statement `i`.
    pub fn waarde(&mut self, i: usize) -> Value {
        self.0.get_mut(i).map(Value::take).unwrap_or(Value::Null)
    }
}

pub fn hash_password(pw: &str) -> anyhow::Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Ok(Argon2::default().hash_password(pw.as_bytes(), &salt).map_err(|e| anyhow::anyhow!("{e}"))?.to_string())
}

fn verify_hash(pw: &str, hash: &str) -> bool {
    PasswordHash::new(hash).map(|h| Argon2::default().verify_password(pw.as_bytes(), &h).is_ok()).unwrap_or(false)
}

/// Groepen als lijst; accepteert ook de oude komma-tekst (import uit SQLite).
pub fn groepen_lijst(v: &Value) -> Vec<String> {
    match v {
        Value::Array(a) => a.iter().filter_map(|g| g.as_str()).map(str::trim).filter(|g| !g.is_empty()).map(str::to_string).collect(),
        Value::String(s) => s.split(',').map(str::trim).filter(|g| !g.is_empty()).map(str::to_string).collect(),
        _ => vec![],
    }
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

/// Foutmelding van SurrealDB zonder technische voorvoegsels (`THROW "..."` komt zo als gewone tekst terug).
fn schone_fout(e: surrealdb::Error) -> anyhow::Error {
    let s = e.to_string();
    let s = s.strip_prefix("An error occurred: ").unwrap_or(&s);
    anyhow::anyhow!("{}", s.trim_matches('\'').trim_matches('"'))
}

/// GeoJSON-punt uit lat/lon (SurrealDB maakt er een `geometry<point>` van).
pub fn punt(lat: Option<f64>, lon: Option<f64>) -> Value {
    match (lat, lon) {
        (Some(la), Some(lo)) if la.is_finite() && lo.is_finite() && (la != 0.0 || lo != 0.0) => {
            json!({ "type": "Point", "coordinates": [lo, la] })
        }
        _ => Value::Null,
    }
}

#[derive(serde::Deserialize)]
struct UserRij {
    username: String,
    role: String,
    #[serde(default)]
    groups: Value,
    active: bool,
    #[serde(default)]
    created: String,
}

impl From<UserRij> for User {
    fn from(r: UserRij) -> User {
        User { username: r.username, role: r.role, groups: groepen_lijst(&r.groups), active: r.active, created: r.created }
    }
}

impl Db {
    /// Database openen. `path` mag de oude SQLite-naam hebben (`skirmtak.db`): de SurrealKV-map komt ernaast
    /// als `skirmtak.surreal`.
    pub fn open(path: &Path) -> anyhow::Result<Db> {
        let pad = if path.extension().is_some_and(|e| e == "db") { path.with_extension("surreal") } else { path.to_path_buf() };
        if let Some(p) = pad.parent() {
            std::fs::create_dir_all(p)?;
        }
        let tekst = pad.to_string_lossy().to_string();
        Self::start(move || async move { Surreal::new::<surrealdb::engine::local::SurrealKv>(tekst.as_str()).await })
            .with_context(|| format!("database {}", pad.display()))
    }

    /// Lege database in het geheugen (tests, proefdraaien).
    pub fn memory() -> Db {
        Self::start(|| async { Surreal::new::<surrealdb::engine::local::Mem>(()).await }).expect("geheugendatabase")
    }

    fn start<F, Fut>(maak: F) -> anyhow::Result<Db>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: Future<Output = surrealdb::Result<Surreal<Lokaal>>> + Send,
    {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_name("skirmtak-db").enable_all().build()?;
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        rt.spawn(async move {
            let r = async {
                let sdb = maak().await?;
                sdb.use_ns("skirmtak").use_db("skirmtak").await?;
                sdb.query(SCHEMA).await?.check()?;
                Ok::<_, surrealdb::Error>(sdb)
            }
            .await;
            let _ = tx.send(r);
        });
        let sdb = rx.recv().context("databasestart afgebroken")?.map_err(schone_fout)?;
        let db = Db { s: Arc::new(Binnen { sdb, rt: Some(rt), slot: Arc::new(tokio::sync::Mutex::new(())), cot_seq: AtomicI64::new(0) }) };
        let hoogste: Option<i64> = db.sql("RETURN math::max((SELECT VALUE record::id(id) FROM cot))", json!({}))?.eerste(0).unwrap_or(None);
        db.s.cot_seq.store(hoogste.unwrap_or(0), Ordering::SeqCst);
        Ok(db)
    }

    /// Future op de databaseruntime draaien en (synchroon) op het antwoord wachten. Werkt ook vanuit een
    /// Tokio-taak: die thread blokkeert even, net als bij de oude Mutex om de SQLite-verbinding.
    fn blok<T: Send + 'static>(&self, f: impl Future<Output = T> + Send + 'static) -> T {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        self.rt().spawn(async move {
            let _ = tx.send(f.await);
        });
        rx.recv().expect("databasetaak afgebroken")
    }

    fn rt(&self) -> &tokio::runtime::Runtime {
        self.s.rt.as_ref().expect("databaseruntime")
    }

    /// De SurrealDB-client zelf (live queries, export).
    pub fn surreal(&self) -> Surreal<Lokaal> {
        self.s.sdb.clone()
    }

    /// Taak op de databaseruntime starten (bijv. een live query die blijft lopen).
    pub fn spawn<F: Future<Output = ()> + Send + 'static>(&self, f: F) -> tokio::task::JoinHandle<()> {
        self.rt().spawn(f)
    }

    /// De query zelf; draait altijd op de eigen runtime (daar hoort de SurrealDB-client).
    async fn uitvoeren(self, sql: String, vars: Value) -> anyhow::Result<Uitkomst> {
        let slot = self.s.slot.clone();
        let _g = slot.lock().await;
        self.ruw(sql, vars).await
    }

    /// Query zonder het slot te nemen (de aanroeper heeft het al, zie [`Vast`]).
    async fn ruw(self, sql: String, vars: Value) -> anyhow::Result<Uitkomst> {
        let mut q = self.s.sdb.query(sql);
        if vars.as_object().is_some_and(|o| !o.is_empty()) {
            q = q.bind(vars);
        }
        let mut r = q.await.map_err(schone_fout)?.check().map_err(schone_fout)?;
        let n = r.num_statements();
        let mut uit = Vec::with_capacity(n);
        for i in 0..n {
            let v: surrealdb::types::Value = r.take(i).map_err(schone_fout)?;
            uit.push(v.into_json_value());
        }
        Ok(Uitkomst(uit))
    }

    /// SurrealQL uitvoeren met variabelen (een JSON-object, `$naam` in de query). Asynchroon.
    pub async fn sql_async(&self, sql: String, vars: Value) -> anyhow::Result<Uitkomst> {
        self.rt().spawn(self.clone().uitvoeren(sql, vars)).await.context("databasetaak")?
    }

    /// SurrealQL uitvoeren met variabelen, synchroon.
    pub fn sql(&self, sql: &str, vars: Value) -> anyhow::Result<Uitkomst> {
        self.blok(self.clone().uitvoeren(sql.to_string(), vars))
    }

    /// Het databaseslot vasthouden over meerdere queries (lezen, beslissen in Rust, schrijven), zoals een
    /// SQLite-transactie zonder terugdraaien. Niet nesten: andere `Db`-aanroepen wachten tot de guard weg is.
    pub fn vast(&self) -> Vast {
        let slot = self.s.slot.clone();
        let g = self.blok(async move { slot.lock_owned().await });
        Vast { db: self.clone(), _g: g }
    }

    /// Kort: rijen van het eerste statement.
    pub fn rijen<T: DeserializeOwned>(&self, sql: &str, vars: Value) -> anyhow::Result<Vec<T>> {
        self.sql(sql, vars)?.alle(0)
    }

    /// Kort: eerste rij van het eerste statement.
    pub fn rij<T: DeserializeOwned>(&self, sql: &str, vars: Value) -> anyhow::Result<Option<T>> {
        self.sql(sql, vars)?.eerste(0)
    }

    /// Kort: uitvoeren zonder resultaat.
    pub fn doe(&self, sql: &str, vars: Value) -> anyhow::Result<()> {
        self.sql(sql, vars).map(drop)
    }

    /// Aantal rijen dat een `... RETURN BEFORE`/`RETURN AFTER`-statement raakte.
    fn geraakt(&self, sql: &str, vars: Value) -> anyhow::Result<usize> {
        Ok(self.rijen::<Value>(sql, vars)?.len())
    }

    // ---------- sleutel/waarde (team_meta) ----------

    pub fn meta(&self, k: &str) -> Option<String> {
        self.rij::<String>("SELECT VALUE v FROM type::record('team_meta', $k)", json!({ "k": k })).ok().flatten()
    }

    pub fn zet_meta(&self, k: &str, v: &str) -> anyhow::Result<()> {
        self.doe("UPSERT type::record('team_meta', $k) SET k = $k, v = $v", json!({ "k": k, "v": v }))
    }

    pub fn aantal(&self, tabel: &str) -> i64 {
        self.rij::<i64>("RETURN count((SELECT id FROM type::table($t)))", json!({ "t": tabel })).ok().flatten().unwrap_or(0)
    }

    // ---------- gebruikers ----------

    /// Graafranden `users -> lid_van -> groepen` gelijkzetten met de groepenlijst van de gebruiker.
    pub(crate) const GROEPEN_BIJWERKEN: &'static str = "
        LET $u = type::record('users', $username);
        DELETE lid_van WHERE in = $u;
        FOR $g IN (SELECT VALUE groups FROM ONLY $u) ?? [] {
            UPSERT type::record('groepen', $g) SET naam = $g;
            RELATE $u->lid_van->(type::record('groepen', $g));
        };";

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
        self.doe(
            &format!(
                "BEGIN; CREATE type::record('users', $username) SET username = $username, password = $h, role = $role,
                   groups = $groups, active = true, created = $nu; {} COMMIT;",
                Self::GROEPEN_BIJWERKEN
            ),
            json!({ "username": username, "h": h, "role": role, "groups": groups, "nu": now() }),
        )
        .map_err(|e| anyhow::anyhow!("creating user {username}: {e}"))
    }

    pub fn set_password(&self, username: &str, password: &str) -> anyhow::Result<()> {
        let h = hash_password(password)?;
        if self.geraakt("UPDATE type::record('users', $u) SET password = $h RETURN AFTER", json!({ "u": username, "h": h }))? == 0 {
            bail!("onbekende gebruiker");
        }
        Ok(())
    }

    pub fn update_user(&self, username: &str, role: Option<&str>, groups: Option<&[String]>, active: Option<bool>) -> anyhow::Result<()> {
        let mut sql = String::from("BEGIN;");
        if let Some(r) = role {
            let r = rol_intern(r);
            if !matches!(r, "user" | "kijker" | "team_lead" | "marshal" | "admin" | "server_admin") {
                bail!("rol moet user, admin of kijker zijn");
            }
            sql += "UPDATE type::record('users', $username) SET role = $role;";
        }
        if groups.is_some() {
            sql += "UPDATE type::record('users', $username) SET groups = $groups;";
            sql += Self::GROEPEN_BIJWERKEN;
        }
        if active.is_some() {
            sql += "UPDATE type::record('users', $username) SET active = $active;";
        }
        sql += "COMMIT;";
        self.doe(
            &sql,
            json!({ "username": username, "role": role.map(rol_intern), "groups": groups, "active": active }),
        )
    }

    /// Gebruikersnaam wijzigen, overal tegelijk (certificaten, apparaten, sessies, koppelcodes, bestanden,
    /// team, graafranden): gekoppelde telefoons blijven werken (het certificaat wordt op serienummer opgezocht).
    pub fn rename_user(&self, oud: &str, nieuw: &str) -> anyhow::Result<()> {
        valid_username(nieuw)?;
        if oud == nieuw {
            return Ok(());
        }
        self.doe(
            &format!(
                "BEGIN;
                 LET $o = type::record('users', $oud);
                 LET $n = type::record('users', $nieuw);
                 IF (SELECT id FROM ONLY $n) != NONE {{ THROW 'die gebruikersnaam bestaat al' }};
                 LET $rij = SELECT * OMIT id FROM ONLY $o;
                 IF $rij = NONE {{ THROW 'onbekende gebruiker' }};
                 CREATE $n CONTENT $rij;
                 UPDATE $n SET username = $nieuw;
                 DELETE lid_van WHERE in = $o;
                 LET $apparaten = SELECT VALUE out FROM bezit WHERE in = $o;
                 DELETE bezit WHERE in = $o;
                 FOR $e IN $apparaten {{ RELATE $n->bezit->$e; }};
                 DELETE $o;
                 UPDATE certs SET username = $nieuw WHERE username = $oud;
                 UPDATE euds SET username = $nieuw WHERE username = $oud;
                 UPDATE sessions SET username = $nieuw WHERE username = $oud;
                 UPDATE koppelcodes SET username = $nieuw WHERE username = $oud;
                 UPDATE files SET uploader = $nieuw WHERE uploader = $oud;
                 UPDATE skirm_stemmen SET username = $nieuw WHERE username = $oud;
                 UPDATE skirm_stemmen SET rijdt_mee = $nieuw WHERE rijdt_mee = $oud;
                 UPDATE skirm_rijders SET username = $nieuw WHERE username = $oud;
                 LET $username = $nieuw;
                 {}
                 COMMIT;",
                Self::GROEPEN_BIJWERKEN
            ),
            json!({ "oud": oud, "nieuw": nieuw }),
        )
    }

    /// Federatie: alle accounts met wachtwoord-hash (centrale kant).
    pub fn users_met_hash(&self) -> Vec<(String, String, String, String, bool)> {
        #[derive(serde::Deserialize)]
        struct R {
            username: String,
            password: String,
            role: String,
            #[serde(default)]
            groups: Value,
            active: bool,
        }
        self.rijen::<R>("SELECT username, password, role, groups, active FROM users ORDER BY username", json!({}))
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.username, r.password, r.role, groepen_lijst(&r.groups).join(","), r.active))
            .collect()
    }

    /// Federatie: account van de centrale server overnemen (veldkant), met hash.
    pub fn sync_user(&self, username: &str, hash: &str, role: &str, groups: &str, active: bool) -> anyhow::Result<()> {
        valid_username(username)?;
        let groepen = groepen_lijst(&Value::String(groups.into()));
        self.doe(
            &format!(
                "BEGIN; UPSERT type::record('users', $username) SET username = $username, password = $h, role = $role,
                   groups = $groups, active = $active, created = created ?? $nu; {} COMMIT;",
                Self::GROEPEN_BIJWERKEN
            ),
            json!({ "username": username, "h": hash, "role": role, "groups": groepen, "active": active, "nu": now() }),
        )
    }

    /// Federatie: certificaat van de centrale server overnemen (veldkant).
    pub fn sync_cert(&self, r: &CertRow) -> anyhow::Result<()> {
        self.doe(
            "UPSERT type::record('certs', $serial) CONTENT { serial: $serial, username: $username, uid: $uid, issued: $issued,
               expires: $expires, revoked: $revoked }",
            json!({ "serial": r.serial, "username": r.username, "uid": r.uid, "issued": r.issued, "expires": r.expires, "revoked": r.revoked }),
        )
    }

    pub fn delete_user(&self, username: &str) -> anyhow::Result<()> {
        self.doe(
            "BEGIN;
             LET $u = type::record('users', $username);
             DELETE lid_van WHERE in = $u;
             DELETE bezit WHERE in = $u;
             DELETE $u;
             DELETE sessions WHERE username = $username;
             -- certificaten van een verwijderde gebruiker direct intrekken
             UPDATE certs SET revoked = $nu WHERE username = $username AND revoked = NULL;
             COMMIT;",
            json!({ "username": username, "nu": now() }),
        )
    }

    pub fn user(&self, username: &str) -> Option<User> {
        self.rij::<UserRij>(&format!("SELECT {USER_VELDEN} FROM type::record('users', $u)"), json!({ "u": username }))
            .ok()
            .flatten()
            .map(User::from)
    }

    pub fn users(&self) -> Vec<User> {
        self.rijen::<UserRij>(&format!("SELECT {USER_VELDEN} FROM users ORDER BY username"), json!({}))
            .unwrap_or_default()
            .into_iter()
            .map(User::from)
            .collect()
    }

    /// Wachtwoord controleren; alleen actieve gebruikers.
    pub fn verify(&self, username: &str, password: &str) -> Option<User> {
        let hash: String = self
            .rij("SELECT VALUE password FROM type::record('users', $u) WHERE active = true", json!({ "u": username }))
            .ok()
            .flatten()?;
        verify_hash(password, &hash).then(|| self.user(username)).flatten()
    }

    // ---------- certificaten ----------

    pub fn add_cert(&self, serial: &str, username: &str, uid: Option<&str>, issued: &str, expires: &str) -> anyhow::Result<()> {
        self.doe(
            "UPSERT type::record('certs', $serial) CONTENT { serial: $serial, username: $username, uid: $uid, issued: $issued,
               expires: $expires, revoked: NULL }",
            json!({ "serial": serial, "username": username, "uid": uid, "issued": issued, "expires": expires }),
        )
    }

    pub fn certs(&self, username: Option<&str>) -> Vec<CertRow> {
        self.rijen(
            "SELECT serial, username, uid, issued, expires, revoked FROM certs WHERE $u = NULL OR username = $u ORDER BY issued DESC",
            json!({ "u": username }),
        )
        .unwrap_or_default()
    }

    pub fn revoke_cert(&self, serial: &str) -> anyhow::Result<bool> {
        Ok(self.geraakt(
            "UPDATE type::record('certs', $s) SET revoked = $nu WHERE revoked = NULL RETURN AFTER",
            json!({ "s": serial, "nu": now() }),
        )? > 0)
    }

    /// Mag een clientcertificaat verbinden? Bekend, niet ingetrokken en de gebruiker is actief.
    /// Certificaten die niet in de database staan (bijv. door de CLI vóór deze versie uitgegeven) worden geweigerd.
    pub fn cert_ok(&self, serial: &str) -> Option<String> {
        self.rij(
            "SELECT VALUE username FROM type::record('certs', $s)
             WHERE revoked = NULL AND type::record('users', username).active = true",
            json!({ "s": serial }),
        )
        .ok()
        .flatten()
    }

    // ---------- apparaten (EUD's) ----------

    pub fn upsert_eud(&self, e: &Eud) {
        let r = self.doe(
            "LET $id = type::record('euds', $uid);
             UPSERT $id SET uid = $uid, callsign = $callsign, username = $username ?? username,
               device = $device ?? device, os = $os ?? os, platform = $platform ?? platform, version = $version ?? version,
               team = $team, role = $role, lat = $lat, lon = $lon, pos = $pos, last_seen = $last_seen, connected = $connected;
             IF $username != NULL {
                 LET $u = type::record('users', $username);
                 IF (SELECT id FROM bezit WHERE in = $u AND out = $id) = [] { DELETE bezit WHERE out = $id; RELATE $u->bezit->$id; };
             };",
            json!({
                "uid": e.uid, "callsign": e.callsign, "username": e.username, "device": e.device, "os": e.os,
                "platform": e.platform, "version": e.version, "team": e.team, "role": e.role, "lat": e.lat, "lon": e.lon,
                "pos": punt(e.lat, e.lon), "last_seen": e.last_seen, "connected": e.connected,
            }),
        );
        if let Err(err) = r {
            tracing::warn!("saving EUD: {err}");
        }
    }

    pub fn set_eud_connected(&self, uid: &str, connected: bool) {
        let _ = self.doe(
            "UPDATE type::record('euds', $uid) SET connected = $c, last_seen = $nu",
            json!({ "uid": uid, "c": connected, "nu": now() }),
        );
    }

    pub fn reset_connected(&self) {
        let _ = self.doe("UPDATE euds SET connected = false", json!({}));
    }

    const EUD_VELDEN: &'static str = "uid, callsign, username, device, os, platform, version, team, role, lat, lon, last_seen, connected";

    pub fn euds(&self) -> Vec<Eud> {
        self.rijen(&format!("SELECT {} FROM euds ORDER BY callsign", Self::EUD_VELDEN), json!({})).unwrap_or_default()
    }

    /// Geo: apparaten binnen `meter` van een punt, dichtstbijzijnde eerst (met afstand in meters).
    pub fn euds_in_straal(&self, lat: f64, lon: f64, meter: f64) -> anyhow::Result<Vec<Value>> {
        self.sql(
            &format!(
                "LET $p = {{ type: 'Point', coordinates: [<float>$lon, <float>$lat] }};
                 SELECT {}, math::round(geo::distance(pos, $p)) AS afstand_m FROM euds
                 WHERE pos != NONE AND pos != NULL AND geo::distance(pos, $p) <= $m ORDER BY afstand_m",
                Self::EUD_VELDEN
            ),
            json!({ "lat": lat, "lon": lon, "m": meter }),
        )?
        .alle(1)
    }

    /// Graaf: leden van een groep (team) met hun apparaten, via `groepen <- lid_van <- users -> bezit -> euds`.
    pub fn graaf_groep(&self, groep: &str) -> anyhow::Result<Value> {
        let mut u = self.sql(
            "SELECT naam,
                (SELECT username, role, active,
                    (SELECT uid, callsign, lat, lon, last_seen, connected FROM ->bezit->euds) AS apparaten
                 FROM <-lid_van<-users ORDER BY username) AS leden
             FROM ONLY type::record('groepen', $g)",
            json!({ "g": groep }),
        )?;
        Ok(u.waarde(0))
    }

    /// Graaf: alle groepen met leden en hun apparaten (voor de webapp).
    pub fn graaf_alles(&self) -> anyhow::Result<Vec<skirmtak_api::GraafGroep>> {
        self.rijen(
            "SELECT naam,
                (SELECT username, role, active,
                    (SELECT uid, callsign, lat, lon, last_seen, connected FROM ->bezit->euds ORDER BY uid) AS apparaten
                 FROM <-lid_van<-users ORDER BY username) AS leden
             FROM groepen ORDER BY naam",
            json!({}),
        )
    }

    /// Graaf: alle groepen met het aantal leden en verbonden apparaten.
    pub fn graaf_overzicht(&self) -> anyhow::Result<Vec<Value>> {
        self.rijen(
            "SELECT naam, count(<-lid_van<-users) AS leden,
                count(<-lid_van<-users->bezit->euds[WHERE connected = true]) AS verbonden
             FROM groepen ORDER BY naam",
            json!({}),
        )
    }

    // ---------- CoT-geschiedenis ----------

    pub fn insert_cots(&self, rows: &[(crate::cot::Event, Option<String>, String)]) -> anyhow::Result<()> {
        if rows.is_empty() {
            return Ok(());
        }
        let ontvangen = crate::cot::ts(0);
        let rijen: Vec<Value> = rows
            .iter()
            .map(|(e, sender, xml)| {
                let n = self.s.cot_seq.fetch_add(1, Ordering::SeqCst) + 1;
                json!({
                    "id": n, "uid": e.uid, "type": e.cot_type, "callsign": e.callsign, "sender": sender,
                    "lat": e.lat, "lon": e.lon, "pos": punt(Some(e.lat), Some(e.lon)), "time": e.time, "received": ontvangen, "xml": xml,
                })
            })
            .collect();
        self.doe(
            "BEGIN; FOR $r IN $rijen { CREATE type::record('cot', $r.id) CONTENT $r.{uid, type, callsign, sender, lat, lon, pos, time, received, xml} }; COMMIT;",
            json!({ "rijen": rijen }),
        )
    }

    pub fn prune_cots(&self, days: u32) -> usize {
        let grens = (chrono::Utc::now() - chrono::Duration::days(days as i64)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        self.geraakt("DELETE cot WHERE received < $g RETURN BEFORE", json!({ "g": grens })).unwrap_or(0)
    }

    /// Laatste bericht per uid (voor `/Marti/api/cot/xml/<uid>`).
    pub fn latest_cot(&self, uid: &str) -> Option<String> {
        // ORDER BY mag alleen op velden in de projectie
        self.rij("RETURN (SELECT xml, id FROM cot WHERE uid = $uid ORDER BY id DESC LIMIT 1)[0].xml", json!({ "uid": uid })).ok().flatten()
    }

    /// Spoor van één uid: (tijd, lat, lon), oudste eerst.
    pub fn track(&self, uid: &str, since: Option<&str>, until: Option<&str>) -> Vec<(String, f64, f64)> {
        #[derive(serde::Deserialize)]
        struct P {
            t: String,
            lat: f64,
            lon: f64,
        }
        self.rijen::<P>(
            "SELECT time ?? received AS t, lat, lon, id FROM cot WHERE uid = $uid AND string::starts_with(type, 'a-')
               AND lat != NULL AND lon != NULL
               AND ($since = NULL OR received >= $since) AND ($until = NULL OR received <= $until) ORDER BY id",
            json!({ "uid": uid, "since": since, "until": until }),
        )
        .unwrap_or_default()
        .into_iter()
        .map(|p| (p.t, p.lat, p.lon))
        .collect()
    }

    // ---------- bestanden ----------

    #[allow(clippy::too_many_arguments)]
    pub fn add_file(&self, hash: &str, name: &str, mime: &str, size: i64, uploader: Option<&str>, creator_uid: Option<&str>, keywords: &str) -> anyhow::Result<()> {
        self.doe(
            "LET $id = type::record('files', $hash);
             IF (SELECT id FROM ONLY $id) != NONE { UPDATE $id SET name = $name, keywords = $keywords }
             ELSE { CREATE $id CONTENT { hash: $hash, name: $name, mime: $mime, size: $size, uploader: $uploader,
                 creator_uid: $creator_uid, keywords: $keywords, tool: 'public', created: $nu } };",
            json!({ "hash": hash, "name": name, "mime": mime, "size": size, "uploader": uploader, "creator_uid": creator_uid, "keywords": keywords, "nu": now() }),
        )
    }

    const FILE_VELDEN: &'static str = "hash, name, mime, size, uploader, creator_uid, keywords, tool, created";

    pub fn file(&self, hash: &str) -> Option<FileRow> {
        self.rij(&format!("SELECT {} FROM type::record('files', $h)", Self::FILE_VELDEN), json!({ "h": hash })).ok().flatten()
    }

    pub fn files(&self, keyword: Option<&str>, public_only: bool) -> Vec<FileRow> {
        self.rijen(
            &format!(
                "SELECT {} FROM files
                 WHERE ($k = NULL OR string::contains(string::lowercase(keywords), string::lowercase($k))
                        OR string::contains(string::lowercase(name), string::lowercase($k)))
                   AND ($p = false OR tool = 'public') ORDER BY created DESC",
                Self::FILE_VELDEN
            ),
            json!({ "k": keyword, "p": public_only }),
        )
        .unwrap_or_default()
    }

    pub fn set_file_tool(&self, hash: &str, tool: &str) -> bool {
        self.geraakt("UPDATE type::record('files', $h) SET tool = $t RETURN AFTER", json!({ "h": hash, "t": tool })).unwrap_or(0) > 0
    }

    pub fn delete_file(&self, hash: &str) -> bool {
        self.geraakt("DELETE type::record('files', $h) RETURN BEFORE", json!({ "h": hash })).unwrap_or(0) > 0
    }

    // ---------- sessies en API-tokens ----------

    pub fn new_session(&self, username: &str, hours: i64) -> String {
        let token = random_token();
        let exp = (chrono::Utc::now() + chrono::Duration::hours(hours)).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let _ = self.doe(
            "DELETE sessions WHERE expires < $nu;
             CREATE type::record('sessions', $t) CONTENT { token: $t, username: $u, expires: $exp };",
            json!({ "t": token, "u": username, "exp": exp, "nu": now() }),
        );
        token
    }

    pub fn session_user(&self, token: &str) -> Option<User> {
        let u: String = self
            .rij("SELECT VALUE username FROM type::record('sessions', $t) WHERE expires > $nu", json!({ "t": token, "nu": now() }))
            .ok()
            .flatten()?;
        self.user(&u).filter(|u| u.active)
    }

    pub fn end_session(&self, token: &str) {
        let _ = self.doe("DELETE type::record('sessions', $t)", json!({ "t": token }));
    }

    pub fn new_api_token(&self, name: &str) -> anyhow::Result<String> {
        let token = random_token();
        let h = sha256_hex(token.as_bytes());
        self.doe(
            "CREATE type::record('api_tokens', $h) CONTENT { hash: $h, name: $n, created: $nu }",
            json!({ "h": h, "n": name, "nu": now() }),
        )?;
        Ok(token)
    }

    pub fn api_token_name(&self, token: &str) -> Option<String> {
        self.rij("SELECT VALUE name FROM type::record('api_tokens', $h)", json!({ "h": sha256_hex(token.as_bytes()) })).ok().flatten()
    }

    pub fn api_tokens(&self) -> Vec<(String, String)> {
        #[derive(serde::Deserialize)]
        struct T {
            name: String,
            created: String,
        }
        self.rijen::<T>("SELECT name, created FROM api_tokens ORDER BY created", json!({}))
            .unwrap_or_default()
            .into_iter()
            .map(|t| (t.name, t.created))
            .collect()
    }

    pub fn delete_api_token(&self, name: &str) -> bool {
        self.geraakt("DELETE api_tokens WHERE name = $n RETURN BEFORE", json!({ "n": name })).unwrap_or(0) > 0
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
        self.doe(
            "DELETE koppelcodes WHERE expires < $nu OR uses <= 0;
             CREATE type::record('koppelcodes', $h) CONTENT { hash: $h, username: $u, expires: $exp, uses: $uses };",
            json!({ "h": sha256_hex(code.as_bytes()), "u": username, "exp": exp, "uses": uses, "nu": chrono::Utc::now().timestamp() }),
        )?;
        Ok((code, exp))
    }

    /// Gebruiker bij een geldige code (niet verlopen, nog bruikbaar, account actief, geen kijker).
    pub fn koppelcode_user(&self, code: &str) -> Option<User> {
        let code = code.trim().to_lowercase();
        let name: String = self
            .rij(
                "SELECT VALUE username FROM type::record('koppelcodes', $h) WHERE expires >= $nu AND uses > 0",
                json!({ "h": sha256_hex(code.as_bytes()), "nu": chrono::Utc::now().timestamp() }),
            )
            .ok()
            .flatten()?;
        self.user(&name).filter(|u| u.active && !u.is_viewer())
    }

    pub fn use_koppelcode(&self, code: &str) {
        let code = code.trim().to_lowercase();
        let _ = self.doe("UPDATE type::record('koppelcodes', $h) SET uses -= 1", json!({ "h": sha256_hex(code.as_bytes()) }));
    }

    pub fn koppelcode_info(&self, code: &str) -> Option<(String, i64, i64)> {
        #[derive(serde::Deserialize)]
        struct K {
            username: String,
            expires: i64,
            uses: i64,
        }
        let code = code.trim().to_lowercase();
        self.rij::<K>("SELECT username, expires, uses FROM type::record('koppelcodes', $h)", json!({ "h": sha256_hex(code.as_bytes()) }))
            .ok()
            .flatten()
            .map(|k| (k.username, k.expires, k.uses))
    }

    const PROFIEL_VELDEN: &'static str = "username, display, bio, replica, rol_voorkeur, avatar_url, avatar_kleur, publiek, updated";

    pub fn speler_profiel(&self, username: &str) -> SpelerProfiel {
        let u = username.trim().to_lowercase();
        self.rij(&format!("SELECT {} FROM type::record('speler_profielen', $u)", Self::PROFIEL_VELDEN), json!({ "u": u }))
            .ok()
            .flatten()
            .unwrap_or_else(|| SpelerProfiel { username: u, ..Default::default() })
    }

    pub fn alle_speler_profielen(&self) -> Vec<SpelerProfiel> {
        self.rijen(&format!("SELECT {} FROM speler_profielen ORDER BY username", Self::PROFIEL_VELDEN), json!({})).unwrap_or_default()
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
        self.doe(
            "UPSERT type::record('speler_profielen', $u) CONTENT { username: $u, display: $display, bio: $bio, replica: $replica,
               rol_voorkeur: $rol, avatar_url: $url, avatar_kleur: $kleur, publiek: $publiek, updated: $nu }",
            json!({
                "u": u, "display": display, "bio": bio, "replica": replica, "rol": rol_voorkeur, "url": safe_url,
                "kleur": kleur, "publiek": p.publiek, "nu": now(),
            }),
        )?;
        Ok(self.speler_profiel(&u))
    }

    pub fn nieuwe_aanvraag(&self, username: &str, naam: &str, opmerking: &str, team: &str) -> anyhow::Result<i64> {
        let u = username.trim().to_lowercase();
        valid_username(&u)?;
        if self.user(&u).is_some() {
            bail!("dit callsign bestaat al");
        }
        let n_open: i64 =
            self.rij("RETURN count((SELECT id FROM account_aanvragen WHERE status = 'open'))", json!({})).ok().flatten().unwrap_or(0);
        if n_open >= 200 {
            bail!("te veel openstaande aanvragen");
        }
        let naam: String = naam.trim().chars().take(60).collect();
        let opm: String = opmerking.trim().chars().take(300).collect();
        let team: String = team.trim().chars().take(40).collect();
        // de UNIQUE-index op username weigert een tweede aanvraag
        self.nieuw_record(
            "account_aanvragen",
            json!({ "username": u, "naam": naam, "opmerking": opm, "team": team, "status": "open", "created": now() }),
        )
        .map_err(|_| anyhow::anyhow!("er bestaat al een aanvraag voor dit callsign"))
    }

    pub fn account_aanvragen(&self) -> Vec<Value> {
        self.rijen(
            "SELECT record::id(id) AS id, username, naam, opmerking, team, status, created,
                (IF status = 'open' THEN 0 ELSE 1 END) AS volgorde
             FROM account_aanvragen ORDER BY volgorde, id DESC LIMIT 100",
            json!({}),
        )
        .unwrap_or_default()
        .into_iter()
        .map(|mut v: Value| {
            if let Some(o) = v.as_object_mut() {
                o.remove("volgorde");
            }
            v
        })
        .collect()
    }

    pub fn aanvraag_by_id(&self, id: i64) -> Option<(String, String, String)> {
        #[derive(serde::Deserialize)]
        struct A {
            username: String,
            team: String,
            status: String,
        }
        self.rij::<A>("SELECT username, team, status FROM type::record('account_aanvragen', $id)", json!({ "id": id }))
            .ok()
            .flatten()
            .map(|a| (a.username, a.team, a.status))
    }

    pub fn set_aanvraag_status(&self, id: i64, status: &str) -> anyhow::Result<()> {
        self.doe("UPDATE type::record('account_aanvragen', $id) SET status = $s", json!({ "id": id, "s": status }))
    }

    pub fn alle_rol_rechten(&self) -> Vec<Value> {
        let standaarden = [
            ("server_admin", "Serverbeheerder (onderhoud)", true, true, true, true, true, true, true, true),
            ("admin", "Team- / speeldag-admin", true, true, true, true, false, false, true, false),
            ("marshal", "Spelleiding / Marshal", true, true, false, false, false, false, true, false),
            ("team_lead", "Teamleider", false, true, false, false, false, false, true, false),
            ("user", "Speler", false, false, false, false, false, false, false, false),
            ("kijker", "Kijker (alleen lezen)", false, false, false, false, false, false, false, false),
        ];
        #[derive(serde::Deserialize)]
        struct R {
            rol: String,
            rechten: Value,
        }
        let opgeslagen: Vec<R> = self.rijen("SELECT rol, rechten FROM rol_rechten", json!({})).unwrap_or_default();
        standaarden
            .iter()
            .map(|(rol, label, zie, omr, aan, sp, fl, vk, mm, sb)| {
                if let Some(r) = opgeslagen.iter().find(|r| r.rol == *rol) {
                    // oude import: rechten als JSON-tekst
                    let v = match &r.rechten {
                        Value::String(s) => serde_json::from_str(s).unwrap_or(Value::Null),
                        v => v.clone(),
                    };
                    if let Value::Object(mut o) = v {
                        o.insert("rol".into(), json!(rol));
                        o.insert("label".into(), json!(label));
                        return Value::Object(o);
                    }
                }
                json!({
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

    pub fn set_rol_rechten(&self, rol: &str, rechten: &Value) -> anyhow::Result<()> {
        let r = rol.trim().to_lowercase();
        if !["server_admin", "admin", "marshal", "team_lead", "user", "kijker"].contains(&r.as_str()) {
            bail!("onbekende rol: {r}");
        }
        self.doe("UPSERT type::record('rol_rechten', $r) CONTENT { rol: $r, rechten: $v }", json!({ "r": r, "v": rechten }))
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
        if self.aantal("todo_items") > 0 {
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

    pub fn todo_lijst(&self) -> Vec<Value> {
        self.seed_todo_als_leeg();
        self.rijen(
            "SELECT record::id(id) AS id, titel, beschrijving, auteur, categorie, status, created,
                (IF status = 'bezig' THEN 0 ELSE IF status = 'open' THEN 1 ELSE 2 END) AS volgorde
             FROM todo_items ORDER BY volgorde, id DESC",
            json!({}),
        )
        .unwrap_or_default()
        .into_iter()
        .map(|mut v: Value| {
            if let Some(o) = v.as_object_mut() {
                o.remove("volgorde");
            }
            v
        })
        .collect()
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
        self.nieuw_record(
            "todo_items",
            json!({ "titel": t, "beschrijving": b, "auteur": a, "categorie": cat, "status": "open", "created": now() }),
        )
    }

    /// Record met een oplopend nummer aanmaken (zoals `INTEGER PRIMARY KEY AUTOINCREMENT`); geeft het nummer.
    pub fn nieuw_record(&self, tabel: &str, inhoud: Value) -> anyhow::Result<i64> {
        let mut u = self.sql(
            "BEGIN;
             LET $n = fn::volgend($t);
             CREATE type::record($t, $n) CONTENT $inhoud;
             COMMIT;
             RETURN $n;",
            json!({ "t": tabel, "inhoud": inhoud }),
        )?;
        let n = u.0.len();
        let id: Option<i64> = u.eerste(n.saturating_sub(1))?;
        id.ok_or_else(|| anyhow::anyhow!("geen nummer van de teller"))
    }

    pub fn set_todo_status(&self, id: i64, status: &str) -> anyhow::Result<()> {
        let st = match status.trim().to_lowercase().as_str() {
            "open" => "open",
            "bezig" => "bezig",
            "klaar" => "klaar",
            _ => bail!("ongeldige status"),
        };
        self.doe("UPDATE type::record('todo_items', $id) SET status = $s", json!({ "id": id, "s": st }))
    }

    pub fn delete_todo(&self, id: i64) -> anyhow::Result<()> {
        self.doe("DELETE type::record('todo_items', $id)", json!({ "id": id }))
    }
}

/// Zie [`Db::vast`].
pub struct Vast {
    db: Db,
    _g: tokio::sync::OwnedMutexGuard<()>,
}

impl Vast {
    pub fn sql(&self, sql: &str, vars: Value) -> anyhow::Result<Uitkomst> {
        self.db.blok(self.db.clone().ruw(sql.to_string(), vars))
    }

    pub fn rij<T: DeserializeOwned>(&self, sql: &str, vars: Value) -> anyhow::Result<Option<T>> {
        self.sql(sql, vars)?.eerste(0)
    }

    pub fn doe(&self, sql: &str, vars: Value) -> anyhow::Result<()> {
        self.sql(sql, vars).map(drop)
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
        let raw: Option<Value> = self.rij("SELECT VALUE data FROM wallboard_projecten:1", json!({})).ok().flatten();
        match raw {
            Some(Value::String(s)) => serde_json::from_str(&s).ok(),
            Some(v) => serde_json::from_value(v).ok(),
            None => None,
        }
        .unwrap_or_default()
    }

    pub fn wallboards_save(&self, projecten: &[skirmtak_api::WallboardProject]) -> anyhow::Result<()> {
        self.doe("UPSERT wallboard_projecten:1 CONTENT { data: $d }", json!({ "d": projecten }))
    }

    pub fn lifestate_lijst(&self) -> Vec<skirmtak_api::SpelerStatusRij> {
        #[derive(serde::Deserialize)]
        struct S {
            username: String,
            status: String,
            sinds: String,
        }
        self.rijen::<S>("SELECT username, status, sinds FROM speler_status ORDER BY username", json!({}))
            .unwrap_or_default()
            .into_iter()
            .map(|s| skirmtak_api::SpelerStatusRij { username: s.username, status: skirmtak_api::SpelerStatus::from_key(&s.status), sinds: s.sinds })
            .collect()
    }

    pub fn lifestate_set(&self, username: &str, status: skirmtak_api::SpelerStatus) -> anyhow::Result<skirmtak_api::SpelerStatusRij> {
        let sinds = now();
        self.doe(
            "UPSERT type::record('speler_status', $u) CONTENT { username: $u, status: $s, sinds: $sinds }",
            json!({ "u": username, "s": status.as_key(), "sinds": sinds }),
        )?;
        Ok(skirmtak_api::SpelerStatusRij { username: username.to_string(), status, sinds })
    }

    pub fn evenement_save(&self, host: &str, regel: &crate::evenement::KoppelRegel) -> anyhow::Result<()> {
        self.doe(
            "UPSERT type::record('evenement_koppelingen', $h) CONTENT { host: $h, regel: $r }",
            json!({ "h": host, "r": serde_json::to_value(regel)? }),
        )
    }

    pub fn evenement_load(&self) -> std::collections::BTreeMap<String, crate::evenement::KoppelRegel> {
        #[derive(serde::Deserialize)]
        struct E {
            host: String,
            regel: Value,
        }
        self.rijen::<E>("SELECT host, regel FROM evenement_koppelingen", json!({}))
            .unwrap_or_default()
            .into_iter()
            .filter_map(|e| {
                let r = match e.regel {
                    Value::String(s) => serde_json::from_str(&s).ok(),
                    v => serde_json::from_value(v).ok(),
                }?;
                Some((e.host, r))
            })
            .collect()
    }

    pub fn checklist_seed_als_leeg(&self) {
        if self.aantal("checklists") > 0 {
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
            let _ = self.nieuw_record("checklists", json!({ "tekst": tekst, "klaar": false, "bijgewerkt_door": "", "bijgewerkt_op": now() }));
        }
    }

    const CHECK_VELDEN: &'static str = "record::id(id) AS id, tekst, klaar, bijgewerkt_door, bijgewerkt_op";

    pub fn checklist_lijst(&self) -> Vec<skirmtak_api::ChecklistItem> {
        self.checklist_seed_als_leeg();
        self.rijen(&format!("SELECT {} FROM checklists ORDER BY id", Self::CHECK_VELDEN), json!({})).unwrap_or_default()
    }

    pub fn checklist_add(&self, tekst: &str, door: &str) -> anyhow::Result<skirmtak_api::ChecklistItem> {
        let t = tekst.trim();
        if t.is_empty() {
            bail!("tekst mag niet leeg zijn");
        }
        let nu = now();
        let id = self.nieuw_record("checklists", json!({ "tekst": t, "klaar": false, "bijgewerkt_door": door, "bijgewerkt_op": nu }))?;
        Ok(skirmtak_api::ChecklistItem { id, tekst: t.to_string(), klaar: false, bijgewerkt_door: door.to_string(), bijgewerkt_op: nu })
    }

    pub fn checklist_toggle(&self, id: i64, door: &str) -> anyhow::Result<Option<skirmtak_api::ChecklistItem>> {
        self.rij(
            &format!(
                "UPDATE type::record('checklists', $id) SET klaar = !klaar, bijgewerkt_door = $door, bijgewerkt_op = $nu
                 RETURN {}",
                Self::CHECK_VELDEN
            ),
            json!({ "id": id, "door": door, "nu": now() }),
        )
    }

    pub fn checklist_delete(&self, id: i64) -> anyhow::Result<bool> {
        Ok(self.geraakt("DELETE type::record('checklists', $id) RETURN BEFORE", json!({ "id": id }))? > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checklist_crud_en_seed() {
        let db = Db::memory();
        let items = db.checklist_lijst();
        assert!(items.len() >= 5);
        let nieuw = db.checklist_add("Batterijen checken", "patrick").unwrap();
        let aan = db.checklist_toggle(nieuw.id, "patrick").unwrap().unwrap();
        assert!(aan.klaar);
        assert_eq!(aan.bijgewerkt_door, "patrick");
        assert!(db.checklist_delete(nieuw.id).unwrap());
        assert!(db.checklist_toggle(nieuw.id, "patrick").unwrap().is_none());
    }

    #[test]
    fn lifestate_opslaan_en_lezen() {
        let db = Db::memory();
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
        let db = Db::memory();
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
        db.add_cert("ab", "gol", None, "x", "y").unwrap();
        assert!(db.rename_user("gol", "romeo").is_err(), "bestaat al");
        assert!(db.rename_user("gol", "Golf").is_err(), "ongeldige naam");
        assert!(db.rename_user("nobody", "x").is_err());
        db.rename_user("gol", "golf").unwrap();
        assert!(db.user("gol").is_none());
        assert_eq!(db.user("golf").unwrap().groups, ["Blauw"]);
        assert!(db.verify("golf", "geheim123").is_some());
        assert_eq!(db.cert_ok("ab").as_deref(), Some("golf"));
        let g = db.graaf_groep("Blauw").unwrap();
        assert_eq!(g["leden"][0]["username"], "golf", "graafrand verhuist mee: {g}");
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
        assert_eq!(db.account_aanvragen()[0]["id"], id);
        assert_eq!(db.aanvraag_by_id(id).unwrap().2, "open");
        db.set_aanvraag_status(id, "goedgekeurd").unwrap();
        assert_eq!(db.aanvraag_by_id(id).unwrap().2, "goedgekeurd");
    }

    #[test]
    fn rol_rechten_opslaan() {
        let db = Db::memory();
        let rollen = db.alle_rol_rechten();
        assert_eq!(rollen.len(), 6);
        db.set_rol_rechten("marshal", &json!({"zie_alles": true, "omroep": true, "aanvragen": true, "spelers": false, "flows_scripts": false, "veld_koppelen": false, "mumble_admin": true})).unwrap();
        let m = db.alle_rol_rechten().into_iter().find(|v| v["rol"] == "marshal").unwrap();
        assert_eq!(m["aanvragen"], true);
        let u_marshal = User { username: "m".into(), role: "marshal".into(), groups: vec![], active: true, created: String::new() };
        let u_sa = User { username: "sa".into(), role: "server_admin".into(), groups: vec![], active: true, created: String::new() };
        let u_user = User { username: "u".into(), role: "user".into(), groups: vec![], active: true, created: String::new() };
        assert!(db.mag(&u_marshal, "aanvragen"));
        assert!(!db.mag(&u_marshal, "server_beheer"));
        assert!(db.mag(&u_sa, "server_beheer"));
        assert!(!db.mag(&u_user, "spelers"));
        assert!(db.set_rol_rechten("onbekend", &json!({})).is_err());
    }

    #[test]
    fn todo_bord_flow() {
        let db = Db::memory();
        let seed = db.todo_lijst();
        assert!(seed.len() >= 8);
        let id = db.add_todo("Night mode kaart checken", "Contrast in donker bos.", "ian", "bug").unwrap();
        assert_eq!(db.todo_lijst()[0]["id"], id, "nieuwste open bovenaan");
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
        assert!(!db.revoke_cert("0a0b").unwrap(), "al ingetrokken");
        assert!(db.cert_ok("0a0b").is_none(), "ingetrokken");

        let t = db.new_session("romeo", 1);
        assert_eq!(db.session_user(&t).unwrap().username, "romeo");
        let a = db.new_api_token("node-red").unwrap();
        assert_eq!(db.api_token_name(&a).as_deref(), Some("node-red"));
        assert_eq!(db.api_tokens().len(), 1);
        assert!(db.delete_api_token("node-red"));
        db.delete_user("romeo").unwrap();
        assert!(db.session_user(&t).is_none());
        assert!(db.user("romeo").is_none());
    }

    #[test]
    fn bestanden() {
        let db = Db::memory();
        db.add_file("aa", "Veld Noord.zip", "application/zip", 10, Some("romeo"), None, "kaart").unwrap();
        db.add_file("aa", "Veld Noord v2.zip", "application/zip", 10, Some("romeo"), None, "kaart,noord").unwrap();
        assert_eq!(db.file("aa").unwrap().name, "Veld Noord v2.zip");
        assert_eq!(db.files(Some("NOORD"), true).len(), 1);
        assert!(db.set_file_tool("aa", "private"));
        assert!(db.files(None, true).is_empty());
        assert!(db.delete_file("aa"));
        assert!(!db.delete_file("aa"));
    }

    #[test]
    fn apparaten_geo_en_graaf() {
        let db = Db::memory();
        db.add_user("romeo", "geheim123", "user", &["Blauw".into()]).unwrap();
        let e = Eud {
            uid: "ANDROID-1".into(),
            callsign: Some("Romeo".into()),
            username: Some("romeo".into()),
            device: None,
            os: None,
            platform: None,
            version: None,
            team: Some("Cyan".into()),
            role: Some("Team Member".into()),
            lat: Some(52.529),
            lon: Some(5.5287),
            last_seen: Some(now()),
            connected: true,
        };
        db.upsert_eud(&e);
        db.upsert_eud(&Eud { uid: "ANDROID-2".into(), username: None, lat: Some(52.6), lon: Some(5.6), ..e.clone() });
        assert_eq!(db.euds().len(), 2);
        let dichtbij = db.euds_in_straal(52.5291, 5.5288, 200.0).unwrap();
        assert_eq!(dichtbij.len(), 1, "{dichtbij:?}");
        assert_eq!(dichtbij[0]["uid"], "ANDROID-1");
        let g = db.graaf_groep("Blauw").unwrap();
        assert_eq!(g["leden"][0]["apparaten"][0]["uid"], "ANDROID-1", "{g}");
        let alles = db.graaf_alles().unwrap();
        assert_eq!(alles[0].leden[0].apparaten[0].uid, "ANDROID-1");
        let o = db.graaf_overzicht().unwrap();
        assert_eq!(o[0]["verbonden"], 1, "{o:?}");
        db.reset_connected();
        assert!(!db.euds()[0].connected);
    }

    #[test]
    fn cot_geschiedenis() {
        let db = Db::memory();
        let xml = crate::cot::emergency("ANDROID-1", "Romeo", "911", 52.5, 5.5, "", false);
        let e = crate::cot::Event::parse(&xml).unwrap();
        db.insert_cots(&[(e.clone(), Some("romeo".into()), xml.to_string()), (e, None, xml.to_string())]).unwrap();
        assert_eq!(db.aantal("cot"), 2);
        assert!(db.latest_cot("ANDROID-1-9-1-1").is_some());
        assert!(db.latest_cot("ANDROID-1").is_none());
        assert_eq!(db.prune_cots(1), 0);
        // na herstart gaat de teller verder
        assert_eq!(db.s.cot_seq.load(Ordering::SeqCst), 2);
    }

    #[test]
    fn meta_sleutels() {
        let db = Db::memory();
        assert!(db.meta("x").is_none());
        db.zet_meta("x", "1").unwrap();
        db.zet_meta("x", "2").unwrap();
        assert_eq!(db.meta("x").as_deref(), Some("2"));
    }
}
