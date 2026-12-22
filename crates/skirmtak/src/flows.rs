//! Flows: EdgeLink (Node-RED reimplemented in Rust, Apache-2.0) inside the server.
//!
//! - The engine runs the flows from `<data_dir>/flows/flows.json` (or `[flows] file`).
//! - The Node-RED editor is embedded in the binary (zstd-compressed tar, see `scripts/flows-ui.sh`), unpacked once
//!   to `<data_dir>/flows/ui-<hash>/`, and served at `/flows/`, only for admins (the editor has no login of its own).
//! - Flows talk to SkirmTAK through the built-in MQTT broker (`skirmtak/#`, commands on `skirmtak/cmd/…`) or HTTP.

use crate::App;
use axum::extract::{Request, State};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use axum::Router;
use edgelink_core::runtime::engine::Engine;
use edgelink_core::runtime::registry::{RegistryBuilder, RegistryHandle};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;

/// Editor assets (Node-RED editor-client + node definitions), made by `scripts/flows-ui.sh`.
static UI: &[u8] = include_bytes!("../flows-ui/ui_static.tar.zst");

/// EdgeLink settings: the defaults from edgelinkd plus where the editor lives.
const EL_CONFIG: &str = r#"
[runtime]
[runtime.engine]
[runtime.context]
default = "memory"
[runtime.context.stores]
memory = { provider = "memory" }
[runtime.flow]
node_msg_queue_capacity = 16
node_message_buffer_max_length = 0
tcp_msg_queue_size = 1000
[web]
httpAdminRoot = "/flows/"
# don't ask about (and don't do) update checks against nodered.org
telemetryEnabled = false
[web.editorTheme]
tours = false
[web.editorTheme.page]
title = "SkirmTAK Flows"
[web.editorTheme.header]
title = "SkirmTAK Flows"
"#;

/// An empty tab with a comment that explains how to reach SkirmTAK.
fn first_flows(prefix: &str) -> serde_json::Value {
    serde_json::json!([
        { "id": "5a1e000000000001", "type": "tab", "label": "SkirmTAK", "info": "" },
        { "id": "5a1e000000000002", "type": "comment", "z": "5a1e000000000001",
          "name": "SkirmTAK: MQTT broker on this server",
          "info": format!("Events: {prefix}/position/#, {prefix}/chat, {prefix}/emergency, {prefix}/pmr …\nCommands: {prefix}/cmd/chat, {prefix}/cmd/marker, {prefix}/cmd/emergency (answer on {prefix}/cmd/result).\nLog in with an admin account or an API token as password. See docs/API.md."),
          "x": 240, "y": 80, "wires": [] }
    ])
}

pub struct Flows {
    pub router: Router,
}

fn flows_file(app: &App) -> PathBuf {
    let f = &app.cfg.flows.file;
    if f.is_empty() {
        app.cfg.data_dir.join("flows").join("flows.json")
    } else {
        PathBuf::from(f)
    }
}

/// Unpack the embedded editor (once per version).
fn unpack_ui(base: &Path) -> anyhow::Result<PathBuf> {
    use sha2::Digest;
    let hash = hex::encode(&sha2::Sha256::digest(UI)[..6]);
    let dir = base.join(format!("ui-{hash}"));
    if dir.join("index.html").exists() {
        return Ok(dir);
    }
    let tmp = base.join(format!("ui-{hash}.tmp"));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp)?;
    let zst = ruzstd::decoding::StreamingDecoder::new(UI).map_err(|e| anyhow::anyhow!("flows editor: {e}"))?;
    tar::Archive::new(zst).unpack(&tmp)?;
    // the archive contains ui_static/…
    let inner = tmp.join("ui_static");
    let src = if inner.is_dir() { inner } else { tmp.clone() };
    std::fs::rename(&src, &dir)?;
    let _ = std::fs::remove_dir_all(&tmp);
    // clean up older versions
    if let Ok(rd) = std::fs::read_dir(base) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("ui-") && e.path() != dir {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    Ok(dir)
}

/// Start the engine and build the `/flows` router. `None` when switched off.
pub async fn start(app: Arc<App>, cancel: CancellationToken) -> anyhow::Result<Option<Flows>> {
    if !app.cfg.flows.enabled {
        return Ok(None);
    }
    let base = app.cfg.data_dir.join("flows");
    std::fs::create_dir_all(&base)?;
    let ui = tokio::task::spawn_blocking({
        let base = base.clone();
        move || unpack_ui(&base)
    })
    .await??;
    edgelink_core::runtime::paths::set_ui_static_dir(&ui);

    let file = flows_file(&app);
    if !file.exists() {
        if let Some(p) = file.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(&file, serde_json::to_string_pretty(&first_flows(&app.cfg.mqtt.prefix))?)?;
    }

    let cfg = config::Config::builder()
        .add_source(config::File::from_str(EL_CONFIG, config::FileFormat::Toml))
        .build()?;
    let reg: RegistryHandle = RegistryBuilder::default().build().map_err(|e| anyhow::anyhow!("flows: {e}"))?;
    let path = file.to_string_lossy().to_string();
    let engine = match Engine::with_flows_file(&reg, &path, Some(cfg.clone())).await {
        Ok(e) => e,
        Err(e) => {
            // a broken flows file must not stop the TAK server: keep it aside and start empty
            let kapot = file.with_extension(format!("json.broken-{}", chrono::Utc::now().format("%Y%m%d%H%M%S")));
            tracing::error!("flows: {path} could not be loaded ({e}); moved to {}", kapot.display());
            std::fs::rename(&file, &kapot)?;
            std::fs::write(&file, serde_json::to_string_pretty(&first_flows(&app.cfg.mqtt.prefix))?)?;
            Engine::with_flows_file(&reg, &path, Some(cfg.clone())).await.map_err(|e| anyhow::anyhow!("flows: {e}"))?
        }
    };
    engine.start().await.map_err(|e| anyhow::anyhow!("flows: {e}"))?;
    let engine = Arc::new(RwLock::new(engine));

    // stop the engine together with the server
    tokio::spawn({
        let engine = engine.clone();
        let cancel = cancel.clone();
        async move {
            cancel.cancelled().await;
            let _ = engine.read().await.stop().await;
        }
    });

    let restart = {
        let engine = engine.clone();
        let reg = reg.clone();
        let cfg = cfg.clone();
        let path = path.clone();
        Arc::new(move |_p: PathBuf| {
            let (engine, reg, cfg, path) = (engine.clone(), reg.clone(), cfg.clone(), path.clone());
            tokio::spawn(async move {
                // Houd de write-lock vast over stop -> reload -> start zodat snelle dubbele Deploys niet racen.
                let mut guard = engine.write().await;
                let _ = guard.stop().await;
                match Engine::with_flows_file(&reg, &path, Some(cfg)).await {
                    Ok(e) => {
                        if let Err(err) = e.start().await {
                            tracing::error!("flows: restart failed: {err}");
                        }
                        *guard = e;
                    }
                    Err(err) => tracing::error!("flows: restart failed: {err}"),
                }
            })
        })
    };

    let web = edgelink_web::WebServer::new(&ui, cancel.clone(), &cfg)
        .with_registry(reg)
        .await
        .with_flows_file_path(file.clone())
        .await
        .with_restart_callback(restart)
        .await
        .with_engine(engine, cancel)
        .await;
    let inner = web.router();
    let router = Router::new()
        .nest_service("/flows", inner)
        .layer(axum::middleware::from_fn_with_state(app.clone(), alleen_beheerders));
    tracing::info!("flows: editor at /flows/, flows in {}", file.display());
    Ok(Some(Flows { router }))
}

/// Only real admins (not viewers: flows can contain passwords).
/// The web app keeps its session token in the browser, and an iframe can't send it as a header. So the Flows tab opens
/// `/flows/?token=…` once: if that token belongs to an admin we set it as a cookie (only for `/flows`) and redirect to
/// the clean URL. Without a login: a short page in an iframe, the login page otherwise.
async fn alleen_beheerders(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let query = req.uri().query().map(str::to_string);
    let user = crate::web::user_for(&app, req.headers(), query.as_deref());
    if let (Some(u), Some(t)) = (&user, query.as_deref().and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("token=")))) {
        if u.is_admin() && app.db.session_user(t).is_some() {
            let c = format!("{}={t}; Path=/flows; HttpOnly; SameSite=Strict; Max-Age={}", crate::web::COOKIE, 7 * 86400);
            return ([(axum::http::header::SET_COOKIE, c)], Redirect::to("/flows/")).into_response();
        }
    }
    // the editor uses relative paths, so it needs the trailing slash
    if path == "/flows" {
        return Redirect::permanent("/flows/").into_response();
    }
    let in_iframe = req.headers().get("sec-fetch-dest").is_some_and(|v| v == "iframe");
    match user {
        Some(u) if u.is_admin() => next.run(req).await,
        Some(_) => (axum::http::StatusCode::FORBIDDEN, "flows: admins only").into_response(),
        None if in_iframe => (
            axum::http::StatusCode::UNAUTHORIZED,
            axum::response::Html("<body style=\"font:16px system-ui;background:#12161a;color:#e3e7ea;padding:24px\">Not logged in. <a style=\"color:#f2a541\" href=\"/\" target=\"_top\">Log in to SkirmTAK</a></body>"),
        )
            .into_response(),
        None => Redirect::to("/?next=/flows/").into_response(),
    }
}
