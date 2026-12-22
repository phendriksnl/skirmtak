//! Gastaccounts via QR (F8): losse spelers op een speeldag scannen één QR-code, kiezen hun
//! callsign en worden direct doorgestuurd naar `/koppel/{code}` voor ATAK/iTAK.

use crate::web::{bad, err, Admin};
use crate::App;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::{Form, Json, Router};
use rand::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Debug, Serialize)]
pub struct GastUitnodiging {
    pub code: String,
    pub groep: String,
    pub uren: i64,
    pub over: u32,
    pub verloopt: i64,
}

#[derive(Default)]
pub struct GastBeheer {
    codes: Mutex<HashMap<String, GastUitnodiging>>,
}

#[derive(Deserialize, Default)]
struct GastAanvraag {
    groep: String,
    #[serde(default)]
    uren: Option<i64>,
    #[serde(default)]
    max_spelers: Option<u32>,
}

#[derive(Deserialize)]
struct GastJoinForm {
    callsign: String,
}

fn maak_code() -> String {
    const W: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut r = rand::thread_rng();
    let s: String = (0..8).map(|_| W[r.gen_range(0..W.len())] as char).collect();
    format!("g-{s}")
}

pub fn geldig_callsign(s: &str) -> Option<String> {
    let c = s.trim().to_lowercase();
    if c.len() < 2 || c.len() > 20 {
        return None;
    }
    if !c.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_') {
        return None;
    }
    Some(c)
}

async fn nieuw(State(app): State<Arc<App>>, Admin(a): Admin, Json(req): Json<GastAanvraag>) -> Response {
    let groep = req.groep.trim().to_string();
    if groep.is_empty() || groep == "*" {
        return bad("kies een geldig team/groep (niet * of leeg)");
    }
    let uren = req.uren.unwrap_or(12).clamp(1, 72);
    let max_spelers = req.max_spelers.unwrap_or(30).clamp(1, 200);
    let verloopt = chrono::Utc::now().timestamp() + uren * 3600;
    let code = maak_code();
    let uit = GastUitnodiging { code: code.clone(), groep: groep.clone(), uren, over: max_spelers, verloopt };
    app.gasten.codes.lock().unwrap().insert(code.clone(), uit.clone());
    tracing::info!("guest invite {code} created by {} for group {groep} ({uren}h, max {max_spelers})", a.username);
    Json(serde_json::json!({
        "code": code,
        "groep": groep,
        "uren": uren,
        "max_spelers": max_spelers,
        "path": format!("/gast/{code}"),
    }))
    .into_response()
}

async fn lijst(State(app): State<Arc<App>>, _admin: Admin) -> Json<Vec<GastUitnodiging>> {
    let nu = chrono::Utc::now().timestamp();
    let mut g = app.gasten.codes.lock().unwrap();
    g.retain(|_, v| v.verloopt > nu && v.over > 0);
    Json(g.values().cloned().collect())
}

async fn pagina(State(app): State<Arc<App>>, Path(code): Path<String>) -> Response {
    let nu = chrono::Utc::now().timestamp();
    let Some(uit) = app.gasten.codes.lock().unwrap().get(&code).filter(|u| u.verloopt > nu && u.over > 0).cloned() else {
        return (StatusCode::NOT_FOUND, Html("<!doctype html><meta charset=utf-8><body style='background:#12161a;color:#e3e7ea;font-family:system-ui;padding:30px'><h1>Uitnodiging verlopen</h1><p>Vraag de spelleiding om een nieuwe QR-code.</p></body>")).into_response();
    };
    let groep = crate::cot::esc(&uit.groep);
    let html = format!(
        r#"<!doctype html><html lang="nl"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Meedoen · SkirmTAK</title>
<style>body{{margin:0;background:#12161a;color:#e3e7ea;font:16px/1.5 system-ui,sans-serif;display:grid;place-items:center;min-height:100vh;padding:16px}}
.kaart{{background:#1b2228;border:1px solid #2e3a42;border-radius:12px;padding:24px;max-width:360px;width:100%}}
h1{{margin:0 0 6px;font-size:24px}} h1 span{{color:#f2a541}} p{{color:#9aa6ae;margin:0 0 16px}}
input{{width:100%;box-sizing:border-box;padding:11px 12px;border-radius:8px;border:1px solid #2e3a42;background:#12161a;color:#e3e7ea;font-size:16px;margin-bottom:12px}}
button{{width:100%;padding:12px;border-radius:8px;border:0;background:#f2a541;color:#1a1205;font-weight:700;font-size:16px;cursor:pointer}}</style></head>
<body><div class="kaart"><h1>SKIRM<span>TAK</span></h1><p>Gastaccount voor team <b>{groep}</b>. Kies je callsign (kleine letters, cijfers, - of _).</p>
<form method="post" action="/gast/{code}"><input name="callsign" placeholder="bijv. ghost" required minlength="2" maxlength="20" pattern="[a-zA-Z0-9_-]+" autofocus><button type="submit">Meedoen →</button></form></div></body></html>"#
    );
    Html(html).into_response()
}

async fn join(State(app): State<Arc<App>>, Path(code): Path<String>, Form(form): Form<GastJoinForm>) -> Response {
    let Some(cs) = geldig_callsign(&form.callsign) else {
        return bad("ongeldige callsign (2-20 tekens: letters, cijfers, - of _)");
    };
    let nu = chrono::Utc::now().timestamp();
    let (groep, uren) = {
        let mut map = app.gasten.codes.lock().unwrap();
        let Some(uit) = map.get_mut(&code).filter(|u| u.verloopt > nu && u.over > 0) else {
            return err(StatusCode::NOT_FOUND, "uitnodiging verlopen of vol");
        };
        uit.over -= 1;
        (uit.groep.clone(), uit.uren)
    };
    let username = format!("gast_{cs}");
    let pw: String = {
        use rand::Rng;
        let mut r = rand::thread_rng();
        (0..20).map(|_| b"abcdefghjkmnpqrstuvwxyz23456789"[r.gen_range(0..31)] as char).collect()
    };
    if app.db.user(&username).is_none() {
        if let Err(e) = app.db.add_user(&username, &pw, "user", &[groep.clone()]) {
            return err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
        }
    }
    let Ok((koppel, _)) = app.db.new_koppelcode(&username, uren, 2) else {
        return err(StatusCode::INTERNAL_SERVER_ERROR, "kon geen koppelcode aanmaken");
    };
    tracing::info!("guest {username} joined group {groep} via invite {code}");
    Redirect::to(&format!("/koppel/{koppel}")).into_response()
}

pub fn router() -> Router<Arc<App>> {
    Router::new()
        .route("/api/gast", get(lijst).post(nieuw))
        .route("/gast/{code}", get(pagina).post(join))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn callsign_validatie() {
        assert_eq!(geldig_callsign("Ghost_1"), Some("ghost_1".into()));
        assert_eq!(geldig_callsign("alpha-2"), Some("alpha-2".into()));
        assert!(geldig_callsign("a").is_none());
        assert!(geldig_callsign("../evil").is_none());
        assert!(geldig_callsign("spatie naam").is_none());
    }
}
