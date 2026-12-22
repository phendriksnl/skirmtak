//! Apparaatprofielen: callsign, teamkleur, rol en eigen ATAK-instellingen per speler (of telefoon), centraal
//! beheerd in de webapp. ATAK haalt ze op bij elke verbinding (`/Marti/api/device/profile/connection`, als
//! "Apply TAK Server profile updates" aan staat; dat zetten onze verbindingspakketten aan) en bij inschrijven
//! (`/Marti/api/tls/profile/enrollment`). Met "nu toepassen" gaat het profiel meteen als datapakket naar de
//! telefoons van die speler.
//!
//! Voorrang (laatste wint): iedereen (`*`,`*`) < gebruiker (`naam`,`*`) < telefoon (`*`,uid) < beide.

use crate::cot::esc;
use crate::web::{bad, err, ok, Admin, HQ_UID};
use crate::App;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use skirmtak_api::i18n::{vertaal, vertaalf};
use skirmtak_api::Profiel;
use rusqlite::{params, OptionalExtension};
use std::collections::BTreeMap;
use std::io::Write;
use std::sync::Arc;

pub const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS profielen (
    username TEXT NOT NULL, uid TEXT NOT NULL,
    callsign TEXT NOT NULL DEFAULT '', team TEXT NOT NULL DEFAULT '', rol TEXT NOT NULL DEFAULT '',
    opties TEXT NOT NULL DEFAULT '{}',
    gewijzigd TEXT NOT NULL,
    PRIMARY KEY (username, uid));";

pub const ROLLEN: [&str; 8] = ["Team Member", "Team Lead", "HQ", "Sniper", "Medic", "Forward Observer", "RTO", "K9"];

fn rij(r: &rusqlite::Row) -> rusqlite::Result<Profiel> {
    Ok(Profiel {
        username: r.get(0)?,
        uid: r.get(1)?,
        callsign: r.get(2)?,
        team: r.get(3)?,
        rol: r.get(4)?,
        opties: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or_default(),
        gewijzigd: r.get(6)?,
    })
}

pub fn lijst(app: &App) -> Vec<Profiel> {
    app.db
        .met(|c| {
            let mut st = c.prepare("SELECT username,uid,callsign,team,rol,opties,gewijzigd FROM profielen ORDER BY username='*' DESC, username, uid")?;
            let v = st.query_map([], rij)?.filter_map(Result::ok).collect();
            Ok(v)
        })
        .unwrap_or_default()
}

fn een(app: &App, user: &str, uid: &str) -> Option<Profiel> {
    app.db
        .met(|c| c.query_row("SELECT username,uid,callsign,team,rol,opties,gewijzigd FROM profielen WHERE username=?1 AND uid=?2", params![user, uid], rij).optional())
        .ok()
        .flatten()
}

pub fn opslaan(app: &App, p: &Profiel) -> anyhow::Result<()> {
    let opties = serde_json::to_string(&p.opties)?;
    let nu = crate::cot::ts(0);
    app.db.met(|c| {
        c.execute(
            "INSERT INTO profielen (username,uid,callsign,team,rol,opties,gewijzigd) VALUES (?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(username,uid) DO UPDATE SET callsign=?3, team=?4, rol=?5, opties=?6, gewijzigd=?7",
            params![p.username, p.uid, p.callsign.trim(), p.team.trim(), p.rol.trim(), opties, nu],
        )
    })?;
    Ok(())
}

/// Samengestelde ATAK-instellingen voor deze speler/telefoon en wanneer er voor het laatst iets veranderde.
pub fn instellingen(app: &App, user: &str, uid: &str) -> (BTreeMap<String, String>, String) {
    let mut m = BTreeMap::new();
    let mut laatst = String::new();
    let lagen = [("*", "*"), (user, "*"), ("*", uid), (user, uid)];
    for (i, (u, d)) in lagen.iter().enumerate() {
        // dezelfde laag niet twee keer (bijv. zonder uid)
        if lagen[..i].contains(&(*u, *d)) || u.is_empty() || d.is_empty() {
            continue;
        }
        let Some(p) = een(app, u, d) else { continue };
        if !p.callsign.is_empty() {
            m.insert("locationCallsign".into(), p.callsign.clone());
        }
        if !p.team.is_empty() {
            m.insert("locationTeam".into(), crate::mesh::kleur(&p.team));
        }
        if !p.rol.is_empty() {
            m.insert("atakRoleType".into(), p.rol.clone());
        }
        m.extend(p.opties.clone());
        laatst = laatst.max(p.gewijzigd);
    }
    (m, laatst)
}

/// `.pref` met de instellingen.
pub fn pref(m: &BTreeMap<String, String>) -> String {
    let entries: String = m
        .iter()
        .map(|(k, v)| {
            let cls = if v == "true" || v == "false" { "Boolean" } else { "String" };
            format!(r#"<entry key="{}" class="class java.lang.{cls}">{}</entry>"#, esc(k), esc(v))
        })
        .collect();
    format!(r#"<?xml version='1.0' standalone='yes'?><preferences><preference version="1" name="com.atakmap.app_preferences">{entries}</preference></preferences>"#)
}

/// Datapakket met het profiel (vaste uid per speler/telefoon, zodat ATAK het oude vervangt).
pub fn pakket(app: &App, user: &str, uid: &str) -> Option<Vec<u8>> {
    let (m, _) = instellingen(app, user, uid);
    if m.is_empty() {
        return None;
    }
    let h = <sha2::Sha256 as sha2::Digest>::digest(format!("pewpatrol-profiel:{user}:{uid}").as_bytes());
    let pid = uuid::Builder::from_random_bytes(h[..16].try_into().ok()?).into_uuid();
    let naam = vertaal(app.cfg.en(), "skirmtak-profiel");
    let man = format!(
        r#"<MissionPackageManifest version="2"><Configuration><Parameter name="uid" value="{pid}"/><Parameter name="name" value="{naam}"/><Parameter name="onReceiveImport" value="true"/><Parameter name="onReceiveDelete" value="true"/></Configuration><Contents><Content ignore="false" zipEntry="profiel/skirmtak.pref"/></Contents></MissionPackageManifest>"#
    );
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("MANIFEST/manifest.xml", o).ok()?;
    z.write_all(man.as_bytes()).ok()?;
    z.start_file("profiel/skirmtak.pref", o).ok()?;
    z.write_all(pref(&m).as_bytes()).ok()?;
    Some(z.finish().ok()?.into_inner())
}

/// Antwoord op de profielvraag van ATAK. `sync_secago` = seconden sinds de vorige keer (−1/leeg = alles).
pub fn voor_atak(app: &App, user: &str, uid: &str, sync_secago: Option<i64>) -> Response {
    let (_, laatst) = instellingen(app, user, uid);
    if let Some(s) = sync_secago.filter(|s| *s >= 0) {
        let sinds = crate::cot::ts(-s);
        if laatst.is_empty() || laatst <= sinds {
            return StatusCode::NO_CONTENT.into_response();
        }
    }
    match pakket(app, user, uid) {
        Some(z) => {
            tracing::info!("profile sent to {user} ({uid})");
            ([(axum::http::header::CONTENT_TYPE, "application/zip"), (axum::http::header::CONTENT_DISPOSITION, "attachment; filename=profile.zip")], z).into_response()
        }
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

// ---------------- webapp ----------------

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/profielen", get(api_lijst).put(api_opslaan))
        .route("/api/profielen/{user}/{uid}", delete(api_weg))
        .route("/api/profielen/{user}/toepassen", post(api_toepassen))
}

async fn api_lijst(State(app): State<Arc<App>>, Admin(_): Admin) -> Response {
    Json(lijst(&app)).into_response()
}

async fn api_opslaan(State(app): State<Arc<App>>, Admin(a): Admin, Json(mut p): Json<Profiel>) -> Response {
    if a.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkmodus");
    }
    if p.username.trim().is_empty() {
        p.username = "*".into();
    }
    if p.uid.trim().is_empty() {
        p.uid = "*".into();
    }
    if p.username != "*" && app.db.user(&p.username).is_none() {
        return bad("onbekende gebruiker");
    }
    if !p.rol.is_empty() && !ROLLEN.contains(&p.rol.as_str()) {
        return bad(format!("rol moet een van {} zijn", ROLLEN.join(", ")));
    }
    p.opties.retain(|k, _| !k.trim().is_empty());
    match opslaan(&app, &p) {
        Ok(()) => {
            tracing::info!("{} changes profile {}/{}", a.username, p.username, p.uid);
            ok()
        }
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_weg(State(app): State<Arc<App>>, Admin(a): Admin, Path((user, uid)): Path<(String, String)>) -> Response {
    if a.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkmodus");
    }
    let _ = app.db.met(|c| c.execute("DELETE FROM profielen WHERE username=?1 AND uid=?2", params![user, uid]));
    ok()
}

/// Profiel nu naar de verbonden telefoons van deze speler (`*` = iedereen) sturen.
async fn api_toepassen(State(app): State<Arc<App>>, Admin(a): Admin, Path(user): Path<String>) -> Response {
    if a.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkmodus");
    }
    let port = app.cfg.listen.marti.rsplit(':').next().unwrap_or("8443").to_string();
    let mut n = 0;
    for c in app.hub.clients() {
        if c.transport == "federatie" || (user != "*" && c.username.as_deref() != Some(user.as_str())) {
            continue;
        }
        let (Some(naam), Some(uid)) = (c.username.clone(), c.uid.clone()) else { continue };
        let Some(z) = pakket(&app, &naam, &uid) else { continue };
        let bestand = vertaalf(app.cfg.en(), "profiel-{}.zip", &[&naam]);
        let hash = match crate::marti::store_file(&app, &z, &bestand, "application/x-zip-compressed", Some(&a.username), Some(HQ_UID), "profiel") {
            Ok(h) => h,
            Err(e) => return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
        };
        let url = format!("https://{}:{port}/Marti/sync/content?hash={hash}", app.cfg.hostname);
        app.hub.send_to(c.id, crate::cot::fileshare(HQ_UID, "HQ", &bestand, &url, &hash, z.len()).into());
        n += 1;
    }
    Json(serde_json::json!({ "telefoons": n })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lagen_en_sync() {
        let dir = std::env::temp_dir().join(format!("pp-profiel-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut cfg = skirmtak_api::Config::default();
        cfg.data_dir = dir.clone();
        cfg.mumble.enabled = false;
        let db = crate::db::Db::memory();
        db.add_user("hotel", "geheim123", "user", &["Blauw".into()]).unwrap();
        let app = crate::make_app(cfg, dir.join("skirmtak.toml"), db, false).unwrap();
        let p = |u: &str, d: &str, team: &str, rol: &str| Profiel { username: u.into(), uid: d.into(), team: team.into(), rol: rol.into(), ..Default::default() };
        opslaan(&app, &Profiel { opties: [("displayServerConnectionWidget".to_string(), "true".to_string())].into(), ..p("*", "*", "Cyan", "") }).unwrap();
        opslaan(&app, &p("hotel", "*", "Rood", "Medic")).unwrap();
        opslaan(&app, &p("*", "ANDROID-tablet", "", "HQ")).unwrap();
        let (m, _) = instellingen(&app, "hotel", "ANDROID-telefoon");
        assert_eq!(m.get("locationTeam").map(String::as_str), Some("Red"), "gebruiker boven iedereen, Nederlands → ATAK");
        assert_eq!(m.get("atakRoleType").map(String::as_str), Some("Medic"));
        assert_eq!(m.get("displayServerConnectionWidget").map(String::as_str), Some("true"));
        let (m, _) = instellingen(&app, "hotel", "ANDROID-tablet");
        assert_eq!(m.get("atakRoleType").map(String::as_str), Some("HQ"), "telefoon boven gebruiker");
        // pakket: zip met manifest en pref
        let z = pakket(&app, "hotel", "ANDROID-telefoon").unwrap();
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(z)).unwrap();
        let mut pref = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("profiel/skirmtak.pref").unwrap(), &mut pref).unwrap();
        assert!(pref.contains(">Red<"));
        // ATAK: zonder syncSecago altijd, met een recente sync niets (niets veranderd sindsdien)
        assert_eq!(voor_atak(&app, "hotel", "x", None).status(), StatusCode::OK);
        assert_eq!(voor_atak(&app, "hotel", "x", Some(-1)).status(), StatusCode::OK);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        assert_eq!(voor_atak(&app, "hotel", "x", Some(0)).status(), StatusCode::NO_CONTENT);
        assert_eq!(voor_atak(&app, "hotel", "x", Some(3600)).status(), StatusCode::OK);
        assert_eq!(voor_atak(&app, "onbekend", "x", Some(0)).status(), StatusCode::NO_CONTENT);
    }

    #[test]
    fn pref_en_klassen() {
        let mut m = BTreeMap::new();
        m.insert("locationTeam".to_string(), "Blue".to_string());
        m.insert("displayServerConnectionWidget".to_string(), "true".to_string());
        let p = pref(&m);
        assert!(p.contains(r#"<entry key="locationTeam" class="class java.lang.String">Blue</entry>"#));
        assert!(p.contains(r#"class="class java.lang.Boolean">true<"#));
        assert!(roxmltree::Document::parse(&p).is_ok());
    }
}
