//! Aparte UDP/TCP/HTTP ingest-module met interne routering naar Wallboard, MQTT, Chat of CoT.
//!
//! Voorbeeld: een ESP32-capture-point, chronograaf of extern scorebord stuurt JSON (`{"key":"score","value":"12"}`)
//! of `key=value` over UDP/TCP naar een ingest-listener, waarna SkirmTAK het veilig intern routeert.

use crate::web::{err, Admin, Auth};
use crate::App;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

const MAX_BYTES: usize = 8192;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct IngestRegel {
    pub naam: String,
    /// `udp://127.0.0.1:9100` of `tcp://127.0.0.1:9101`.
    pub bron: String,
    /// `wallboard`, `mqtt`, `chat` of `cot`.
    pub doel: String,
    /// Optioneel gedeeld token (leeg = geen tokenvereiste, bind dan alleen op localhost/VPN).
    pub token: String,
}

impl Default for IngestRegel {
    fn default() -> Self {
        Self { naam: "default".into(), bron: String::new(), doel: "wallboard".into(), token: String::new() }
    }
}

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

/// Parset een binnengekomen payload (JSON of `key=value` of platte tekst) en checkt optioneel het token.
pub fn parse_payload(raw: &str, default_key: &str, vereist_token: &str) -> Option<(String, String)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_BYTES {
        return None;
    }
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
        if !vereist_token.is_empty() && v["token"].as_str() != Some(vereist_token) {
            return None;
        }
        let key = v["key"].as_str().unwrap_or(default_key).trim().to_string();
        let val = match &v["value"] {
            serde_json::Value::String(s) => s.clone(),
            serde_json::Value::Null => v["text"].as_str().unwrap_or_default().to_string(),
            other => other.to_string(),
        };
        if key.is_empty() {
            return None;
        }
        return Some((key, val));
    }
    if !vereist_token.is_empty() {
        return None;
    }
    if let Some((k, v)) = trimmed.split_once('=') {
        let (k, v) = (k.trim(), v.trim());
        if !k.is_empty() {
            return Some((k.to_string(), v.to_string()));
        }
    }
    Some((default_key.to_string(), trimmed.to_string()))
}

pub fn route(app: &App, regel: &IngestRegel, raw: &str) {
    match regel.doel.as_str() {
        "cot" => {
            if let Some(ev) = crate::cot::Event::parse(raw) {
                app.hub.publish(crate::hub::Envelope {
                    from: None,
                    sender: Some(format!("ingest:{}", regel.naam)),
                    groups: vec![crate::hub::ALL.to_string()],
                    event: ev,
                    xml: raw.into(),
                });
            }
        }
        "chat" => {
            if let Some((_, val)) = parse_payload(raw, &regel.naam, &regel.token) {
                let req = skirmtak_api::ChatRequest {
                    target: skirmtak_api::Target::All,
                    text: val,
                    sender: Some(regel.naam.clone()),
                };
                crate::web::do_chat(app, &req, &format!("ingest:{}", regel.naam));
            }
        }
        "mqtt" => {
            if let Some((k, v)) = parse_payload(raw, &regel.naam, &regel.token) {
                let topic = format!("{}/ingest/{}/{}", app.mqtt.prefix(), regel.naam, k);
                app.mqtt.route(
                    &topic,
                    bytes::Bytes::from(v),
                    crate::mqtt::Vis::Ev { groups: vec![crate::hub::ALL.into()], private: false, public: false },
                    false,
                );
            }
        }
        _ => {
            // Standaard: opslaan als live Wallboard-variabele.
            if let Some((k, v)) = parse_payload(raw, &regel.naam, &regel.token) {
                app.ingest.zet(k, v);
            }
        }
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

/// Start één UDP- of TCP-ingest-listener (`udp://127.0.0.1:9100` of `tcp://127.0.0.1:9101`).
#[allow(dead_code)]
pub fn spawn_listener(app: Arc<App>, regel: IngestRegel) {
    let mut shutdown = app.shutdown.subscribe();
    if let Some(addr) = regel.bron.strip_prefix("udp://").map(str::to_string) {
        tokio::spawn(async move {
            match tokio::net::UdpSocket::bind(&addr).await {
                Ok(sock) => {
                    tracing::info!("ingest UDP {} on {addr} -> {}", regel.naam, regel.doel);
                    let mut buf = vec![0u8; MAX_BYTES];
                    loop {
                        tokio::select! {
                            _ = shutdown.changed() => break,
                            res = sock.recv_from(&mut buf) => {
                                let Ok((n, _)) = res else { break };
                                if let Ok(raw) = std::str::from_utf8(&buf[..n]) {
                                    route(&app, &regel, raw);
                                }
                            }
                        }
                    }
                }
                Err(e) => tracing::warn!("ingest UDP {}: {e}", regel.naam),
            }
        });
    } else if let Some(addr) = regel.bron.strip_prefix("tcp://").map(str::to_string) {
        tokio::spawn(async move {
            match tokio::net::TcpListener::bind(&addr).await {
                Ok(listener) => {
                    tracing::info!("ingest TCP {} on {addr} -> {}", regel.naam, regel.doel);
                    loop {
                        tokio::select! {
                            _ = shutdown.changed() => break,
                            res = listener.accept() => {
                                let Ok((stream, _)) = res else { break };
                                let (a, r) = (app.clone(), regel.clone());
                                tokio::spawn(async move {
                                    use tokio::io::{AsyncBufReadExt, BufReader};
                                    let mut lines = BufReader::new(stream).lines();
                                    while let Ok(Some(line)) = lines.next_line().await {
                                        route(&a, &r, &line);
                                    }
                                });
                            }
                        }
                    }
                }
                Err(e) => tracing::warn!("ingest TCP {}: {e}", regel.naam),
            }
        });
    }
}

pub fn router() -> Router<Arc<App>> {
    Router::new()
        .route("/api/ingest/vars", get(lees_vars))
        .route("/api/ingest/{key}", post(zet_var))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_json_en_kv() {
        assert_eq!(
            parse_payload(r#"{"key":"score_blauw","value":12}"#, "def", ""),
            Some(("score_blauw".into(), "12".into()))
        );
        assert_eq!(parse_payload("chrono=1.18J", "def", ""), Some(("chrono".into(), "1.18J".into())));
        assert_eq!(parse_payload("Hallo", "bord", ""), Some(("bord".into(), "Hallo".into())));
        assert!(parse_payload("   ", "bord", "").is_none());
    }

    #[test]
    fn token_beveiliging() {
        assert!(parse_payload(r#"{"key":"x","value":"1"}"#, "def", "geheim").is_none());
        assert!(parse_payload("x=1", "def", "geheim").is_none());
        assert_eq!(
            parse_payload(r#"{"key":"x","value":"1","token":"geheim"}"#, "def", "geheim"),
            Some(("x".into(), "1".into()))
        );
    }
}
