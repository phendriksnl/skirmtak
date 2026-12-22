//! In-app update-mechanisme: check GitHub Releases en vervang de statische binary na SHA256-controle.
//!
//! Bewaart altijd `<exe>.vorig` als terugval en herstart zichzelf via `App::restart`.
//! Alleen voor beheerders (`Admin`).

use crate::web::Admin;
use crate::App;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const REPO_API: &str = "https://api.github.com/repos/phendriksnl/skirmtak/releases/latest";

#[derive(Clone, Serialize, Default)]
pub struct UpdateInfo {
    pub current: String,
    pub latest: Option<String>,
    pub available: bool,
    pub url: String,
    pub asset: Option<String>,
    pub error: Option<String>,
}

static CACHE: OnceLock<Mutex<Option<(Instant, UpdateInfo)>>> = OnceLock::new();

fn asset_naam() -> Option<&'static str> {
    match std::env::consts::ARCH {
        "x86_64" => Some("skirmtak-x86_64"),
        "aarch64" => Some("skirmtak-aarch64"),
        _ => None,
    }
}

fn parse_ver(v: &str) -> Option<(u32, u32, u32)> {
    let clean = v.trim().trim_start_matches('v').split('-').next()?;
    let mut parts = clean.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

fn is_newer(current: &str, latest: &str) -> bool {
    matches!((parse_ver(current), parse_ver(latest)), (Some(c), Some(l)) if l > c)
}

fn fetch_latest() -> UpdateInfo {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let asset = asset_naam().map(String::from);
    let resp = ureq::get(REPO_API)
        .set("User-Agent", &format!("SkirmTAK/{current}"))
        .set("Accept", "application/vnd.github+json")
        .timeout(Duration::from_secs(5))
        .call();
    let body = match resp.and_then(|r| Ok(r.into_string()?)) {
        Ok(b) => b,
        Err(e) => {
            return UpdateInfo { current, latest: None, available: false, url: String::new(), asset, error: Some(e.to_string()) };
        }
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) else {
        return UpdateInfo { current, latest: None, available: false, url: String::new(), asset, error: Some("ongeldig antwoord".into()) };
    };
    let tag = json["tag_name"].as_str().unwrap_or_default().to_string();
    let url = json["html_url"].as_str().unwrap_or("https://github.com/phendriksnl/skirmtak/releases").to_string();
    let available = !tag.is_empty() && is_newer(&current, &tag);
    UpdateInfo { current, latest: (!tag.is_empty()).then_some(tag), available, url, asset, error: None }
}

async fn check(_admin: Admin) -> Json<UpdateInfo> {
    let slot = CACHE.get_or_init(|| Mutex::new(None));
    if let Some((at, info)) = slot.lock().unwrap().as_ref() {
        if at.elapsed() < Duration::from_secs(600) {
            return Json(info.clone());
        }
    }
    let info = tokio::task::spawn_blocking(fetch_latest).await.unwrap_or_else(|e| UpdateInfo {
        current: env!("CARGO_PKG_VERSION").into(),
        error: Some(e.to_string()),
        ..Default::default()
    });
    if info.error.is_none() {
        *slot.lock().unwrap() = Some((Instant::now(), info.clone()));
    }
    Json(info)
}

fn download_and_install(tag: &str, asset: &str) -> anyhow::Result<()> {
    let base = format!("https://github.com/phendriksnl/skirmtak/releases/download/{tag}");
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(60))
        .user_agent(&format!("SkirmTAK/{}", env!("CARGO_PKG_VERSION")))
        .build();

    let sums = agent.get(&format!("{base}/SHA256SUMS")).call()?.into_string()?;
    let expected = sums
        .lines()
        .find_map(|l| {
            let mut it = l.split_whitespace();
            let h = it.next()?;
            let n = it.next()?;
            (n == asset).then(|| h.to_lowercase())
        })
        .ok_or_else(|| anyhow::anyhow!("checksum voor {asset} ontbreekt in SHA256SUMS"))?;

    let mut data = Vec::with_capacity(16 << 20);
    agent.get(&format!("{base}/{asset}")).call()?.into_reader().take(128 << 20).read_to_end(&mut data)?;
    let got = hex::encode(Sha256::digest(&data));
    if got != expected {
        anyhow::bail!("SHA256 klopt niet (verwacht {expected}, gekregen {got})");
    }

    let exe = std::env::current_exe()?;
    let nieuw = exe.with_extension("nieuw");
    let vorig = exe.with_extension("vorig");
    std::fs::write(&nieuw, &data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&nieuw, std::fs::Permissions::from_mode(0o755))?;
    }
    if exe.exists() {
        let _ = std::fs::copy(&exe, &vorig);
    }
    std::fs::rename(&nieuw, &exe)?;
    Ok(())
}

async fn install(State(app): State<Arc<App>>, Admin(a): Admin) -> Response {
    let Some(asset) = asset_naam() else {
        return (StatusCode::BAD_REQUEST, "automatisch updaten is alleen voor x86_64 en aarch64").into_response();
    };
    let info = tokio::task::spawn_blocking(fetch_latest).await.unwrap_or_default();
    let Some(tag) = info.latest.filter(|_| info.available) else {
        return (StatusCode::BAD_REQUEST, "geen nieuwere versie beschikbaar").into_response();
    };
    tracing::warn!("update: {} starts update to {tag} ({asset})", a.username);
    let tag2 = tag.clone();
    match tokio::task::spawn_blocking(move || download_and_install(&tag2, asset)).await {
        Ok(Ok(())) => {
            if let Some(slot) = CACHE.get() {
                *slot.lock().unwrap() = None;
            }
            let app2 = app.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(800)).await;
                app2.restart.notify_one();
            });
            Json(serde_json::json!({ "ok": true, "version": tag, "message": format!("Geüpdatet naar {tag}, server herstart…") })).into_response()
        }
        Ok(Err(e)) => (StatusCode::BAD_GATEWAY, format!("update mislukt: {e}")).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

pub fn router() -> Router<Arc<App>> {
    Router::new()
        .route("/api/update", get(check))
        .route("/api/update/install", post(install))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versievergelijking() {
        assert!(is_newer("0.1.5", "v0.1.6"));
        assert!(is_newer("0.1.5", "0.2.0"));
        assert!(!is_newer("0.1.5", "v0.1.5"));
        assert!(!is_newer("0.2.0", "v0.1.9"));
    }
}
