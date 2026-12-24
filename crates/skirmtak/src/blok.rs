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
use serde_json::json;
use std::collections::HashSet;
use std::sync::{Arc, RwLock};

/// Snelle lijst in het geheugen (elk binnenkomend bericht wordt ertegen gecontroleerd).
#[derive(Default)]
pub struct Blokkades(RwLock<HashSet<String>>);

impl Blokkades {
    pub fn laad(db: &crate::db::Db) -> Self {
        let s: HashSet<String> = db.rijen::<String>("SELECT VALUE uid FROM blokkades", json!({})).unwrap_or_default().into_iter().collect();
        Self(RwLock::new(s))
    }

    pub fn is(&self, uid: &str) -> bool {
        !uid.is_empty() && self.0.read().unwrap().contains(uid)
    }
}

pub fn lijst(app: &App) -> Vec<Blokkade> {
    app.db.rijen("SELECT uid, callsign, reden, door, wanneer FROM blokkades ORDER BY wanneer DESC", json!({})).unwrap_or_default()
}

pub fn blokkeer(app: &App, b: &Blokkade, door: &str) -> anyhow::Result<usize> {
    app.db.doe(
        "UPSERT type::record('blokkades', $uid) SET uid = $uid, callsign = callsign ?? $callsign, reden = $reden, door = $door, wanneer = $wanneer",
        json!({ "uid": b.uid, "callsign": b.callsign, "reden": b.reden, "door": door, "wanneer": crate::cot::ts(0) }),
    )?;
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
    let _ = app.db.doe("DELETE type::record('blokkades', $uid)", json!({ "uid": uid }));
    app.blok.0.write().unwrap().remove(&uid);
    tracing::info!("{} unblocks device {uid}", a.username);
    ok()
}
