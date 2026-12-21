//! Ingebouwde MQTT-broker (3.1.1, QoS 0 naar abonnees), zodat Node-RED, Home Assistant en Meshtastic-nodes
//! zonder aparte Mosquitto aan skirmtak kunnen.
//!
//! Topics (prefix standaard `skirmtak`):
//! - uit: `<p>/position/<uid>`, `<p>/marker/<uid>`, `<p>/drawing/<uid>` (retained), `<p>/chat`, `<p>/emergency`,
//!   `<p>/delete`, `<p>/client/connected`, `<p>/client/disconnected`, `<p>/pmr`, `<p>/cot`, `<p>/test`,
//!   `<p>/status` (retained);
//! - in (beheerders en API-tokens): `<p>/cmd/chat`, `<p>/cmd/marker`, `<p>/cmd/emergency`, `<p>/cmd/delete`,
//!   `<p>/cmd/mesh`, `<p>/cmd/cot`; antwoord op `<p>/cmd/result`;
//! - `msh/…`: Meshtastic (nodes met wifi, of de Meshtastic-app als MQTT-proxy); de gateway met
//!   `source = "mqtt"` leest en schrijft hier.
//! - overige topics: vrij voor beheerders (Node-RED ↔ Home Assistant), niet voor spelers.
//!
//! Inloggen: skirmtak-gebruiker + wachtwoord, of een API-token als wachtwoord. Spelers zien alleen events uit
//! hun eigen groepen en geen privéberichten; beheerders en tokens zien alles.

use crate::events::Ev;
use crate::hub::ALL;
use crate::App;
use bytes::{Buf, BufMut, Bytes, BytesMut};
use skirmtak_api::Mqtt;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{broadcast, mpsc, Notify};

const MAX_PACKET: usize = 256 * 1024;
const QUEUE: usize = 2000;

#[derive(Clone, Debug, PartialEq)]
pub enum Role {
    /// beheerder of API-token: alles zien, opdrachten geven, vrije topics
    Admin,
    /// kijker: alles zien, niets sturen
    Viewer,
    /// speler: events uit de eigen groepen
    User(Vec<String>),
    /// Meshtastic-node of -app: alleen `msh/…`
    Mesh,
    /// zonder inloggen: alleen wat openbaar is
    Anon,
}

/// Wie een bericht mag zien.
#[derive(Clone, Debug)]
pub enum Vis {
    Ev { groups: Vec<String>, private: bool, public: bool },
    Mesh,
    Admin,
}

impl Role {
    fn sees(&self, v: &Vis) -> bool {
        match (self, v) {
            (Role::Admin | Role::Viewer, _) => true,
            (Role::User(g), Vis::Ev { groups, private, .. }) => !private && crate::hub::shares(groups, g),
            (Role::Mesh, Vis::Mesh) => true,
            (Role::Anon, Vis::Ev { public, .. }) => *public,
            _ => false,
        }
    }
}

struct Sess {
    client_id: String,
    user: String,
    role: Role,
    filters: Vec<String>,
    tx: mpsc::Sender<Bytes>,
    kick: Arc<Notify>,
    since: String,
}

pub struct Broker {
    cfg: Mqtt,
    prefix: String,
    next: AtomicU64,
    sessions: RwLock<HashMap<u64, Sess>>,
    retained: RwLock<BTreeMap<String, (Bytes, Vis)>>,
    /// `msh/…` van clients, voor de Meshtastic-gateway
    mesh_in: broadcast::Sender<(String, Bytes)>,
    /// opdrachten: (opdracht, payload, gebruiker)
    cmd: Mutex<Option<mpsc::Sender<(String, Bytes, String)>>>,
    pub dropped: AtomicU64,
}

#[derive(serde::Serialize)]
pub struct ClientStatus {
    pub client_id: String,
    pub user: String,
    pub role: String,
    pub subscriptions: Vec<String>,
    pub since: String,
}

/// Past een topic bij een filter (`+` één niveau, `#` de rest)?
pub fn matches(filter: &str, topic: &str) -> bool {
    if topic.starts_with('$') && (filter.starts_with('+') || filter.starts_with('#')) {
        return false;
    }
    let (mut f, mut t) = (filter.split('/'), topic.split('/'));
    loop {
        match (f.next(), t.next()) {
            (Some("#"), _) => return true,
            (Some("+"), Some(_)) => {}
            (Some(a), Some(b)) if a == b => {}
            (None, None) => return true,
            _ => return false,
        }
    }
}

fn valid_filter(f: &str) -> bool {
    let n = f.split('/').count();
    !f.is_empty()
        && f.split('/').enumerate().all(|(i, l)| (l == "#" && i == n - 1) || l == "+" || (!l.contains('#') && !l.contains('+')))
}

/// Eén topicniveau van een uid (geen `/`, `+`, `#`).
pub fn level(s: &str) -> String {
    s.chars().map(|c| if matches!(c, '/' | '+' | '#') || c.is_control() { '_' } else { c }).collect()
}

fn remaining_len(n: usize, b: &mut BytesMut) {
    let mut x = n;
    loop {
        let mut byte = (x % 128) as u8;
        x /= 128;
        if x > 0 {
            byte |= 0x80;
        }
        b.put_u8(byte);
        if x == 0 {
            break;
        }
    }
}

fn packet(first: u8, body: &[u8]) -> Bytes {
    let mut b = BytesMut::with_capacity(body.len() + 5);
    b.put_u8(first);
    remaining_len(body.len(), &mut b);
    b.put_slice(body);
    b.freeze()
}

pub fn publish_packet(topic: &str, payload: &[u8], retain: bool) -> Bytes {
    let mut body = BytesMut::with_capacity(topic.len() + payload.len() + 2);
    body.put_u16(topic.len() as u16);
    body.put_slice(topic.as_bytes());
    body.put_slice(payload);
    packet(0x30 | retain as u8, &body)
}

fn take_str(b: &mut Bytes) -> Option<String> {
    let v = take_bin(b)?;
    String::from_utf8(v.to_vec()).ok()
}

fn take_bin(b: &mut Bytes) -> Option<Bytes> {
    if b.remaining() < 2 {
        return None;
    }
    let n = b.get_u16() as usize;
    (b.remaining() >= n).then(|| b.split_to(n))
}

impl Broker {
    pub fn new(cfg: &Mqtt) -> Arc<Broker> {
        let prefix = cfg.prefix.trim_matches('/').to_string();
        Arc::new(Broker {
            cfg: cfg.clone(),
            prefix: if prefix.is_empty() { "skirmtak".into() } else { prefix },
            next: AtomicU64::new(1),
            sessions: RwLock::default(),
            retained: RwLock::default(),
            mesh_in: broadcast::channel(1024).0,
            cmd: Mutex::new(None),
            dropped: AtomicU64::new(0),
        })
    }

    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    pub fn enabled(&self) -> bool {
        !self.cfg.listen.trim().is_empty() || !self.cfg.listen_tls.trim().is_empty()
    }

    /// `msh/…` dat clients publiceren (voor de Meshtastic-gateway).
    pub fn mesh_subscribe(&self) -> broadcast::Receiver<(String, Bytes)> {
        self.mesh_in.subscribe()
    }

    /// Bericht naar alle abonnees die het mogen zien (en eventueel bewaren).
    pub fn route(&self, topic: &str, payload: Bytes, vis: Vis, retain: bool) {
        if retain {
            let mut r = self.retained.write().unwrap();
            if payload.is_empty() {
                r.remove(topic);
            } else {
                r.insert(topic.to_string(), (payload.clone(), vis.clone()));
            }
        }
        // leeg retained bericht = wissen; abonnees krijgen het ook (zo verdwijnt het in Home Assistant)
        let mut pkt: Option<Bytes> = None;
        for s in self.sessions.read().unwrap().values() {
            if s.role.sees(&vis) && s.filters.iter().any(|f| matches(f, topic)) {
                let p = pkt.get_or_insert_with(|| publish_packet(topic, &payload, false)).clone();
                if s.tx.try_send(p).is_err() {
                    self.dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }

    /// Meshtastic-downlink (de gateway stuurt naar het mesh via MQTT).
    pub fn publish_mesh(&self, topic: &str, payload: Bytes) {
        self.route(topic, payload, Vis::Mesh, false);
    }

    /// Event → topic.
    pub fn event(&self, ev: &Ev) {
        let p = &self.prefix;
        let vis = Vis::Ev { groups: ev.groups.clone(), private: ev.private, public: ev.public };
        let uid = ev.uid.as_deref().map(level).unwrap_or_default();
        let (topic, retain) = match ev.kind {
            "position" | "marker" | "drawing" if !uid.is_empty() => (format!("{p}/{}/{uid}", ev.kind), self.cfg.retain && !ev.private),
            "connected" | "disconnected" => (format!("{p}/client/{}", ev.kind), false),
            k => (format!("{p}/{k}"), false),
        };
        if ev.kind == "delete" {
            for u in &ev.removes {
                for k in ["position", "marker", "drawing"] {
                    let t = format!("{p}/{k}/{}", level(u));
                    // wissen met de zichtbaarheid van wat er stond (geen uid's van andere teams verklappen)
                    let oud = self.retained.read().unwrap().get(&t).map(|r| r.1.clone());
                    if let Some(v) = oud {
                        self.route(&t, Bytes::new(), v, true);
                    }
                }
            }
        }
        self.route(&topic, Bytes::copy_from_slice(ev.json.as_bytes()), vis, retain);
    }

    /// Voor tests: een abonnee zonder netwerk.
    #[cfg(test)]
    pub fn test_abonnee(&self, filter: &str, role: Role) -> mpsc::Receiver<Bytes> {
        let (tx, rx) = mpsc::channel(QUEUE);
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let s = Sess { client_id: format!("test{id}"), user: "test".into(), role, filters: vec![filter.into()], tx, kick: Arc::default(), since: String::new() };
        self.sessions.write().unwrap().insert(id, s);
        rx
    }

    pub fn aantal(&self) -> usize {
        self.sessions.read().unwrap().len()
    }

    pub fn clients(&self) -> Vec<ClientStatus> {
        self.sessions
            .read()
            .unwrap()
            .values()
            .map(|s| ClientStatus {
                client_id: s.client_id.clone(),
                user: s.user.clone(),
                role: match &s.role {
                    Role::Admin => "admin".into(),
                    Role::Viewer => "kijker".into(),
                    Role::User(g) => format!("speler ({})", g.join(", ")),
                    Role::Mesh => "meshtastic".into(),
                    Role::Anon => "anoniem".into(),
                },
                subscriptions: s.filters.clone(),
                since: s.since.clone(),
            })
            .collect()
    }

    /// Mag deze rol op dit topic publiceren? Geeft de zichtbaarheid terug.
    fn may_publish(&self, role: &Role, topic: &str) -> Option<Vis> {
        if topic.is_empty() || topic.starts_with('$') || topic.contains('+') || topic.contains('#') {
            return None;
        }
        let eigen = topic == self.prefix || topic.starts_with(&format!("{}/", self.prefix));
        match role {
            _ if topic.starts_with("msh/") => matches!(role, Role::Admin | Role::Mesh).then_some(Vis::Mesh),
            Role::Admin if topic.starts_with(&format!("{}/cmd/", self.prefix)) => Some(Vis::Admin),
            Role::Admin if !eigen => Some(Vis::Admin),
            _ => None,
        }
    }

    /// Inloggen: (rol, gebruikersnaam) of CONNACK-code.
    fn auth(app: &App, user: Option<&str>, pass: Option<&[u8]>) -> Result<(Role, String), u8> {
        let c = &app.cfg.mqtt;
        let pass = pass.map(|p| String::from_utf8_lossy(p).to_string());
        match (user, pass.as_deref()) {
            (Some(u), Some(p)) if !c.meshtastic_password.is_empty() && u == c.meshtastic_user && p == c.meshtastic_password => Ok((Role::Mesh, u.to_string())),
            (u, Some(p)) if !p.is_empty() => {
                if let Some(a) = crate::web::api_user(app, p) {
                    return Ok((Role::Admin, a.username));
                }
                let u = u.unwrap_or_default();
                match app.db.verify(u, p) {
                    Some(x) if x.is_admin() => Ok((Role::Admin, x.username)),
                    Some(x) if x.is_viewer() => Ok((Role::Viewer, x.username)),
                    Some(x) => Ok((Role::User(crate::hub::effective_groups(&x.groups)), x.username)),
                    None => Err(4),
                }
            }
            (None, None) if c.anonymous => Ok((Role::Anon, "anoniem".into())),
            _ => Err(5),
        }
    }
}

// ---------------- verbindingen ----------------

async fn read_packet<R: AsyncRead + Unpin>(r: &mut R, buf: &mut BytesMut) -> std::io::Result<Option<(u8, Bytes)>> {
    loop {
        if buf.len() >= 2 {
            let (mut n, mut mul, mut i) = (0usize, 1usize, 1usize);
            let mut compleet = false;
            while i < buf.len() && i <= 4 {
                let b = buf[i];
                n += (b & 0x7f) as usize * mul;
                mul *= 128;
                i += 1;
                if b & 0x80 == 0 {
                    compleet = true;
                    break;
                }
            }
            if !compleet && i > 4 {
                return Err(std::io::Error::other("ongeldige lengte"));
            }
            if compleet {
                if n > MAX_PACKET {
                    return Err(std::io::Error::other("pakket te groot"));
                }
                if buf.len() >= i + n {
                    let first = buf[0];
                    buf.advance(i);
                    return Ok(Some((first, buf.split_to(n).freeze())));
                }
            }
        }
        if r.read_buf(buf).await? == 0 {
            return Ok(None);
        }
    }
}

async fn connection<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(app: Arc<App>, broker: Arc<Broker>, stream: S, addr: String) {
    let (mut rd, mut wr) = tokio::io::split(stream);
    let mut buf = BytesMut::with_capacity(4096);
    // CONNECT
    let first = tokio::time::timeout(Duration::from_secs(10), read_packet(&mut rd, &mut buf)).await;
    let Ok(Ok(Some((0x10, mut b)))) = first else { return };
    let Some(proto) = take_str(&mut b) else { return };
    if b.remaining() < 4 {
        return;
    }
    let level_ = b.get_u8();
    let flags = b.get_u8();
    let keepalive = b.get_u16();
    if !((proto == "MQTT" && level_ == 4) || (proto == "MQIsdp" && level_ == 3)) {
        let _ = wr.write_all(&[0x20, 2, 0, 1]).await; // protocolversie niet ondersteund (MQTT 5 → kies 3.1.1)
        return;
    }
    let Some(mut client_id) = take_str(&mut b) else { return };
    let mut will: Option<(String, Bytes, bool)> = None;
    if flags & 0x04 != 0 {
        let (Some(t), Some(m)) = (take_str(&mut b), take_bin(&mut b)) else { return };
        will = Some((t, m, flags & 0x20 != 0));
    }
    let user = if flags & 0x80 != 0 { take_str(&mut b) } else { None };
    let pass = if flags & 0x40 != 0 { take_bin(&mut b) } else { None };
    let auth = {
        let app = app.clone();
        tokio::task::spawn_blocking(move || Broker::auth(&app, user.as_deref(), pass.as_deref())).await.unwrap_or(Err(3))
    };
    let (role, user) = match auth {
        Ok(x) => x,
        Err(code) => {
            tracing::info!("MQTT {addr}: login rejected ({code})");
            let _ = wr.write_all(&[0x20, 2, 0, code]).await;
            return;
        }
    };
    if client_id.is_empty() {
        client_id = format!("skirmtak-{}", uuid::Uuid::new_v4().simple());
    }
    let id = broker.next.fetch_add(1, Ordering::Relaxed);
    let (tx, mut rx) = mpsc::channel::<Bytes>(QUEUE);
    let kick = Arc::new(Notify::new());
    {
        let mut s = broker.sessions.write().unwrap();
        // zelfde client-id: oude verbinding eruit
        for o in s.values().filter(|o| o.client_id == client_id) {
            o.kick.notify_one();
        }
        s.retain(|_, o| o.client_id != client_id);
        s.insert(
            id,
            Sess { client_id: client_id.clone(), user: user.clone(), role: role.clone(), filters: vec![], tx: tx.clone(), kick: kick.clone(), since: crate::cot::ts(0) },
        );
    }
    tracing::info!("MQTT {addr}: {client_id} logged in as {user} ({role:?})");
    let _ = tx.try_send(Bytes::from_static(&[0x20, 2, 0, 0]));
    let writer = tokio::spawn(async move {
        while let Some(p) = rx.recv().await {
            if wr.write_all(&p).await.is_err() {
                break;
            }
        }
        let _ = wr.shutdown().await;
    });
    let timeout = if keepalive == 0 { Duration::from_secs(3600) } else { Duration::from_millis(keepalive as u64 * 1500) };
    let mut netjes = false;
    loop {
        let p = tokio::select! {
            _ = kick.notified() => break,
            r = tokio::time::timeout(timeout, read_packet(&mut rd, &mut buf)) => r,
        };
        let Ok(Ok(Some((first, mut b)))) = p else { break };
        match first >> 4 {
            3 => {
                let qos = (first >> 1) & 3;
                let retain = first & 1 != 0;
                let Some(topic) = take_str(&mut b) else { break };
                let pid = if qos > 0 {
                    if b.remaining() < 2 {
                        break;
                    }
                    Some(b.get_u16())
                } else {
                    None
                };
                match (qos, pid) {
                    (1, Some(i)) => {
                        let _ = tx.try_send(packet(0x40, &i.to_be_bytes()));
                    }
                    (2, Some(i)) => {
                        let _ = tx.try_send(packet(0x50, &i.to_be_bytes()));
                    }
                    _ => {}
                }
                inbound(&broker, &role, &user, &topic, b, retain);
            }
            6 => {
                // PUBREL → PUBCOMP
                if b.remaining() >= 2 {
                    let _ = tx.try_send(packet(0x70, &b[..2]));
                }
            }
            8 => {
                // SUBSCRIBE
                if b.remaining() < 2 {
                    break;
                }
                let pid = b.get_u16();
                let mut granted = vec![];
                let mut nieuw = vec![];
                while b.has_remaining() {
                    let Some(f) = take_str(&mut b) else { break };
                    if !b.has_remaining() {
                        break;
                    }
                    let _qos = b.get_u8();
                    if valid_filter(&f) {
                        granted.push(0u8);
                        nieuw.push(f);
                    } else {
                        granted.push(0x80);
                    }
                }
                let mut body = pid.to_be_bytes().to_vec();
                body.extend(&granted);
                let _ = tx.try_send(packet(0x90, &body));
                // retained berichten die passen
                {
                    let r = broker.retained.read().unwrap();
                    for (t, (pl, vis)) in r.iter() {
                        if role.sees(vis) && nieuw.iter().any(|f| matches(f, t)) {
                            let _ = tx.try_send(publish_packet(t, pl, true));
                        }
                    }
                }
                if let Some(s) = broker.sessions.write().unwrap().get_mut(&id) {
                    for f in nieuw {
                        if !s.filters.contains(&f) {
                            s.filters.push(f);
                        }
                    }
                }
            }
            10 => {
                // UNSUBSCRIBE
                if b.remaining() < 2 {
                    break;
                }
                let pid = b.get_u16();
                let mut weg = vec![];
                while let Some(f) = take_str(&mut b) {
                    weg.push(f);
                }
                if let Some(s) = broker.sessions.write().unwrap().get_mut(&id) {
                    s.filters.retain(|f| !weg.contains(f));
                }
                let _ = tx.try_send(packet(0xB0, &pid.to_be_bytes()));
            }
            12 => {
                let _ = tx.try_send(Bytes::from_static(&[0xD0, 0]));
            }
            14 => {
                netjes = true;
                break;
            }
            4 | 5 | 7 => {} // PUBACK/PUBREC/PUBCOMP: wij sturen alleen QoS 0
            _ => break,
        }
    }
    broker.sessions.write().unwrap().remove(&id);
    drop(tx);
    writer.abort();
    if let (false, Some((t, m, r))) = (netjes, will) {
        inbound(&broker, &role, &user, &t, m, r);
    }
    tracing::info!("MQTT {addr}: {client_id} disconnected");
}

/// Bericht van een client.
pub(crate) fn inbound(broker: &Broker, role: &Role, user: &str, topic: &str, payload: Bytes, retain: bool) {
    let Some(vis) = broker.may_publish(role, topic) else {
        tracing::debug!("MQTT: {user} may not publish to {topic}");
        return;
    };
    if topic.starts_with("msh/") {
        let _ = broker.mesh_in.send((topic.to_string(), payload.clone()));
    }
    if let Some(c) = topic.strip_prefix(&format!("{}/cmd/", broker.prefix)) {
        if c != "result" {
            if let Some(tx) = broker.cmd.lock().unwrap().as_ref() {
                let _ = tx.try_send((c.to_string(), payload.clone(), user.to_string()));
            }
        }
        broker.route(topic, payload, vis, false);
        return;
    }
    broker.route(topic, payload, vis, retain);
}

// ---------------- opdrachten ----------------

/// `to` invullen als die ontbreekt: `callsign` → privé, `group` → groep, anders iedereen.
fn met_doel(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        if !o.contains_key("to") {
            let to = if o.contains_key("callsign") {
                "callsign"
            } else if o.contains_key("group") {
                "group"
            } else {
                "all"
            };
            o.insert("to".into(), json!(to));
        }
    }
    v
}

fn opdracht(app: &App, cmd: &str, payload: &[u8], user: &str) -> Result<Value, String> {
    let tekst = String::from_utf8_lossy(payload).trim().to_string();
    let v: Value = serde_json::from_str(&tekst).unwrap_or(Value::Null);
    let by = format!("mqtt:{user}");
    let ontbreekt = |e: serde_json::Error| e.to_string();
    match cmd {
        "chat" => {
            let req: skirmtak_api::ChatRequest = if v.is_object() {
                serde_json::from_value(met_doel(v)).map_err(ontbreekt)?
            } else {
                skirmtak_api::ChatRequest { target: skirmtak_api::Target::All, text: tekst.clone(), sender: None }
            };
            if req.text.trim().is_empty() {
                return Err("lege tekst".into());
            }
            crate::web::do_chat(app, &req, &by);
            Ok(json!({}))
        }
        "marker" => {
            let m: skirmtak_api::MarkerRequest = serde_json::from_value(met_doel(v)).map_err(ontbreekt)?;
            Ok(json!({ "uid": crate::web::do_marker(app, &m, &by) }))
        }
        "emergency" => {
            let e: skirmtak_api::EmergencyRequest = serde_json::from_value(v).map_err(ontbreekt)?;
            crate::web::do_emergency(app, &e, &by);
            Ok(json!({}))
        }
        "delete" => {
            let uid = v.get("uid").and_then(Value::as_str).map(str::to_string).unwrap_or(tekst);
            if uid.is_empty() {
                return Err("uid ontbreekt".into());
            }
            crate::web::do_delete(app, &uid, &by);
            Ok(json!({ "uid": uid }))
        }
        "mesh" => {
            let (text, gw) = match &v {
                Value::Object(o) => (o.get("text").and_then(Value::as_str).unwrap_or_default().to_string(), o.get("gateway").and_then(Value::as_str).map(str::to_string)),
                _ => (tekst, None),
            };
            if text.trim().is_empty() {
                return Err("lege tekst".into());
            }
            let gws: Vec<_> = app.mesh.gateways.iter().filter(|g| gw.as_ref().is_none_or(|n| *n == g.cfg.name)).collect();
            if gws.is_empty() {
                return Err("geen Meshtastic-gateway actief".into());
            }
            for g in gws {
                g.send_text(text.trim());
            }
            Ok(json!({}))
        }
        "cot" => {
            let uid = crate::web::publish_cot(app, &tekst, None, None, &by)?;
            Ok(json!({ "uid": uid }))
        }
        _ => Err(format!("onbekende opdracht {cmd} (chat, marker, emergency, delete, mesh, cot)")),
    }
}

// ---------------- starten ----------------

pub fn spawn(app: Arc<App>) {
    let broker = app.mqtt.clone();
    if !broker.enabled() {
        return;
    }
    // events → topics
    let (b, mut rx) = (broker.clone(), app.events.subscribe());
    tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(ev) => b.event(&ev),
                Err(broadcast::error::RecvError::Lagged(k)) => tracing::warn!("MQTT: missed {k} events"),
                Err(_) => break,
            }
        }
    });
    // opdrachten
    let (tx, mut crx) = mpsc::channel::<(String, Bytes, String)>(256);
    *broker.cmd.lock().unwrap() = Some(tx);
    let (a, b) = (app.clone(), broker.clone());
    tokio::spawn(async move {
        while let Some((cmd, payload, user)) = crx.recv().await {
            let r = opdracht(&a, &cmd, &payload, &user);
            let antwoord = match &r {
                Ok(v) => {
                    tracing::info!("MQTT: command {cmd} from {user}");
                    let mut v = v.clone();
                    v["ok"] = json!(true);
                    v["cmd"] = json!(cmd);
                    v
                }
                Err(e) => {
                    tracing::warn!("MQTT: command {cmd} from {user}: {e}");
                    json!({ "ok": false, "cmd": cmd, "error": e })
                }
            };
            b.route(&format!("{}/cmd/result", b.prefix), Bytes::from(antwoord.to_string()), Vis::Admin, false);
        }
    });
    let status = json!({ "online": true, "server": app.cfg.hostname, "version": env!("CARGO_PKG_VERSION"), "since": app.started });
    broker.route(&format!("{}/status", broker.prefix), Bytes::from(status.to_string()), Vis::Ev { groups: vec![ALL.into()], private: false, public: true }, true);

    let cfg = app.cfg.mqtt.clone();
    if !cfg.listen.trim().is_empty() {
        let (app, broker, addr) = (app.clone(), broker.clone(), cfg.listen.clone());
        tokio::spawn(async move {
            let l = match tokio::net::TcpListener::bind(&addr).await {
                Ok(l) => l,
                Err(e) => return tracing::error!("MQTT {addr}: {e}"),
            };
            tracing::info!("MQTT broker on {addr}");
            while let Ok((s, peer)) = l.accept().await {
                let _ = s.set_nodelay(true);
                tokio::spawn(connection(app.clone(), broker.clone(), s, peer.to_string()));
            }
        });
    }
    if !cfg.listen_tls.trim().is_empty() {
        let addr = cfg.listen_tls.clone();
        let tls = match crate::tls::server_config(&app.ca, false, false) {
            Ok(t) => t,
            Err(e) => return tracing::error!("MQTT TLS: {e}"),
        };
        tokio::spawn(async move {
            let l = match tokio::net::TcpListener::bind(&addr).await {
                Ok(l) => l,
                Err(e) => return tracing::error!("MQTT {addr}: {e}"),
            };
            tracing::info!("MQTT broker (TLS) on {addr}");
            let acc = tokio_rustls::TlsAcceptor::from(tls);
            while let Ok((s, peer)) = l.accept().await {
                let (acc, app, broker) = (acc.clone(), app.clone(), broker.clone());
                tokio::spawn(async move {
                    if let Ok(Ok(t)) = tokio::time::timeout(Duration::from_secs(10), acc.accept(s)).await {
                        connection(app, broker, t, peer.to_string()).await;
                    }
                });
            }
        });
    }
}

pub fn routes() -> axum::Router<Arc<App>> {
    axum::Router::new().route("/api/mqtt", axum::routing::get(status))
}

async fn status(axum::extract::State(app): axum::extract::State<Arc<App>>, _a: crate::web::Admin) -> axum::Json<Value> {
    let b = &app.mqtt;
    axum::Json(json!({
        "enabled": b.enabled(),
        "listen": app.cfg.mqtt.listen,
        "listen_tls": app.cfg.mqtt.listen_tls,
        "prefix": b.prefix,
        "clients": b.clients(),
        "retained": b.retained.read().unwrap().len(),
        "dropped": b.dropped.load(Ordering::Relaxed),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters() {
        assert!(matches("skirmtak/#", "skirmtak/position/u1"));
        assert!(matches("skirmtak/#", "skirmtak"));
        assert!(matches("skirmtak/+/u1", "skirmtak/marker/u1"));
        assert!(!matches("skirmtak/+", "skirmtak/position/u1"));
        assert!(!matches("#", "$SYS/x"));
        assert!(matches("msh/+/2/e/#", "msh/EU_868/2/e/LongFast/!a1b2c3d4"));
        assert!(valid_filter("a/+/#") && !valid_filter("a/#/b") && !valid_filter("a/b#") && !valid_filter(""));
        assert_eq!(level("a/b+c#"), "a_b_c_");
    }

    #[test]
    fn rechten() {
        let b = Broker::new(&Mqtt::default());
        let ev = |private, public| Vis::Ev { groups: vec!["Blauw".into()], private, public };
        assert!(Role::User(vec!["Blauw".into()]).sees(&ev(false, false)));
        assert!(!Role::User(vec!["Rood".into()]).sees(&ev(false, false)));
        assert!(!Role::User(vec!["Blauw".into()]).sees(&ev(true, false)));
        assert!(Role::Anon.sees(&ev(false, true)) && !Role::Anon.sees(&ev(false, false)));
        assert!(!Role::Mesh.sees(&ev(false, true)) && Role::Mesh.sees(&Vis::Mesh));
        assert!(b.may_publish(&Role::Mesh, "msh/EU_868/2/e/LongFast/!1").is_some());
        assert!(b.may_publish(&Role::Mesh, "skirmtak/cmd/chat").is_none());
        assert!(b.may_publish(&Role::Admin, "skirmtak/cmd/chat").is_some());
        assert!(b.may_publish(&Role::Admin, "skirmtak/position/x").is_none(), "eigen topics alleen van de server");
        assert!(b.may_publish(&Role::Admin, "huis/licht").is_some());
        assert!(b.may_publish(&Role::User(vec![]), "huis/licht").is_none());
        assert!(b.may_publish(&Role::Viewer, "skirmtak/cmd/chat").is_none());
    }
}
