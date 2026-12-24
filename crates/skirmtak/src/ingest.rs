//! Live variabelen voor Wallboard, Flows en Rhai-scripts.
//!
//! Externe apparaten (ESP32-capture-point, chronograaf, scorebord) zetten een waarde met
//! `POST /api/ingest/{key}` (beheerdertoken); `GET /api/ingest/vars` leest ze terug.

use crate::web::{err, Admin, Auth};
use crate::App;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct IngestStore {
    vars: Mutex<BTreeMap<String, String>>,
    #[cfg(feature = "rhai")]
    pub hooks: std::sync::OnceLock<tokio::sync::mpsc::Sender<crate::scripts::Hook>>,
    #[cfg(feature = "rhai")]
    pub loaded: std::sync::OnceLock<Vec<&'static str>>,
}

impl IngestStore {
    pub fn zet(&self, key: String, val: String) {
        let mut g = self.vars.lock().unwrap();
        if g.len() < 256 || g.contains_key(&key) {
            #[cfg(feature = "rhai")]
            if let Some(tx) = self.hooks.get() {
                crate::scripts::enqueue(tx, ("on_ingest", key.clone(), val.clone()));
            }
            g.insert(key, val);
        }
    }

    #[cfg(feature = "rhai")]
    pub fn commit_script(&self, before: &BTreeMap<String, String>, after: BTreeMap<String, String>) -> Result<(), String> {
        let mut current = self.vars.lock().unwrap();
        if *current != *before {
            return Err("ingest veranderde tijdens de uitvoering".into());
        }
        if after.len() > 256 {
            return Err("maximaal 256 variabelen".into());
        }
        // Eén commit onder dezelfde lock. Scriptuitvoer veroorzaakt geen nieuwe hooks.
        *current = after;
        Ok(())
    }

    pub fn snapshot(&self) -> BTreeMap<String, String> {
        self.vars.lock().unwrap().clone()
    }
}

async fn lees_vars(State(app): State<Arc<App>>, Auth(_u): Auth) -> Json<BTreeMap<String, String>> {
    Json(app.ingest.snapshot())
}

async fn zet_var(State(app): State<Arc<App>>, _admin: Admin, Path(key): Path<String>, body: String) -> Response {
    if key.is_empty() || key.len() > 64 || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
        return err(StatusCode::BAD_REQUEST, "ongeldige sleutel (alleen letters, cijfers, _ of -)");
    }
    let val = body.trim().chars().take(1024).collect::<String>();
    app.ingest.zet(key.clone(), val.clone());
    Json(serde_json::json!({ "ok": true, "key": key, "value": val })).into_response()
}

pub fn router() -> Router<Arc<App>> {
    Router::new()
        .route("/api/ingest/vars", get(lees_vars))
        .route("/api/ingest/{key}", post(zet_var))
}

#[cfg(test)]
mod tests {
    use tower::ServiceExt;

    /// Schrijven alleen als beheerder, lezen als ingelogde gebruiker, nooit zonder token.
    #[tokio::test]
    async fn http_rechten() {
        let dir = std::env::temp_dir().join(format!("skirmtak-ingest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut cfg = skirmtak_api::Config::default();
        cfg.data_dir = dir.clone();
        cfg.mumble.enabled = false;
        let db = crate::db::Db::memory();
        db.add_user("baas", "geheim123", "admin", &["*".into()]).unwrap();
        db.add_user("romeo", "geheim123", "user", &["Blauw".into()]).unwrap();
        let app = crate::make_app(cfg, dir.join("skirmtak.toml"), db, false).unwrap();
        let r = crate::web::router(app.clone());
        let token = |wie: &'static str| {
            let r = r.clone();
            async move {
                let body = serde_json::json!({"username": wie, "password": "geheim123"}).to_string();
                let req = axum::http::Request::post("/api/login").header("content-type", "application/json").body(axum::body::Body::from(body)).unwrap();
                let b = axum::body::to_bytes(r.oneshot(req).await.unwrap().into_body(), 1 << 20).await.unwrap();
                serde_json::from_slice::<serde_json::Value>(&b).unwrap()["token"].as_str().unwrap().to_string()
            }
        };
        let doe = |m: &str, pad: &str, token: Option<String>, body: &'static str| {
            let mut req = axum::http::Request::builder().method(m).uri(pad);
            if let Some(t) = token {
                req = req.header("authorization", format!("Bearer {t}"));
            }
            let r = r.clone();
            let req = req.body(axum::body::Body::from(body)).unwrap();
            async move { r.oneshot(req).await.unwrap().status().as_u16() }
        };
        let (baas, romeo) = (token("baas").await, token("romeo").await);
        assert_eq!(doe("POST", "/api/ingest/score_blauw", None, "12").await, 401);
        assert_eq!(doe("POST", "/api/ingest/score_blauw", Some(romeo.clone()), "12").await, 403);
        assert_eq!(doe("POST", "/api/ingest/score%20blauw", Some(baas.clone()), "12").await, 400);
        assert_eq!(doe("POST", "/api/ingest/score_blauw", Some(baas), " 12 \n").await, 200);
        assert_eq!(doe("GET", "/api/ingest/vars", None, "").await, 401);
        assert_eq!(doe("GET", "/api/ingest/vars", Some(romeo), "").await, 200);
        assert_eq!(app.ingest.snapshot().get("score_blauw").map(String::as_str), Some("12"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
