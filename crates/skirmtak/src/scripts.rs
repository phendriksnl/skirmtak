//! Optionele pure-Rust sandboxed script-/pluginmodule (`--features rhai`, MIT OR Apache-2.0).
//!
//! Spelregels en simpele automatiseringen als leesbare `.rhai`-scriptjes, zonder C-code en
//! met een harde limiet op het aantal bewerkingen (geen oneindige loops mogelijk).

use crate::web::{bad, err, Auth};
use axum::http::StatusCode;
use crate::App;
use axum::extract::State;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[cfg(feature = "rhai")]
const MAX_OPS: u64 = 50_000;

#[derive(Serialize)]
struct ScriptStatus {
    enabled: bool,
    max_operations: u64,
    hooks: &'static [&'static str],
}

#[derive(Deserialize)]
struct RunReq {
    #[allow(dead_code)]
    code: String,
}

/// Voer een optionele Rhai event-hook (`on_ingest`, `on_emergency`, `on_tick`) uit vanaf `<data_dir>/scripts/<hook>.rhai`.
#[allow(dead_code)]
pub fn run_hook(data_dir: &std::path::Path, hook: &str, key: &str, val: &str, store: &crate::ingest::IngestStore) {
    let pad = data_dir.join("scripts").join(format!("{hook}.rhai"));
    let Ok(code) = std::fs::read_to_string(pad) else {
        return;
    };
    #[cfg(feature = "rhai")]
    {
        store.zet(format!("_hook_key"), key.to_string());
        store.zet(format!("_hook_val"), val.to_string());
        if let Err(e) = run_sandboxed(&code, store) {
            tracing::warn!("rhai hook '{hook}' fout: {e}");
        }
    }
    #[cfg(not(feature = "rhai"))]
    {
        let _ = (code, key, val, store);
    }
}

#[cfg(feature = "rhai")]
pub fn run_sandboxed(code: &str, store: &crate::ingest::IngestStore) -> Result<String, String> {
    let mut engine = rhai::Engine::new();
    engine.set_max_operations(MAX_OPS);
    let mut out = Vec::<String>::new();
    let out_ref = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));

    // Veilige helpers voor ingest/wallboard-variabelen
    let buf = out_ref.clone();
    engine.register_fn("log", move |msg: &str| {
        buf.lock().unwrap().push(msg.to_string());
    });
    let vars_snap = store.snapshot();
    let staged = std::sync::Arc::new(std::sync::Mutex::new(vars_snap));
    let st_get = staged.clone();
    engine.register_fn("get_var", move |key: &str| -> String {
        st_get.lock().unwrap().get(key).cloned().unwrap_or_default()
    });
    let st_set = staged.clone();
    engine.register_fn("set_var", move |key: &str, val: &str| {
        st_set.lock().unwrap().insert(key.to_string(), val.to_string());
    });

    let res = engine.eval::<rhai::Dynamic>(code).map_err(|e| e.to_string())?;
    for (k, v) in staged.lock().unwrap().iter() {
        store.zet(k.clone(), v.clone());
    }
    out.extend(out_ref.lock().unwrap().drain(..));
    if out.is_empty() {
        Ok(res.to_string())
    } else {
        Ok(out.join("\n"))
    }
}

async fn status(State(app): State<Arc<App>>, Auth(a): Auth) -> Response {
    if !app.db.mag(&a, "flows_scripts") {
        return err(StatusCode::FORBIDDEN, "geen recht voor scripts/flows");
    }
    Json(ScriptStatus {
        enabled: cfg!(feature = "rhai"),
        max_operations: if cfg!(feature = "rhai") { 50_000 } else { 0 },
        hooks: &["on_ingest", "on_emergency", "on_tick"],
    })
    .into_response()
}

async fn run(State(app): State<Arc<App>>, Auth(a): Auth, Json(req): Json<RunReq>) -> Response {
    if !app.db.mag(&a, "flows_scripts") {
        return err(StatusCode::FORBIDDEN, "geen recht voor scripts/flows");
    }
    #[cfg(feature = "rhai")]
    {
        tracing::info!("rhai: {} runs script ({} bytes)", a.username, req.code.len());
        match run_sandboxed(&req.code, &app.ingest) {
            Ok(output) => Json(serde_json::json!({ "ok": true, "output": output })).into_response(),
            Err(e) => bad(e),
        }
    }
    #[cfg(not(feature = "rhai"))]
    {
        let _ = (app, a, req);
        bad("Rhai-scripts staan uit (compileer met --features rhai)")
    }
}

pub fn router() -> Router<Arc<App>> {
    Router::new()
        .route("/api/scripts", get(status))
        .route("/api/scripts/run", post(run))
}

#[cfg(all(test, feature = "rhai"))]
mod tests {
    use super::*;

    #[test]
    fn rhai_sandbox_en_vars() {
        let store = crate::ingest::IngestStore::default();
        let out = run_sandboxed(r#"set_var("vlag_b", "Blauw"); log("ok: " + get_var("vlag_b"));"#, &store).unwrap();
        assert_eq!(out, "ok: Blauw");
        assert_eq!(store.snapshot().get("vlag_b").map(String::as_str), Some("Blauw"));
        // Oneindige loop moet netjes gestopt worden door MAX_OPS
        assert!(run_sandboxed("loop { let x = 1; }", &store).is_err());
    }
}
