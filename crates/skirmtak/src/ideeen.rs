//! Ideeënbord voor de teamsite (tak.example.org/atak-overzicht.html, sessie.html): wie wat wil (🔥 eerst, 👍 later,
//! 🤔 twijfel, ✖ niet) en korte notities per idee, gedeeld met iedereen die de pagina open heeft (live sparren).
//!
//! Zonder inloggen, net als de datumprikker: je vult één keer je naam in (onthouden in de browser). Alleen bekende
//! borden, korte teksten en een maximum per bord. Opslag in `team_meta` (`ideeen:<bord>`).

use crate::web::bad;
use crate::App;
use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const BORDEN: &[&str] = &["atak", "sessie"];
const KEUZES: &[&str] = &["eerst", "later", "twijfel", "niet"];
static SLOT: Mutex<()> = Mutex::new(());

#[derive(Default, Serialize, Deserialize)]
struct Bord {
    /// idee → naam → keuze
    #[serde(default)]
    stemmen: BTreeMap<String, BTreeMap<String, String>>,
    /// idee → notities
    #[serde(default)]
    notities: BTreeMap<String, Vec<Notitie>>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Notitie {
    naam: String,
    tekst: String,
    tijd: String,
}

#[derive(Deserialize)]
struct Vraag {
    idee: String,
    naam: String,
    /// keuze zetten; leeg = keuze weghalen
    #[serde(default)]
    keuze: Option<String>,
    /// notitie toevoegen
    #[serde(default)]
    tekst: Option<String>,
    /// eigen notitie weghalen (tijd van die notitie)
    #[serde(default)]
    weg: Option<String>,
}

pub fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/public/ideeen/{bord}", get(lees).post(schrijf).options(|| async { cors(StatusCode::NO_CONTENT.into_response()) }))
}

/// De teamsite staat op een ander domein (tak.example.org) dan de API (tak.example.org).
fn cors(mut r: Response) -> Response {
    let h = r.headers_mut();
    h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET, POST, OPTIONS"));
    h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, HeaderValue::from_static("content-type"));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

fn laden(app: &App, bord: &str) -> Bord {
    let k = format!("ideeen:{bord}");
    app.db
        .met(|c| c.query_row("SELECT v FROM team_meta WHERE k = ?1", [&k], |r| r.get::<_, String>(0)).optional())
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default()
}

fn bewaren(app: &App, bord: &str, b: &Bord) -> anyhow::Result<()> {
    let k = format!("ideeen:{bord}");
    let v = serde_json::to_string(b)?;
    app.db.met(|c| c.execute("INSERT INTO team_meta (k, v) VALUES (?1, ?2) ON CONFLICT(k) DO UPDATE SET v = ?2", [&k, &v]))?;
    Ok(())
}

async fn lees(State(app): State<Arc<App>>, Path(bord): Path<String>) -> Response {
    if !BORDEN.contains(&bord.as_str()) {
        return cors(StatusCode::NOT_FOUND.into_response());
    }
    cors(([(header::CONTENT_TYPE, "application/json")], serde_json::to_string(&laden(&app, &bord)).unwrap_or_default()).into_response())
}

fn schoon(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().trim().chars().take(max).collect()
}

/// Body als tekst: dan stuurt de browser geen CORS-voorvraag.
async fn schrijf(State(app): State<Arc<App>>, Path(bord): Path<String>, body: String) -> Response {
    if !BORDEN.contains(&bord.as_str()) {
        return cors(StatusCode::NOT_FOUND.into_response());
    }
    let Ok(v) = serde_json::from_str::<Vraag>(&body) else { return cors(bad("ongeldige vraag")) };
    let (idee, naam) = (schoon(&v.idee, 60), schoon(&v.naam, 30));
    if idee.is_empty() || naam.is_empty() || !idee.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return cors(bad("idee en naam nodig"));
    }
    let _g = SLOT.lock().unwrap();
    let mut b = laden(&app, &bord);
    if let Some(k) = v.keuze {
        if k.is_empty() {
            if let Some(m) = b.stemmen.get_mut(&idee) {
                m.remove(&naam);
            }
        } else if KEUZES.contains(&k.as_str()) {
            if b.stemmen.len() >= 300 && !b.stemmen.contains_key(&idee) {
                return cors(bad("bord vol"));
            }
            let m = b.stemmen.entry(idee.clone()).or_default();
            if m.len() >= 40 && !m.contains_key(&naam) {
                return cors(bad("te veel stemmen"));
            }
            m.insert(naam.clone(), k);
        } else {
            return cors(bad("onbekende keuze"));
        }
    }
    if let Some(t) = v.tekst {
        let t = schoon(&t, 500);
        if !t.is_empty() {
            let l = b.notities.entry(idee.clone()).or_default();
            if l.len() >= 50 {
                return cors(bad("te veel notities bij dit idee"));
            }
            l.push(Notitie { naam: naam.clone(), tekst: t, tijd: chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string() });
        }
    }
    if let Some(w) = v.weg {
        if let Some(l) = b.notities.get_mut(&idee) {
            l.retain(|n| !(n.tijd == w && n.naam == naam));
        }
    }
    b.stemmen.retain(|_, m| !m.is_empty());
    b.notities.retain(|_, l| !l.is_empty());
    if let Err(e) = bewaren(&app, &bord, &b) {
        return cors(crate::web::err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()));
    }
    cors(([(header::CONTENT_TYPE, "application/json")], serde_json::to_string(&b).unwrap_or_default()).into_response())
}
