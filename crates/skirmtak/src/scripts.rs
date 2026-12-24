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
    loaded: Vec<&'static str>,
}

#[derive(Deserialize)]
struct RunReq {
    #[allow(dead_code)]
    code: String,
}

#[cfg(feature = "rhai")]
pub type Hook = (&'static str, String, String);

#[cfg(feature = "rhai")]
pub fn enqueue(tx: &tokio::sync::mpsc::Sender<Hook>, event: Hook) {
    if let Err(e) = tx.try_send(event) {
        tracing::warn!(hook = e.into_inner().0, "Rhai: gebeurtenis overgeslagen");
    }
}

#[cfg(feature = "rhai")]
pub async fn start(app: Arc<App>) -> anyhow::Result<()> {
    start_with_interval(app, std::time::Duration::from_secs(60)).await
}

#[cfg(feature = "rhai")]
async fn start_with_interval(app: Arc<App>, period: std::time::Duration) -> anyhow::Result<()> {
    use tokio::sync::broadcast::error::RecvError;
    let dir = app.cfg.data_dir.join("scripts");
    let mut scripts = std::collections::BTreeMap::new();
    for name in ["on_ingest", "on_emergency", "on_tick"] {
        match tokio::fs::read_to_string(dir.join(format!("{name}.rhai"))).await {
            Ok(code) if code.len() <= 65536 => { scripts.insert(name, Arc::new(code)); }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            _ => tracing::warn!(hook = name, "Rhai: bestand onleesbaar of groter dan 64 KiB"),
        }
    }
    app.ingest.loaded.set(scripts.keys().copied().collect()).map_err(|_| anyhow::anyhow!("hooks al gestart"))?;
    if scripts.is_empty() { return Ok(()); }
    let (tx, mut rx) = tokio::sync::mpsc::channel::<Hook>(128);
    if scripts.contains_key("on_ingest") {
        app.ingest.hooks.set(tx.clone()).map_err(|_| anyhow::anyhow!("hook al actief"))?;
    }
    let emergency = scripts.contains_key("on_emergency");
    let tick = scripts.contains_key("on_tick");
    let mut notices = app.hub.notices();
    let mut stop = app.shutdown.subscribe();
    tokio::spawn(async move {
        let mut timer = tokio::time::interval(period);
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        timer.tick().await;
        loop {
            tokio::select! {
                _ = stop.changed() => break,
                _ = timer.tick(), if tick => {
                    enqueue(&tx, ("on_tick", "utc".into(), chrono::Utc::now().to_rfc3339()));
                }
                msg = notices.recv(), if emergency => match msg {
                    Ok(n) => if let skirmtak_api::Notice::Cot(c) = &*n {
                        if let Some((kind, cancel)) = &c.emergency {
                            if !c.private {
                                enqueue(&tx, ("on_emergency", kind.clone(), if *cancel { "cancel" } else { "active" }.into()));
                            }
                        }
                    },
                    Err(RecvError::Lagged(n)) => {
                        crate::metrics::lagged("rhai_on_emergency", n);
                        tracing::warn!(n, "Rhai: meldingen gemist");
                    }
                    Err(RecvError::Closed) => break,
                },
            }
        }
    });
    let mut stop = app.shutdown.subscribe();
    tokio::spawn(async move {
        loop {
            let event = tokio::select! {
                _ = stop.changed() => break,
                Some(e) = rx.recv() => e,
            };
            let name = event.0;
            let Some(code) = scripts.get(name).cloned() else { continue };
            let app = app.clone();
            let result = tokio::task::spawn_blocking(move || evaluate(&code, &app.ingest, Some(event))).await;
            if !matches!(result, Ok(Ok(_))) {
                tracing::warn!(hook = name, "Rhai: uitvoering mislukt");
            }
        }
    });
    Ok(())
}

#[cfg(feature = "rhai")]
fn evaluate(code: &str, store: &crate::ingest::IngestStore, event: Option<Hook>) -> Result<String, String> {
    if code.len() > 65536 { return Err("script groter dan 64 KiB".into()); }
    let mut engine = rhai::Engine::new();
    engine.set_max_operations(MAX_OPS);
    engine.set_max_string_size(8192);
    engine.set_max_array_size(1024);
    engine.set_max_map_size(256);
    engine.set_module_resolver(rhai::module_resolvers::DummyModuleResolver::new());
    engine.on_print(|_| {});
    engine.on_debug(|_, _, _| {});
    let mut out = Vec::<String>::new();
    let out_ref = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));

    // Veilige helpers voor ingest/wallboard-variabelen
    let buf = out_ref.clone();
    engine.register_fn("log", move |msg: &str| {
        let mut lines = buf.lock().unwrap();
        if lines.len() < 32 { lines.push(msg.to_string()); }
    });
    let vars_snap = store.snapshot();
    let staged = std::sync::Arc::new(std::sync::Mutex::new(vars_snap.clone()));
    let st_get = staged.clone();
    engine.register_fn("get_var", move |key: &str| -> String {
        st_get.lock().unwrap().get(key).cloned().unwrap_or_default()
    });
    let st_set = staged.clone();
    engine.register_fn("set_var", move |key: &str, val: &str| {
        let mut map = st_set.lock().unwrap();
        if map.len() <= 256 || map.contains_key(key) {
            map.insert(key.to_string(), val.to_string());
        }
    });

    let mut scope = rhai::Scope::new();
    if let Some((name, key, value)) = event {
        scope.push_constant("hook", name.to_string());
        scope.push_constant("key", key);
        scope.push_constant("value", value);
    }
    let res = engine.eval_with_scope::<rhai::Dynamic>(&mut scope, code).map_err(|e| e.to_string())?;
    let changes = std::mem::take(&mut *staged.lock().unwrap());
    if changes != vars_snap {
        store.commit_script(&vars_snap, changes)?;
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
        hooks: if cfg!(feature = "rhai") { &["on_ingest", "on_emergency", "on_tick"] } else { &[] },
        #[cfg(feature = "rhai")]
        loaded: app.ingest.loaded.get().cloned().unwrap_or_default(),
        #[cfg(not(feature = "rhai"))]
        loaded: vec![],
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
        let result = tokio::task::spawn_blocking(move || evaluate(&req.code, &app.ingest, None)).await;
        match result.unwrap_or_else(|_| Err("scriptuitvoering onderbroken".into())) {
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

    #[tokio::test]
    async fn drie_hooks_op_echte_bus() {
        let dir = tempfile::tempdir().unwrap();
        let mut cfg = skirmtak_api::Config::default();
        cfg.data_dir = dir.path().to_owned();
        cfg.mumble.enabled = false;
        let app = crate::make_app(cfg, dir.path().join("test.toml"), crate::db::Db::memory(), false).unwrap();
        let scripts = dir.path().join("scripts");
        std::fs::create_dir_all(&scripts).unwrap();
        for name in ["on_ingest", "on_emergency", "on_tick"] {
            std::fs::write(scripts.join(format!("{name}.rhai")), r#"set_var(hook, key + ":" + value);"#).unwrap();
        }
        start_with_interval(app.clone(), std::time::Duration::from_millis(50)).await.unwrap();
        app.ingest.zet("vlag".into(), "blauw".into());
        let xml = crate::cot::emergency("test", "oefening", "911", 52.0, 5.0, "", false);
        app.hub.publish(crate::hub::Envelope {
            from: None, sender: None, groups: vec![crate::hub::ALL.into()],
            event: crate::cot::Event::parse(&xml).unwrap(), xml: xml.into(),
        });
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let vars = app.ingest.snapshot();
                if vars.contains_key("on_tick") && vars.contains_key("on_emergency") && vars.contains_key("on_ingest") {
                    assert_eq!(vars["on_ingest"], "vlag:blauw");
                    assert_eq!(vars["on_emergency"], "911:active");
                    assert!(vars["on_tick"].starts_with("utc:"));
                    assert_eq!(vars.len(), 4);
                    break;
                }
                tokio::task::yield_now().await;
            }
        }).await.unwrap();
        app.shutdown.send(true).unwrap();
    }

    #[test]
    fn rhai_sandbox_en_vars() {
        let store = crate::ingest::IngestStore::default();
        let out = evaluate(r#"set_var("vlag_b", "Blauw"); log("ok: " + get_var("vlag_b"));"#, &store, None).unwrap();
        assert_eq!(out, "ok: Blauw");
        assert_eq!(store.snapshot().get("vlag_b").map(String::as_str), Some("Blauw"));
        // Oneindige loop moet netjes gestopt worden door MAX_OPS
        assert!(evaluate("loop { let x = 1; }", &store, None).is_err());
    }

    #[test]
    fn lokale_hook_en_rollback() {
        let store = crate::ingest::IngestStore::default();
        let event = Some(("on_ingest", "vlag".into(), "blauw".into()));
        evaluate("set_var(key, value);", &store, event).unwrap();
        assert_eq!(store.snapshot().len(), 1);
        let old = store.snapshot();
        assert!(evaluate(r#"set_var("vlag","rood"); throw "stop";"#, &store, None).is_err());
        assert_eq!(store.snapshot(), old);
        store.zet("ander".into(), "1".into());
        assert!(store.commit_script(&old, Default::default()).is_err());
        assert_eq!(store.snapshot()["vlag"], "blauw");
    }
}
