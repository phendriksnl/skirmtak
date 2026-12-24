//! `GET /metrics`: Prometheus-tekstformaat (Grafana, Uptime Kuma, VictoriaMetrics). Vraagt een API-token
//! (`Authorization: Bearer …` of `?token=`), net als de rest van de API.

use crate::web::Admin;
use crate::App;
use axum::extract::State;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::sync::Arc;

/// Berichten die een afnemer van een interne broadcast heeft gemist (`RecvError::Lagged`), per afnemer.
static GEMIST: std::sync::Mutex<BTreeMap<&'static str, u64>> = std::sync::Mutex::new(BTreeMap::new());

/// Een afnemer liep `n` berichten achter op een interne bus. Altijd tellen, zodat stil verlies zichtbaar
/// wordt in `/metrics` (`skirmtak_lagged_total`); de afnemer zelf bepaalt hoe hij herstelt.
pub fn lagged(afnemer: &'static str, n: u64) {
    *GEMIST.lock().unwrap_or_else(|e| e.into_inner()).entry(afnemer).or_default() += n;
    tracing::debug!(afnemer, gemist = n, "internal bus: consumer lagging");
}

pub fn gemist() -> Vec<(&'static str, u64)> {
    GEMIST.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(k, v)| (*k, *v)).collect()
}

pub fn routes() -> Router<Arc<App>> {
    Router::new().route("/metrics", get(metrics))
}

fn lbl(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ")
}

pub fn tekst(app: &App) -> String {
    let mut o = String::new();
    let mut m = |naam: &str, soort: &str, help: &str, rijen: Vec<(String, f64)>| {
        let _ = writeln!(o, "# HELP {naam} {help}\n# TYPE {naam} {soort}");
        for (l, v) in rijen {
            let _ = writeln!(o, "{naam}{l} {v}");
        }
    };
    let clients = app.hub.clients();
    let mut per: BTreeMap<String, usize> = BTreeMap::new();
    for c in &clients {
        *per.entry(c.transport.clone()).or_default() += 1;
    }
    m("skirmtak_clients", "gauge", "Verbonden TAK-clients per transport", per.into_iter().map(|(t, n)| (format!("{{transport=\"{}\"}}", lbl(&t)), n as f64)).collect());
    m("skirmtak_client_messages", "gauge", "Berichten ontvangen van de nu verbonden clients", vec![(String::new(), clients.iter().map(|c| c.messages_in as f64).sum())]);
    let start = chrono::DateTime::parse_from_rfc3339(&app.started).map(|d| d.timestamp()).unwrap_or(0);
    m("skirmtak_start_time_seconds", "gauge", "Starttijd (unix)", vec![(String::new(), start as f64)]);
    m("skirmtak_users", "gauge", "Gebruikers", vec![(String::new(), app.db.users().len() as f64)]);
    let cot: i64 = app.db.met(|c| c.query_row("SELECT count(*) FROM cot", [], |r| r.get(0))).unwrap_or(0);
    m("skirmtak_cot_stored", "gauge", "Opgeslagen CoT-berichten (geschiedenis)", vec![(String::new(), cot as f64)]);
    if let Some(store) = &app.hub.store {
        m("skirmtak_history_queued", "gauge", "CoT-berichten in de wachtrij, exclusief schrijfbatch", vec![(String::new(), store.queued() as f64)]);
        m("skirmtak_history_total", "counter", "CoT-historie per verwerkingsstap",
            store.counters().into_iter().map(|(stage, n)| (format!("{{stage=\"{stage}\"}}"), n as f64)).collect());
    }
    m("skirmtak_blocked_devices", "gauge", "Geblokkeerde telefoons", vec![(String::new(), crate::blok::lijst(app).len() as f64)]);
    let mesh = app.mesh.status();
    let l = |s: &skirmtak_api::MeshStatus| format!("{{gateway=\"{}\"}}", lbl(&s.name));
    m("skirmtak_mesh_connected", "gauge", "Meshtastic-gateway verbonden", mesh.iter().map(|s| (l(s), s.connected as u8 as f64)).collect());
    m("skirmtak_mesh_nodes", "gauge", "Bekende Meshtastic-nodes", mesh.iter().map(|s| (l(s), s.nodes.len() as f64)).collect());
    m("skirmtak_mesh_received_total", "counter", "Ontvangen LoRa-pakketten", mesh.iter().map(|s| (l(s), s.received as f64)).collect());
    m("skirmtak_mesh_sent_total", "counter", "Verzonden LoRa-pakketten", mesh.iter().map(|s| (l(s), s.sent as f64)).collect());
    m("skirmtak_mesh_queued", "gauge", "Wachtrij naar LoRa", mesh.iter().map(|s| (l(s), s.queued as f64)).collect());
    m("skirmtak_mesh_saved_total", "counter", "Niet over LoRa verstuurd omdat het al via 5G ging", mesh.iter().map(|s| (l(s), s.bespaard as f64)).collect());
    if let Some(mu) = &app.mumble {
        let s = mu.status();
        m("skirmtak_mumble_users", "gauge", "Spraakgebruikers per kanaal", s.kanalen.iter().map(|k| (format!("{{kanaal=\"{}\"}}", lbl(&k.naam)), k.gebruikers.len() as f64)).collect());
    }
    m("skirmtak_lagged_total", "counter", "Berichten gemist door een achterlopende interne afnemer",
        gemist().into_iter().map(|(a, n)| (format!("{{afnemer=\"{a}\"}}"), n as f64)).collect());
    m("skirmtak_mqtt_clients", "gauge", "Verbonden MQTT-clients", vec![(String::new(), app.mqtt.aantal() as f64)]);
    o
}

async fn metrics(State(app): State<Arc<App>>, Admin(_): Admin) -> Response {
    let a = app.clone();
    let t = tokio::task::spawn_blocking(move || tekst(&a)).await.unwrap_or_default();
    ([(header::CONTENT_TYPE, "text/plain; version=0.0.4")], t).into_response()
}
