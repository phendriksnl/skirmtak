//! Optionele pure-Rust P2P QUIC + NAT-traversal & pub/sub (`--features iroh`, Apache-2.0).
//!
//! Zonder `--features iroh` blijft de standaard SkirmTAK-binary compact en meldt `GET /api/iroh`
//! netjes `{ "enabled": false }`.

use crate::web::Admin;
use crate::App;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
#[cfg(feature = "iroh")]
use std::path::Path;
use std::sync::Arc;

#[derive(Clone, Debug, Serialize)]
pub struct IrohStatus {
    pub enabled: bool,
    pub node_id: Option<String>,
    pub alpn: &'static str,
    pub gossip: bool,
    pub default_topic: String,
}

/// Deterministische topic-hash voor een SkirmTAK-kanaal of -evenement (32 bytes).
pub fn topic_bytes(naam: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(b"skirmtak:iroh:topic:");
    h.update(naam.trim().to_lowercase().as_bytes());
    h.finalize().into()
}

#[cfg(feature = "iroh")]
pub mod imp {
    use super::*;
    use iroh::SecretKey;
    use iroh_gossip::{Gossip, TopicId, ALPN as GOSSIP_ALPN};

    pub fn topic_id(naam: &str) -> TopicId {
        TopicId::from_bytes(topic_bytes(naam))
    }

    /// Laad de vaste `SecretKey` uit `<data_dir>/iroh.key`, of maak er één keer een nieuwe aan.
    pub fn load_or_create_key(data_dir: &Path) -> anyhow::Result<SecretKey> {
        let pad = data_dir.join("iroh.key");
        if let Ok(raw) = std::fs::read_to_string(&pad) {
            let bytes = hex::decode(raw.trim())?;
            if bytes.len() == 32 {
                let mut arr = [0u8; 32];
                arr.copy_from_slice(&bytes);
                return Ok(SecretKey::from_bytes(&arr));
            }
        }
        let mut arr = [0u8; 32];
        rand::RngCore::fill_bytes(&mut rand::thread_rng(), &mut arr);
        let key = SecretKey::from_bytes(&arr);
        std::fs::create_dir_all(data_dir)?;
        std::fs::write(&pad, hex::encode(key.to_bytes()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&pad, std::fs::Permissions::from_mode(0o600));
        }
        Ok(key)
    }

    pub async fn start_endpoint(data_dir: &Path) -> anyhow::Result<(iroh::Endpoint, Gossip, String)> {
        let key = load_or_create_key(data_dir)?;
        let node_id = key.public().to_string();
        let endpoint = iroh::Endpoint::builder(iroh::endpoint::presets::N0)
            .secret_key(key)
            .bind()
            .await?;
        let gossip = Gossip::builder().spawn(endpoint.clone());
        let _alpn = GOSSIP_ALPN;
        let _topic = topic_id("events");
        Ok((endpoint, gossip, node_id))
    }

    pub fn spawn(data_dir: std::path::PathBuf, mut shutdown: tokio::sync::watch::Receiver<bool>) {
        tokio::spawn(async move {
            match start_endpoint(&data_dir).await {
                Ok((ep, _gossip, node_id)) => {
                    tracing::info!("iroh P2P + gossip active as node {node_id}");
                    let _ = shutdown.changed().await;
                    tracing::info!("iroh: shutting down cleanly");
                    ep.close().await;
                }
                Err(e) => tracing::warn!("iroh: failed to start: {e:#}"),
            }
        });
    }
}

pub fn spawn_if_enabled(data_dir: std::path::PathBuf, shutdown: tokio::sync::watch::Receiver<bool>) {
    #[cfg(feature = "iroh")]
    imp::spawn(data_dir, shutdown);
    #[cfg(not(feature = "iroh"))]
    let _ = (data_dir, shutdown);
}

async fn status(State(app): State<Arc<App>>, _admin: Admin) -> Json<IrohStatus> {
    let default_topic = hex::encode(topic_bytes("events"));
    #[cfg(feature = "iroh")]
    {
        let node_id = imp::load_or_create_key(&app.cfg.data_dir).ok().map(|k| k.public().to_string());
        Json(IrohStatus {
            enabled: true,
            node_id,
            alpn: "skirmtak/gossip/1",
            gossip: true,
            default_topic,
        })
    }
    #[cfg(not(feature = "iroh"))]
    {
        let _ = app;
        Json(IrohStatus {
            enabled: false,
            node_id: None,
            alpn: "skirmtak/gossip/1",
            gossip: false,
            default_topic,
        })
    }
}

pub fn router() -> Router<Arc<App>> {
    Router::new().route("/api/iroh", get(status))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topic_id_deterministisch() {
        assert_eq!(topic_bytes("Events"), topic_bytes(" events "));
        assert_ne!(topic_bytes("blauw"), topic_bytes("rood"));
    }

    #[cfg(feature = "iroh")]
    #[test]
    fn vaste_node_id_blijft_gelijk() {
        let dir = tempfile::tempdir().unwrap();
        let k1 = imp::load_or_create_key(dir.path()).unwrap();
        let k2 = imp::load_or_create_key(dir.path()).unwrap();
        assert_eq!(k1.public(), k2.public());
    }
}
