//! Telefoons blokkeren op uid (verloren of gestolen telefoon, iemand die niet meer meedoet): de verbinding gaat
//! dicht zodra de telefoon zich meldt, en inschrijven en profielen ophalen worden geweigerd. Werkt naast het
//! intrekken van certificaten (dat gaat per gebruiker; dit per toestel, ook voor anonieme TCP).

use crate::web::{bad, err, ok, Admin};
use crate::App;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get};
use axum::{Json, Router};
use skirmtak_api::Blokkade;
use rusqlite::params;
use std::collections::HashSet;
use std::sync::{Arc, RwLock};

pub const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS blokkades (
    uid TEXT PRIMARY KEY, callsign TEXT NOT NULL DEFAULT '', reden TEXT NOT NULL DEFAULT '',
    door TEXT NOT NULL DEFAULT '', wanneer TEXT NOT NULL);";

/// Snelle lijst in het geheugen (elk binnenkomend bericht wordt ertegen gecontroleerd).
#[derive(Default)]
pub struct Blokkades(RwLock<HashSet<String>>);

impl Blokkades {
    pub fn laad(db: &crate::db::Db) -> Self {
        let s: HashSet<String> = db
            .met(|c| {
                let mut st = c.prepare("SELECT uid FROM blokkades")?;
                let v = st.query_map([], |r| r.get(0))?.filter_map(Result::ok).collect();
                Ok(v)
            })
            .unwrap_or_default();
        Self(RwLock::new(s))
    }

    pub fn is(&self, uid: &str) -> bool {
        !uid.is_empty() && self.0.read().unwrap().contains(uid)
    }
}

pub fn lijst(app: &App) -> Vec<Blokkade> {
    app.db
        .met(|c| {
            let mut st = c.prepare("SELECT uid,callsign,reden,door,wanneer FROM blokkades ORDER BY wanneer DESC")?;
            let v = st
                .query_map([], |r| Ok(Blokkade { uid: r.get(0)?, callsign: r.get(1)?, reden: r.get(2)?, door: r.get(3)?, wanneer: r.get(4)? }))?
                .filter_map(Result::ok)
                .collect();
            Ok(v)
        })
        .unwrap_or_default()
}

pub fn blokkeer(app: &App, b: &Blokkade, door: &str) -> anyhow::Result<usize> {
    app.db.met(|c| {
        c.execute(
            "INSERT INTO blokkades (uid,callsign,reden,door,wanneer) VALUES (?1,?2,?3,?4,?5)
             ON CONFLICT(uid) DO UPDATE SET reden=?3, door=?4, wanneer=?5",
            params![b.uid, b.callsign, b.reden, door, crate::cot::ts(0)],
        )
    })?;
    app.blok.0.write().unwrap().insert(b.uid.clone());
    // meteen verbreken
    let mut n = 0;
    for c in app.hub.clients().into_iter().filter(|c| c.uid.as_deref() == Some(b.uid.as_str())) {
        app.hub.kick(c.id);
        n += 1;
    }
    tracing::warn!("{door} blocks device {} ({}): {} connection(s) closed", b.uid, b.callsign, n);
    Ok(n)
}

pub fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/blokkades", get(api_lijst).post(api_blokkeer)).route("/api/blokkades/{uid}", delete(api_weg))
}

async fn api_lijst(State(app): State<Arc<App>>, Admin(_): Admin) -> Response {
    Json(lijst(&app)).into_response()
}

async fn api_blokkeer(State(app): State<Arc<App>>, Admin(a): Admin, Json(mut b): Json<Blokkade>) -> Response {
    if a.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkmodus");
    }
    b.uid = b.uid.trim().to_string();
    if b.uid.is_empty() || b.uid == crate::web::HQ_UID {
        return bad("uid ontbreekt");
    }
    if b.callsign.is_empty() {
        b.callsign = app.hub.clients().into_iter().find(|c| c.uid.as_deref() == Some(b.uid.as_str())).and_then(|c| c.callsign).unwrap_or_default();
    }
    match blokkeer(&app, &b, &a.username) {
        Ok(n) => Json(serde_json::json!({ "verbroken": n })).into_response(),
        Err(e) => err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

async fn api_weg(State(app): State<Arc<App>>, Admin(a): Admin, Path(uid): Path<String>) -> Response {
    if a.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkmodus");
    }
    let _ = app.db.met(|c| c.execute("DELETE FROM blokkades WHERE uid=?1", params![uid]));
    app.blok.0.write().unwrap().remove(&uid);
    tracing::info!("{} unblocks device {uid}", a.username);
    ok()
}
