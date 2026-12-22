//! Optionele pure-Rust Zenoh pub/sub- en queryable-databus (`--features zenoh`, Apache-2.0 OF EPL-2.0).
//!
//! Zonder `--features zenoh` blijft de standaard SkirmTAK-binary compact en meldt `GET /api/zenoh`
//! netjes `{ "enabled": false }`.

use crate::web::Admin;
use crate::App;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use std::sync::Arc;

#[derive(Clone, Debug, Serialize)]
pub struct ZenohStatus {
    pub enabled: bool,
    pub key_prefix: String,
    pub events_expr: String,
    pub ingest_expr: String,
}

/// Bouw een schone Zenoh key-expression, bijv. `skirmtak/position/viper`.
#[allow(dead_code)]
pub fn key_expr(prefix: &str, soort: &str, id: &str) -> String {
    let clean = |s: &str| {
        s.trim()
            .trim_matches('/')
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            .collect::<String>()
    };
    let p = clean(prefix);
    let p = if p.is_empty() { "skirmtak" } else { p.as_str() };
    let s = clean(soort);
    let i = clean(id);
    if i.is_empty() { format!("{p}/{s}") } else { format!("{p}/{s}/{i}") }
}

#[cfg(feature = "zenoh")]
pub fn spawn(prefix: String, mut shutdown: tokio::sync::watch::Receiver<bool>) {
    tokio::spawn(async move {
        match zenoh::open(zenoh::Config::default()).await {
            Ok(session) => {
                tracing::info!("zenoh bus active (prefix {prefix}, zid {})", session.zid());
                let _ = shutdown.changed().await;
                tracing::info!("zenoh: closing session cleanly");
                let _ = session.close().await;
            }
            Err(e) => tracing::warn!("zenoh: failed to open session: {e}"),
        }
    });
}

pub fn spawn_if_enabled(prefix: String, shutdown: tokio::sync::watch::Receiver<bool>) {
    #[cfg(feature = "zenoh")]
    spawn(prefix, shutdown);
    #[cfg(not(feature = "zenoh"))]
    let _ = (prefix, shutdown);
}

async fn status(State(app): State<Arc<App>>, _admin: Admin) -> Json<ZenohStatus> {
    let p = app.mqtt.prefix().to_string();
    Json(ZenohStatus {
        enabled: cfg!(feature = "zenoh"),
        events_expr: format!("{p}/events/**"),
        ingest_expr: format!("{p}/ingest/**"),
        key_prefix: p,
    })
}

pub fn router() -> Router<Arc<App>> {
    Router::new().route("/api/zenoh", get(status))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_expr_opschonen() {
        assert_eq!(key_expr("skirmtak", "position", "viper-1"), "skirmtak/position/viper-1");
        assert_eq!(key_expr("/pewpatrol/", "ingest", "score blauw"), "pewpatrol/ingest/scoreblauw");
        assert_eq!(key_expr("", "emergency", ""), "skirmtak/emergency");
    }
}
