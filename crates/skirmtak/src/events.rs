//! Events voor koppelingen (Node-RED, Home Assistant, scripts, bots): één stroom met JSON-events, afgeleid
//! van wat er over de bus gaat, met drie uitgangen:
//! - SSE: `GET /api/events` (Server-Sent Events, met `Last-Event-ID` om na een onderbreking bij te lezen);
//! - pollen: `GET /api/events/recent?since=<id>`;
//! - webhooks (`[[webhooks]]`, HMAC-SHA256-handtekening) en de ingebouwde MQTT-broker (`mqtt.rs`).
//!
//! Elk event: `{"id", "type", "ts", …velden}`. Zie docs/API.md voor de velden per type.

use crate::hub::{shares, ALL};
use crate::web::{bad, err, Admin, Auth};
use crate::App;
use axum::extract::{Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use skirmtak_api::{Notice, Webhook};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

/// Zoveel events blijven bewaard om na een onderbreking bij te lezen.
const BUFFER: usize = 2000;

/// Eén event.
#[derive(Debug, Clone)]
pub struct Ev {
    pub id: u64,
    pub kind: &'static str,
    /// uid van waar het over gaat (positie, marker …), voor MQTT-topics en het afknijpen van posities.
    pub uid: Option<String>,
    pub groups: Vec<String>,
    /// Gericht bericht: alleen voor wie alles ziet (`*`).
    pub private: bool,
    /// Mag ook zonder inloggen gezien worden (zelfde regels als het openbare meekijken).
    pub public: bool,
    /// uid's die door dit event verdwijnen (verwijderen).
    pub removes: Vec<String>,
    pub json: Arc<str>,
}

impl Ev {
    /// Mag iemand met deze groepen dit zien?
    pub fn visible(&self, groups: &[String]) -> bool {
        shares(&self.groups, groups) && (!self.private || groups.iter().any(|g| g == ALL))
    }
}

/// Typefilter: `chat,emergency`, `client*`; leeg = alles.
pub fn type_matches(filter: &[String], kind: &str) -> bool {
    filter.is_empty()
        || filter.iter().map(|f| f.trim()).filter(|f| !f.is_empty()).any(|f| match f.strip_suffix('*') {
            Some(p) => kind.starts_with(p),
            None => f == kind,
        })
}

#[derive(Default, Clone, serde::Serialize)]
pub struct WebhookStatus {
    pub name: String,
    pub url: String,
    pub sent: u64,
    pub failed: u64,
    pub dropped: u64,
    pub queued: usize,
    pub last_error: Option<String>,
    pub last_ok: Option<String>,
}

pub struct Events {
    next: AtomicU64,
    tx: broadcast::Sender<Arc<Ev>>,
    buffer: Mutex<VecDeque<Arc<Ev>>>,
    hostname: String,
    webhooks: Mutex<Vec<WebhookStatus>>,
    // Two listening tabs may finish the same transmission at once.
    transcribed: Mutex<VecDeque<u64>>,
}

impl Events {
    pub fn new(hostname: &str) -> Arc<Events> {
        Self::met_capaciteit(hostname, 4096)
    }

    fn met_capaciteit(hostname: &str, capaciteit: usize) -> Arc<Events> {
        // id's beginnen bij de starttijd in ms, zodat ze na een herstart blijven oplopen
        let start = chrono::Utc::now().timestamp_millis().max(1) as u64;
        Arc::new(Events {
            next: AtomicU64::new(start),
            tx: broadcast::channel(capaciteit).0,
            buffer: Mutex::new(VecDeque::with_capacity(BUFFER)),
            hostname: hostname.to_string(),
            webhooks: Mutex::default(),
            transcribed: Mutex::default(),
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<Ev>> {
        self.tx.subscribe()
    }

    /// Volger voor een afnemer die niets mag missen (SSE, webhooks, MQTT): leest bij `Lagged` bij uit de
    /// ringbuffer in plaats van events over te slaan. Begint na `since` (of bij nu).
    pub fn volg(self: &Arc<Self>, afnemer: &'static str, since: Option<u64>) -> Volger {
        // zonder `since`: vanaf nu (niet de hele ringbuffer opnieuw bij de eerste achterstand)
        let nu = self.next.load(Ordering::SeqCst).saturating_sub(1);
        let rx = self.tx.subscribe();
        let eerst = since.map(|s| self.since(s)).unwrap_or_default().into();
        Volger { events: self.clone(), afnemer, rx, eerst, hoogste: since.unwrap_or(nu) }
    }

    /// Event uitsturen. `velden` moet een JSON-object zijn.
    pub fn emit(&self, kind: &'static str, uid: Option<String>, groups: Vec<String>, private: bool, public: bool, removes: Vec<String>, velden: Value) -> Arc<Ev> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let mut v = json!({ "id": id, "type": kind, "ts": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "server": self.hostname });
        if let (Some(o), Value::Object(extra)) = (v.as_object_mut(), velden) {
            for (k, x) in extra {
                o.entry(k).or_insert(x);
            }
        }
        let ev = Arc::new(Ev { id, kind, uid, groups, private, public, removes, json: v.to_string().into() });
        {
            let mut b = self.buffer.lock().unwrap();
            if b.len() >= BUFFER {
                b.pop_front();
            }
            b.push_back(ev.clone());
        }
        let _ = self.tx.send(ev.clone());
        ev
    }

    /// Events na `since` (voor bijlezen).
    pub fn since(&self, since: u64) -> Vec<Arc<Ev>> {
        self.buffer.lock().unwrap().iter().filter(|e| e.id > since).cloned().collect()
    }

    pub fn pmr_transcript(&self, source: u64, text: &str, user: &str) -> bool {
        let text = text.trim();
        if text.is_empty() || text.len() > 8192 {
            return false;
        }
        let mut seen = self.transcribed.lock().unwrap();
        if seen.contains(&source) {
            return true;
        }
        let original = self.buffer.lock().unwrap().iter().find(|e| e.id == source && e.kind == "pmr").cloned();
        let Some(event) = original else { return false };
        let Ok(p) = serde_json::from_str::<skirmtak_api::PmrActivity>(&event.json) else { return false };
        if p.active || p.recording.is_none() {
            return false;
        }
        self.emit("pmr_transcript", None, vec![ALL.into()], true, false, vec![], json!({
            "source_id": source, "channel": p.channel, "time": p.time, "recording": p.recording,
            "duration_s": p.duration_s, "text": text, "language": "nl", "submitted_by": user
        }));
        seen.push_back(source);
        if seen.len() > BUFFER {
            seen.pop_front();
        }
        true
    }

    /// Bus-melding → event (of niets: pings, leesbevestigingen).
    pub fn from_notice(&self, n: &Notice) -> Option<Arc<Ev>> {
        match n {
            Notice::Cot(c) => {
                let t = c.cot_type.as_str();
                if t.starts_with("t-x-c-t") {
                    return None; // ping
                }
                let kind = if c.emergency.is_some() {
                    "emergency"
                } else if c.chat.is_some() {
                    "chat"
                } else if t.starts_with("b-t-f") {
                    return None; // afgeleverd/gelezen
                } else if t == "t-x-d-d" {
                    "delete"
                } else if t.starts_with("u-d-") || t.starts_with("u-r-") || t.starts_with("b-m-r") {
                    "drawing"
                } else if t.starts_with("a-") && c.team.is_some() {
                    "position"
                } else if t.starts_with("a-") || t.starts_with("b-m-p") || t.starts_with("b-r-") || t.starts_with("b-i-") {
                    "marker"
                } else {
                    "cot"
                };
                let public = !c.private && matches!(kind, "position" | "marker" | "drawing" | "delete");
                let mut v = serde_json::to_value(c).ok()?;
                if let Some(o) = v.as_object_mut() {
                    if let Some((soort, cancel)) = &c.emergency {
                        o.insert("emergency".into(), json!({ "kind": soort, "cancel": cancel }));
                    }
                    if kind == "chat" {
                        o.insert("text".into(), json!(c.remarks));
                    }
                }
                let removes = if kind == "delete" { c.links.clone() } else { vec![] };
                Some(self.emit(kind, Some(c.uid.clone()), c.groups.clone(), c.private, public, removes, v))
            }
            Notice::Connected { client } => {
                let v = serde_json::to_value(client).ok()?;
                Some(self.emit("connected", client.uid.clone(), client.groups.clone(), false, false, vec![], v))
            }
            Notice::Disconnected { id, uid, callsign } => {
                Some(self.emit("disconnected", uid.clone(), vec![ALL.into()], false, false, vec![], json!({ "client_id": id, "uid": uid, "callsign": callsign })))
            }
            Notice::Pmr(p) => {
                let v = serde_json::to_value(p).ok()?;
                Some(self.emit("pmr", None, vec![ALL.into()], false, false, vec![], v))
            }
        }
    }
}

/// Zie `Events::volg`. Levert elk event hooguit één keer en op volgorde van id.
pub struct Volger {
    events: Arc<Events>,
    afnemer: &'static str,
    rx: broadcast::Receiver<Arc<Ev>>,
    eerst: VecDeque<Arc<Ev>>,
    hoogste: u64,
}

impl Volger {
    pub async fn volgende(&mut self) -> Option<Arc<Ev>> {
        loop {
            let ev = match self.eerst.pop_front() {
                Some(e) => e,
                None => match self.rx.recv().await {
                    Ok(e) => e,
                    Err(broadcast::error::RecvError::Lagged(k)) => {
                        crate::metrics::lagged(self.afnemer, k);
                        // bijlezen; wat ook uit de ringbuffer is gevallen, is echt weg
                        let bij = self.events.since(self.hoogste);
                        let eerste = bij.first().map(|e| e.id).unwrap_or(u64::MAX);
                        if eerste != u64::MAX && eerste > self.hoogste + 1 {
                            crate::metrics::lagged(match self.afnemer {
                                "sse" => "sse_lost",
                                "mqtt" => "mqtt_lost",
                                _ => "webhook_lost",
                            }, eerste.saturating_sub(self.hoogste + 1).min(k));
                        }
                        self.eerst = bij.into();
                        continue;
                    }
                    Err(_) => return None,
                },
            };
            if ev.id <= self.hoogste {
                continue;
            }
            self.hoogste = ev.id;
            return Some(ev);
        }
    }
}

/// Bus volgen en webhooks starten.
pub fn spawn(app: Arc<App>) {
    let mut rx = app.hub.notices();
    let ev = app.events.clone();
    tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(n) => {
                    ev.from_notice(&n);
                }
                Err(broadcast::error::RecvError::Lagged(k)) => {
                    // de notices-bus heeft geen buffer: deze meldingen worden nooit een event
                    crate::metrics::lagged("events", k);
                    tracing::warn!("events: missed {k} notices");
                }
                Err(_) => break,
            }
        }
    });
    for (i, w) in app.cfg.webhooks.iter().filter(|w| w.enabled && !w.url.trim().is_empty()).enumerate() {
        app.events.webhooks.lock().unwrap().push(WebhookStatus { name: w.name.clone(), url: w.url.clone(), ..Default::default() });
        tokio::spawn(webhook(app.events.clone(), i, w.clone()));
    }
}

// ---------------- webhooks ----------------

/// HMAC-SHA256 (RFC 2104), zonder extra crate.
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner = Sha256::new();
    inner.update(k.map(|b| b ^ 0x36));
    inner.update(msg);
    let mut outer = Sha256::new();
    outer.update(k.map(|b| b ^ 0x5c));
    outer.update(inner.finalize());
    outer.finalize().into()
}

fn verstuur(w: &Webhook, ev: &Ev) -> Result<(), String> {
    let mut r = ureq::post(&w.url)
        .timeout(Duration::from_secs(10))
        .set("Content-Type", "application/json")
        .set("User-Agent", concat!("skirmtak/", env!("CARGO_PKG_VERSION")))
        .set("X-Skirmtak-Event", ev.kind)
        .set("X-Skirmtak-Delivery", &ev.id.to_string());
    if !w.secret.is_empty() {
        r = r.set("X-Skirmtak-Signature", &format!("sha256={}", hex::encode(hmac_sha256(w.secret.as_bytes(), ev.json.as_bytes()))));
    }
    for (k, v) in &w.headers {
        r = r.set(k, v);
    }
    match r.send_string(&ev.json) {
        Ok(_) => Ok(()),
        Err(ureq::Error::Status(c, resp)) => Err(format!("HTTP {c} {}", resp.status_text())),
        Err(e) => Err(e.to_string()),
    }
}

async fn webhook(events: Arc<Events>, i: usize, w: Webhook) {
    let mut rx = events.volg("webhook", None);
    let (tx, mut q) = tokio::sync::mpsc::channel::<Arc<Ev>>(1000);
    let w = Arc::new(w);
    // verzenden: op volgorde, bij fouten een paar keer opnieuw
    let (ev2, w2) = (events.clone(), w.clone());
    tokio::spawn(async move {
        while let Some(ev) = q.recv().await {
            let mut wacht = 1;
            for poging in 0..4 {
                let (w3, e3) = (w2.clone(), ev.clone());
                let r = tokio::task::spawn_blocking(move || verstuur(&w3, &e3)).await.unwrap_or_else(|e| Err(e.to_string()));
                let klaar = {
                let mut st = ev2.webhooks.lock().unwrap();
                let s = &mut st[i];
                match r {
                    Ok(()) => {
                        s.sent += 1;
                        s.last_ok = Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
                        true
                    }
                    Err(e) => {
                        if poging == 0 || s.last_error.as_deref() != Some(&e) {
                            tracing::warn!("webhook {}: {e}", w2.name);
                        }
                        s.last_error = Some(e);
                        if poging == 3 {
                            s.failed += 1;
                        }
                        false
                    }
                }
                };
                if klaar {
                    break;
                }
                if poging < 3 {
                    tokio::time::sleep(Duration::from_secs(wacht)).await;
                    wacht *= 5;
                }
            }
        }
    });
    let mut laatste: HashMap<String, Instant> = HashMap::new();
    loop {
        let Some(ev) = rx.volgende().await else { break };
        if !(ev.visible(&w.groups) && (type_matches(&w.events, ev.kind) || ev.kind == "test")) {
            continue;
        }
        if ev.kind == "position" && w.position_interval_s > 0 {
            let uid = ev.uid.clone().unwrap_or_default();
            if laatste.get(&uid).is_some_and(|t| t.elapsed() < Duration::from_secs(w.position_interval_s as u64)) {
                continue;
            }
            if laatste.len() > 5000 {
                laatste.retain(|_, t| t.elapsed() < Duration::from_secs(3600));
            }
            laatste.insert(uid, Instant::now());
        }
        if tx.try_send(ev).is_err() {
            events.webhooks.lock().unwrap()[i].dropped += 1;
        }
        events.webhooks.lock().unwrap()[i].queued = 1000 - tx.capacity();
    }
}

// ---------------- HTTP ----------------

pub fn routes() -> Router<Arc<App>> {
    Router::new()
        .route("/api/events", get(sse))
        .route("/api/events/recent", get(recent))
        .route("/api/webhooks", get(webhooks))
        .route("/api/webhooks/test", post(test))
}

#[derive(serde::Deserialize, Default)]
pub struct EventQuery {
    /// `chat,emergency` of `client*`
    #[serde(default)]
    types: String,
    since: Option<u64>,
    limit: Option<usize>,
}

fn groups_of(u: &skirmtak_api::User) -> Vec<String> {
    if u.can_view() {
        vec![ALL.to_string()]
    } else {
        crate::hub::effective_groups(&u.groups)
    }
}

fn split(s: &str) -> Vec<String> {
    s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()
}

/// `GET /api/events`: Server-Sent Events. `?types=chat,emergency`; bijlezen met `Last-Event-ID` of `?since=`.
async fn sse(State(app): State<Arc<App>>, Auth(u): Auth, headers: HeaderMap, Query(q): Query<EventQuery>) -> Response {
    let groups = groups_of(&u);
    let types = split(&q.types);
    let since = headers.get("last-event-id").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).or(q.since);
    let volger = app.events.volg("sse", since);
    let ok = move |e: &Ev| e.visible(&groups) && type_matches(&types, e.kind);
    let stream = futures_util::stream::unfold(volger, move |mut volger| {
        let ok = ok.clone();
        async move {
            loop {
                let ev = volger.volgende().await?;
                if !ok(&ev) {
                    continue;
                }
                let item = SseEvent::default().id(ev.id.to_string()).event(ev.kind).data(&*ev.json);
                return Some((Ok::<_, std::convert::Infallible>(item), volger));
            }
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(20))).into_response()
}

/// `GET /api/events/recent?since=<id>&types=…&limit=100`: voor wie liever pollt.
async fn recent(State(app): State<Arc<App>>, Auth(u): Auth, Query(q): Query<EventQuery>) -> Response {
    let groups = groups_of(&u);
    let types = split(&q.types);
    let mut v: Vec<Arc<Ev>> = app.events.since(q.since.unwrap_or(0)).into_iter().filter(|e| e.visible(&groups) && type_matches(&types, e.kind)).collect();
    let limit = q.limit.unwrap_or(100).clamp(1, BUFFER);
    if v.len() > limit {
        v.drain(..v.len() - limit);
    }
    let body = format!("[{}]", v.iter().map(|e| &*e.json).collect::<Vec<_>>().join(","));
    ([(axum::http::header::CONTENT_TYPE, "application/json")], body).into_response()
}

async fn webhooks(State(app): State<Arc<App>>, Admin(_): Admin) -> Response {
    Json(app.events.webhooks.lock().unwrap().clone()).into_response()
}

/// `POST /api/webhooks/test`: test-event naar alle webhooks, SSE en MQTT.
async fn test(State(app): State<Arc<App>>, Admin(a): Admin, body: String) -> Response {
    if a.is_viewer() {
        return err(StatusCode::FORBIDDEN, "kijkmodus");
    }
    let extra: Value = if body.trim().is_empty() { json!({}) } else { serde_json::from_str(&body).unwrap_or(json!({ "text": body })) };
    if !extra.is_object() {
        return bad("verwacht een JSON-object");
    }
    let ev = app.events.emit("test", None, vec![ALL.into()], false, false, vec![], json!({ "by": a.username, "data": extra }));
    Json(json!({ "id": ev.id })).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transcript_requires_recorded_activity_and_stays_private() {
        let events = Events::new("test");
        let mut p = skirmtak_api::PmrActivity {
            channel: 3, active: false, ctcss: None, level_db: -30.0,
            time: "2026-01-01T10:00:00Z".into(), duration_s: Some(2.0), recording: None,
        };
        let missing = events.from_notice(&Notice::Pmr(p.clone())).unwrap();
        assert!(!events.pmr_transcript(missing.id, "test", "admin"));
        p.recording = Some("test.wav".into());
        let source = events.from_notice(&Notice::Pmr(p)).unwrap();
        assert!(!events.pmr_transcript(source.id, "  ", "admin"));
        assert!(!events.pmr_transcript(source.id, &"a".repeat(8193), "admin"));
        assert!(events.pmr_transcript(source.id, " test ", "admin"));
        assert!(events.pmr_transcript(source.id, "dubbel", "admin"));
        let out = events.since(source.id);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].kind, "pmr_transcript");
        assert!(!out[0].public && !out[0].visible(&["team".into()]));
        let data: Value = serde_json::from_str(&out[0].json).unwrap();
        assert_eq!(data["channel"], 3);
        assert_eq!(data["text"], "test");
        assert!(!events.pmr_transcript(out[0].id, "test", "admin"));
    }

    /// Een achterlopende volger leest bij uit de ringbuffer: niets dubbel, niets kwijt, op volgorde.
    #[tokio::test]
    async fn volger_leest_bij_na_achterstand() {
        let events = Events::met_capaciteit("test", 4);
        events.emit("chat", None, vec![ALL.into()], false, false, vec![], json!({}));
        let mut v = events.volg("test", None);
        let ids: Vec<u64> = (0..10).map(|_| events.emit("chat", None, vec![ALL.into()], false, false, vec![], json!({})).id).collect();
        let mut kreeg = vec![];
        for _ in 0..10 {
            kreeg.push(v.volgende().await.unwrap().id);
        }
        assert_eq!(kreeg, ids, "alle 10, zonder het event van vóór het volgen");
        // bijlezen met `since` (Last-Event-ID)
        let mut v = events.volg("test", Some(ids[6]));
        assert_eq!(v.volgende().await.unwrap().id, ids[7]);
    }

    #[test]
    fn hmac_rfc4231() {
        assert_eq!(hex::encode(hmac_sha256(b"Jefe", b"what do ya want for nothing?")), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        let lang = [0xaa; 131];
        assert_eq!(
            hex::encode(hmac_sha256(&lang, b"Test Using Larger Than Block-Size Key - Hash Key First")),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    #[test]
    fn soorten_en_zichtbaarheid() {
        let e = Events::new("test");
        let c = |t: &str, team: Option<&str>, chat: bool, private: bool| skirmtak_api::CotNotice {
            uid: "u1".into(),
            cot_type: t.into(),
            callsign: Some("viper".into()),
            team: team.map(str::to_string),
            role: None,
            lat: 52.0,
            lon: 5.0,
            time: String::new(),
            stale: String::new(),
            sender: None,
            groups: vec!["Blauw".into()],
            chat: chat.then(|| "All Chat Rooms".into()),
            chat_sender: None,
            remarks: "hoi".into(),
            emergency: None,
            private,
            links: vec![],
            course: None,
            speed: None,
        };
        let k = |n| e.from_notice(&Notice::Cot(n)).map(|x| x.kind);
        assert_eq!(k(c("a-f-G-U-C", Some("Blue"), false, false)), Some("position"));
        assert_eq!(k(c("a-h-G", None, false, false)), Some("marker"));
        assert_eq!(k(c("b-t-f", None, true, false)), Some("chat"));
        assert_eq!(k(c("b-t-f-r", None, false, false)), None);
        assert_eq!(k(c("t-x-c-t", None, false, false)), None);
        assert_eq!(k(c("u-d-f", None, false, false)), Some("drawing"));
        let p = e.from_notice(&Notice::Cot(c("b-t-f", None, true, true))).unwrap();
        assert!(!p.visible(&["Blauw".into()]) && p.visible(&["*".into()]));
        let v: Value = serde_json::from_str(&p.json).unwrap();
        assert_eq!((v["type"].as_str(), v["text"].as_str(), v["callsign"].as_str()), (Some("chat"), Some("hoi"), Some("viper")));
        assert_eq!(e.since(0).len(), 5);
        assert!(type_matches(&["client*".into()], "client_x") && !type_matches(&["chat".into()], "position") && type_matches(&[], "x"));
    }
}
