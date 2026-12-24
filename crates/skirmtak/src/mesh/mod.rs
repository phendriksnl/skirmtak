//! Meshtastic-gateway: koppelt een LoRa-mesh aan de TAK-server via één node (USB-serieel of TCP).
//!
//! mesh → server: posities (ook van trackers zonder telefoon), TAK-berichten (V1: oude ATAK-plugin, poort 72;
//! V2: Meshtastic-app 2.8 met lokale TAK-server, poort 78: positie, chat, noodmelding, markers) en
//! tekstberichten worden CoT.
//! server → mesh: chat, omroep en noodmeldingen (als TAK-chat en als tekst), privéchat naar spelers die alleen
//! via LoRa bereikbaar zijn, posities alleen als dat aan staat. Er is weinig zendtijd: een wachtrij met
//! voorrang voor chat en een minimale pauze.
//!
//! Spelers met 5G én LoRa (ATAK verbonden met skirmtak én met de lokale TAK-server van de Meshtastic-app):
//! - posities: zolang de server-kopie vers is (`dubbel_s`), valt de LoRa-kopie weg; daarna neemt LoRa het over;
//! - chat en noodmeldingen: dezelfde bericht-uid via twee wegen wordt één keer doorgegeven;
//! - naar het mesh: wat zo'n speler stuurt, zet zijn eigen telefoon al op LoRa, dus de gateway zendt het niet
//!   nog eens uit (bespaart zendtijd).

pub mod proto;
pub mod mqttbron;
pub mod takv2;

use crate::cot::{self, esc, Event};
use crate::hub::{effective_groups, shares, Envelope, Hub};
use skirmtak_api::i18n::vertaalf;
use skirmtak_api::{MeshNode, MeshStatus, Meshtastic};
use prost::Message;
use proto::*;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, Notify};

const QUEUE_MAX: usize = 30;

pub struct Mesh {
    pub gateways: Vec<Arc<Gateway>>,
}

impl Mesh {
    /// `en`: teksten van de server zelf (naar telefoons en het mesh) in het Engels (`language`).
    pub fn new(cfgs: &[Meshtastic], data_dir: &std::path::Path, en: bool) -> Arc<Mesh> {
        // één geheugen voor alle gateways: hetzelfde pakket via USB-node én via MQTT telt één keer
        let gezien: Gezien = Arc::default();
        Arc::new(Mesh {
            gateways: cfgs
                .iter()
                .filter(|c| c.enabled)
                .map(|c| {
                    let mut g = Gateway::new(c.clone(), data_dir.to_path_buf());
                    g.gezien = gezien.clone();
                    g.en = en;
                    Arc::new(g)
                })
                .collect(),
        })
    }

    pub fn spawn(&self, hub: Arc<Hub>, broker: Arc<crate::mqtt::Broker>) {
        for g in &self.gateways {
            tokio::spawn(g.clone().run(hub.clone(), broker.clone()));
            tokio::spawn(g.clone().forward(hub.clone()));
        }
    }

    pub fn status(&self) -> Vec<MeshStatus> {
        self.gateways.iter().map(|g| g.status()).collect()
    }
}

/// (afzender, pakket-id) → wanneer: hetzelfde LoRa-pakket via meerdere nodes/gateways maar één keer verwerken.
type Gezien = Arc<Mutex<HashMap<(u32, u32), Instant>>>;

/// Wie waar gezien is (dubbel pad 5G + LoRa).
#[derive(Default)]
struct Sporen {
    /// uid → laatst via de server (4G/5G, wifi) gezien
    server: HashMap<String, Instant>,
    /// TAK-uid → laatst op het mesh gehoord
    mesh: HashMap<String, Instant>,
    /// chat- en noodmelding-sleutels die al zijn doorgegeven
    berichten: HashMap<String, Instant>,
    v2_gehoord: Option<Instant>,
    opgeruimd: Option<Instant>,
}

impl Sporen {
    fn opruimen(&mut self) {
        if self.opgeruimd.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            return;
        }
        self.opgeruimd = Some(Instant::now());
        let oud = Duration::from_secs(1800);
        self.server.retain(|_, t| t.elapsed() < oud);
        self.mesh.retain(|_, t| t.elapsed() < oud);
        self.berichten.retain(|_, t| t.elapsed() < Duration::from_secs(600));
    }
    fn recent(m: &HashMap<String, Instant>, k: &str, s: u64) -> bool {
        m.get(k).is_some_and(|t| t.elapsed() < Duration::from_secs(s))
    }
}

/// Sleutel voor chat zonder bericht-uid (V1, tekst): afzender + tekst.
fn chat_sleutel(afzender: &str, tekst: &str) -> String {
    format!("t:{afzender}:{}", tekst.trim())
}

#[derive(Default, Clone)]
struct Node {
    user: Option<User>,
    lat: Option<f64>,
    lon: Option<f64>,
    last_heard: Option<chrono::DateTime<chrono::Utc>>,
    snr: Option<f32>,
    hops: Option<u32>,
    battery: Option<u32>,
    /// TAK: uid en callsign van de telefoon.
    atak: Option<(String, String)>,
    /// `v1` of `v2`
    tak: Option<&'static str>,
}

struct Out {
    prio: bool,
    /// Posities: per speler maar één in de wachtrij.
    key: Option<String>,
    data: Data,
}

#[derive(Default)]
struct State {
    connected: bool,
    error: Option<String>,
    my_num: Option<u32>,
    received: u64,
    sent: u64,
    firmware: Option<String>,
    dubbel: u64,
    bespaard: u64,
}

pub struct Gateway {
    pub cfg: Meshtastic,
    state: RwLock<State>,
    nodes: RwLock<HashMap<u32, Node>>,
    queue: Mutex<VecDeque<Out>>,
    queued: Notify,
    /// Laatste positie per TAK-uid naar het mesh.
    pli_sent: Mutex<HashMap<String, Instant>>,
    sporen: Mutex<Sporen>,
    woordenboeken: RwLock<Arc<takv2::Woordenboeken>>,
    data_dir: std::path::PathBuf,
    gezien: Gezien,
    /// Teksten van de server zelf in het Engels (`language`).
    pub en: bool,
}

impl Gateway {
    pub fn new(cfg: Meshtastic, data_dir: std::path::PathBuf) -> Gateway {
        Gateway {
            cfg,
            state: RwLock::default(),
            nodes: RwLock::default(),
            queue: Mutex::default(),
            queued: Notify::new(),
            pli_sent: Mutex::default(),
            sporen: Mutex::default(),
            woordenboeken: RwLock::new(Arc::new(takv2::Woordenboeken::leeg())),
            data_dir,
            gezien: Gezien::default(),
            en: true,
        }
    }

    /// Welk TAK-formaat nu naar het mesh gaat.
    fn formaat(&self) -> &'static str {
        match self.cfg.tak_formaat.to_lowercase().as_str() {
            "v1" => "v1",
            "v2" => "v2",
            "beide" | "both" => "beide",
            _ => {
                let fw = self.state.read().unwrap().firmware.clone().unwrap_or_default();
                let mut d = fw.split('.').filter_map(|x| x.parse::<u32>().ok());
                let nieuw = matches!((d.next(), d.next()), (Some(a), Some(b)) if a > 2 || (a == 2 && b >= 8));
                let v2 = self.sporen.lock().unwrap().v2_gehoord.is_some_and(|t| t.elapsed() < Duration::from_secs(3600));
                if nieuw || v2 {
                    "v2"
                } else {
                    "v1"
                }
            }
        }
    }

    fn sender(&self) -> String {
        format!("mesh:{}", self.cfg.name)
    }

    pub fn status(&self) -> MeshStatus {
        let formaat = self.formaat();
        let server: HashMap<String, Instant> = self.sporen.lock().unwrap().server.clone();
        let st = self.state.read().unwrap();
        let mut nodes: Vec<MeshNode> = self
            .nodes
            .read()
            .unwrap()
            .iter()
            .filter(|(n, _)| Some(**n) != st.my_num)
            .map(|(n, d)| MeshNode {
                id: node_id(*n),
                long_name: d.user.as_ref().map(|u| u.long_name.clone()).unwrap_or_default(),
                short_name: d.user.as_ref().map(|u| u.short_name.clone()).unwrap_or_default(),
                callsign: d.atak.as_ref().map(|a| a.1.clone()).unwrap_or_else(|| self.callsign(*n, d).0),
                last_heard: d.last_heard.map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
                snr: d.snr,
                hops: d.hops,
                battery: d.battery,
                lat: d.lat,
                lon: d.lon,
                atak: d.atak.is_some(),
                ook_server: d.atak.as_ref().is_some_and(|a| Sporen::recent(&server, &a.0, 300)),
                tak: d.tak.map(str::to_string),
            })
            .collect();
        nodes.sort_by(|a, b| b.last_heard.cmp(&a.last_heard));
        let my = st.my_num;
        MeshStatus {
            name: self.cfg.name.clone(),
            source: self.cfg.source.clone(),
            connected: st.connected,
            error: st.error.clone(),
            my_node: my.map(node_id),
            my_name: my.and_then(|m| self.nodes.read().unwrap().get(&m).and_then(|n| n.user.as_ref().map(|u| u.long_name.clone()))),
            received: st.received,
            sent: st.sent,
            queued: self.queue.lock().unwrap().len(),
            nodes,
            firmware: st.firmware.clone(),
            tak_formaat: formaat.to_string(),
            dubbel: st.dubbel,
            bespaard: st.bespaard,
        }
    }

    /// Callsign en teamkleur van een node zonder ATAK: uit `names`, anders de Meshtastic-naam.
    fn callsign(&self, num: u32, n: &Node) -> (String, String) {
        let id = node_id(num);
        if let Some(v) = self.cfg.names.get(&id) {
            let mut p = v.splitn(2, ',').map(str::trim);
            let cs = p.next().filter(|s| !s.is_empty()).unwrap_or(&id).to_string();
            let team = p.next().filter(|s| !s.is_empty()).map(kleur).unwrap_or_else(|| self.cfg.team.clone());
            return (cs, team);
        }
        let cs = n
            .user
            .as_ref()
            .map(|u| if u.long_name.trim().is_empty() { u.short_name.clone() } else { u.long_name.clone() })
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(id);
        (cs, self.cfg.team.clone())
    }

    /// Tekst naar het mesh (webapp, omroep).
    pub fn send_text(&self, text: &str) {
        self.enqueue(Out { prio: true, key: None, data: Data { portnum: port::TEXT_MESSAGE, payload: clip(text, 200).into_bytes() } });
    }

    fn enqueue(&self, o: Out) {
        let mut q = self.queue.lock().unwrap();
        if let Some(k) = &o.key {
            q.retain(|x| x.key.as_ref() != Some(k));
        }
        if o.prio {
            // achter de andere voorrangsberichten, vóór posities
            let i = q.iter().position(|x| !x.prio).unwrap_or(q.len());
            q.insert(i, o);
        } else {
            q.push_back(o);
        }
        while q.len() > QUEUE_MAX {
            match q.iter().rposition(|x| !x.prio) {
                Some(i) => q.remove(i),
                None => q.pop_front(),
            };
        }
        drop(q);
        self.queued.notify_one();
    }

    // ---------------- verbinding ----------------

    async fn run(self: Arc<Self>, hub: Arc<Hub>, broker: Arc<crate::mqtt::Broker>) {
        {
            let (map, url) = (self.data_dir.join("meshtastic"), self.cfg.woordenboek_url.clone());
            if let Ok(w) = tokio::task::spawn_blocking(move || takv2::Woordenboeken::laden(&map, &url)).await {
                if !w.compleet() {
                    tracing::warn!("Meshtastic {}: TAK V2 dictionaries missing; compressed V2 messages will be skipped", self.cfg.name);
                }
                *self.woordenboeken.write().unwrap() = Arc::new(w);
            }
        }
        loop {
            tracing::info!("Meshtastic {}: connecting to {}", self.cfg.name, self.cfg.source);
            let r = if self.cfg.source.trim() == "mqtt" {
                self.session_mqtt(&hub, &broker).await
            } else {
                match connect(&self.cfg.source).await {
                    Ok(link) => self.session(&hub, link).await,
                    Err(e) => Err(e),
                }
            };
            {
                let mut st = self.state.write().unwrap();
                st.connected = false;
                if let Err(e) = &r {
                    st.error = Some(format!("{e:#}"));
                }
            }
            if let Err(e) = r {
                tracing::warn!("Meshtastic {}: {e:#}", self.cfg.name);
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    }

    async fn session(&self, hub: &Hub, mut link: Link) -> anyhow::Result<()> {
        if link.serial {
            // de node wakker maken en in API-modus zetten
            link.tx.send(vec![START2; 32]).await?;
        }
        let config_id: u32 = rand::random::<u32>() | 1;
        link.tx.send(frame(&ToRadio { want_config_id: Some(config_id), ..Default::default() })).await?;
        let mut deframer = Deframer::default();
        let mut heartbeat = tokio::time::interval(Duration::from_secs(60));
        heartbeat.tick().await;
        let mut ready = false;
        let mut last_tx = Instant::now() - Duration::from_secs(3600);
        let gap = Duration::from_millis(self.cfg.min_gap_ms as u64);
        let mut silent_since = Instant::now();
        loop {
            // wanneer mag het volgende bericht de lucht in?
            let wait = gap.saturating_sub(last_tx.elapsed());
            let has_queue = ready && !self.queue.lock().unwrap().is_empty();
            tokio::select! {
                b = link.rx.recv() => {
                    let Some(b) = b else { anyhow::bail!("verbinding verbroken") };
                    deframer.push(&b);
                    while let Some(f) = deframer.next_frame() {
                        silent_since = Instant::now();
                        match FromRadio::decode(&f[..]) {
                            Ok(m) => {
                                if m.config_complete_id == Some(config_id) {
                                    ready = true;
                                    let n = self.nodes.read().unwrap().len();
                                    let my = self.state.read().unwrap().my_num.map(node_id).unwrap_or_default();
                                    tracing::info!("Meshtastic {}: connected to node {my}, {n} nodes known", self.cfg.name);
                                    let mut st = self.state.write().unwrap();
                                    st.connected = true;
                                    st.error = None;
                                }
                                if m.rebooted == Some(true) {
                                    anyhow::bail!("node herstart");
                                }
                                self.handle(hub, m);
                            }
                            Err(e) => tracing::debug!("Meshtastic {}: unreadable frame: {e}", self.cfg.name),
                        }
                    }
                }
                _ = heartbeat.tick() => {
                    link.tx.send(frame(&ToRadio { heartbeat: Some(Heartbeat {}), ..Default::default() })).await?;
                    if !ready && silent_since.elapsed() > Duration::from_secs(30) {
                        anyhow::bail!("node antwoordt niet (verkeerde poort, of draait er geen Meshtastic?)");
                    }
                }
                _ = self.queued.notified(), if !has_queue => {}
                _ = tokio::time::sleep(wait), if has_queue => {
                    let o = self.queue.lock().unwrap().pop_front();
                    if let Some(o) = o {
                        let p = MeshPacket {
                            to: BROADCAST,
                            channel: self.cfg.channel,
                            decoded: Some(o.data),
                            id: rand::random::<u32>() | 1,
                            hop_limit: self.cfg.hop_limit,
                            ..Default::default()
                        };
                        link.tx.send(frame(&ToRadio { packet: Some(p), ..Default::default() })).await?;
                        last_tx = Instant::now();
                        self.state.write().unwrap().sent += 1;
                    }
                }
            }
        }
    }

    /// Via de ingebouwde MQTT-broker: luisteren naar wat nodes uplinken, terugsturen als downlink.
    async fn session_mqtt(&self, hub: &Hub, broker: &crate::mqtt::Broker) -> anyhow::Result<()> {
        anyhow::ensure!(broker.enabled(), "source = \"mqtt\", maar de MQTT-broker staat uit (zet [mqtt] listen)");
        let key = mqttbron::sleutel(&self.cfg.psk)?;
        let hash = mqttbron::kanaal_hash(&self.cfg.mqtt_kanaal, &key);
        let my = mqttbron::eigen_num(&self.cfg.name);
        let gw = node_id(my);
        let root = self.cfg.mqtt_root.trim_matches('/').to_string();
        let filter = format!("{root}/2/e/{}/+", self.cfg.mqtt_kanaal);
        let uit = format!("{root}/2/e/{}/{gw}", self.cfg.mqtt_kanaal);
        let mut rx = broker.mesh_subscribe();
        self.nodes.write().unwrap().entry(my).or_default().user =
            Some(User { id: gw.clone(), long_name: format!("skirmtak {}", self.cfg.name), short_name: "PEW".into(), hw_model: 0 });
        {
            let mut st = self.state.write().unwrap();
            st.my_num = Some(my);
            st.connected = true;
            st.error = None;
        }
        tracing::info!("Meshtastic {}: via MQTT, listening on {filter} (channel hash {hash}), sending as {gw}", self.cfg.name);
        let gap = Duration::from_millis(self.cfg.min_gap_ms as u64);
        let mut last_tx = Instant::now() - Duration::from_secs(3600);
        let mut nodeinfo = tokio::time::interval(Duration::from_secs(1800));
        loop {
            let wait = gap.saturating_sub(last_tx.elapsed());
            let has_queue = !self.queue.lock().unwrap().is_empty();
            let mut zend: Option<Data> = None;
            tokio::select! {
                m = rx.recv() => match m {
                    Ok((topic, payload)) => {
                        if crate::mqtt::matches(&filter, &topic) && !topic.ends_with(&format!("/{gw}")) {
                            match mqttbron::uitpakken(&payload, &key, hash) {
                                Some(p) => self.handle(hub, FromRadio { packet: Some(p), ..Default::default() }),
                                None => tracing::debug!("Meshtastic {}: can't decode MQTT packet on {topic} (different channel/key?)", self.cfg.name),
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(k)) => {
                        crate::metrics::lagged("mesh_mqtt_in", k);
                        tracing::warn!("Meshtastic {}: missed {k} MQTT packets", self.cfg.name)
                    }
                    Err(_) => anyhow::bail!("MQTT-broker gestopt"),
                },
                _ = nodeinfo.tick() => {
                    // zodat de gateway in de Meshtastic-apps een naam heeft
                    let u = User { id: gw.clone(), long_name: format!("skirmtak {}", self.cfg.name), short_name: "PEW".into(), hw_model: 0 };
                    zend = Some(Data { portnum: port::NODEINFO, payload: u.encode_to_vec() });
                }
                _ = self.queued.notified(), if !has_queue => {}
                _ = tokio::time::sleep(wait), if has_queue => {
                    zend = self.queue.lock().unwrap().pop_front().map(|o| o.data);
                }
            }
            if let Some(d) = zend {
                let p = MeshPacket {
                    from: my,
                    to: BROADCAST,
                    channel: hash,
                    decoded: Some(d),
                    id: rand::random::<u32>() | 1,
                    hop_limit: self.cfg.hop_limit,
                    hop_start: self.cfg.hop_limit,
                    ..Default::default()
                };
                broker.publish_mesh(&uit, mqttbron::inpakken(p, &key, &self.cfg.mqtt_kanaal, &gw).into());
                last_tx = Instant::now();
                self.state.write().unwrap().sent += 1;
            }
        }
    }

    // ---------------- mesh → server ----------------

    fn handle(&self, hub: &Hub, m: FromRadio) {
        if let Some(i) = m.my_info {
            self.state.write().unwrap().my_num = Some(i.my_node_num);
        }
        if let Some(md) = m.metadata {
            if !md.firmware_version.is_empty() {
                tracing::info!("Meshtastic {}: firmware {}", self.cfg.name, md.firmware_version);
                self.state.write().unwrap().firmware = Some(md.firmware_version);
            }
        }
        if let Some(ni) = m.node_info {
            let stale = chrono::Duration::minutes(self.cfg.stale_min as i64);
            let heard = (ni.last_heard > 0).then(|| chrono::DateTime::from_timestamp(ni.last_heard as i64, 0)).flatten();
            let pos = ni.position.as_ref().and_then(latlon);
            let node = {
                let mut nodes = self.nodes.write().unwrap();
                let n = nodes.entry(ni.num).or_default();
                if ni.user.is_some() {
                    n.user = ni.user;
                }
                n.last_heard = heard.or(n.last_heard);
                n.snr = (ni.snr != 0.0).then_some(ni.snr).or(n.snr);
                n.hops = ni.hops_away.or(n.hops);
                n.battery = ni.device_metrics.and_then(|d| d.battery_level).or(n.battery);
                if let Some((la, lo)) = pos {
                    n.lat = Some(la);
                    n.lon = Some(lo);
                }
                n.clone()
            };
            // nodes met een recente positie meteen op de kaart
            let recent = heard.is_some_and(|t| chrono::Utc::now() - t < stale);
            if recent && pos.is_some() && Some(ni.num) != self.state.read().unwrap().my_num {
                self.publish_position(hub, ni.num, &node, None);
            }
        }
        let Some(p) = m.packet else { return };
        let Some(d) = p.decoded else { return }; // versleuteld voor een ander kanaal
        if Some(p.from) == self.state.read().unwrap().my_num {
            return;
        }
        if p.id != 0 {
            let mut g = self.gezien.lock().unwrap();
            if g.len() > 20_000 {
                g.retain(|_, t| t.elapsed() < Duration::from_secs(900));
            }
            if g.get(&(p.from, p.id)).is_some_and(|t| t.elapsed() < Duration::from_secs(900)) {
                return; // al via een andere node of gateway binnen
            }
            g.insert((p.from, p.id), Instant::now());
        }
        self.state.write().unwrap().received += 1;
        let node = {
            let mut nodes = self.nodes.write().unwrap();
            let n = nodes.entry(p.from).or_default();
            n.last_heard = Some(chrono::Utc::now());
            if p.rx_snr != 0.0 {
                n.snr = Some(p.rx_snr);
            }
            if p.hop_start >= p.hop_limit && p.hop_start > 0 {
                n.hops = Some(p.hop_start - p.hop_limit);
            }
            n.clone()
        };
        match d.portnum {
            port::NODEINFO => {
                if let Ok(u) = User::decode(&d.payload[..]) {
                    self.nodes.write().unwrap().entry(p.from).or_default().user = Some(u);
                }
            }
            port::TELEMETRY => {
                if let Some(b) = Telemetry::decode(&d.payload[..]).ok().and_then(|t| t.device_metrics).and_then(|m| m.battery_level) {
                    self.nodes.write().unwrap().entry(p.from).or_default().battery = Some(b);
                }
            }
            port::POSITION => {
                let Some((la, lo)) = Position::decode(&d.payload[..]).ok().as_ref().and_then(latlon) else { return };
                let node = {
                    let mut nodes = self.nodes.write().unwrap();
                    let n = nodes.entry(p.from).or_default();
                    n.lat = Some(la);
                    n.lon = Some(lo);
                    n.clone()
                };
                // telefoons met de ATAK-plugin sturen hun positie al als TAKPacket
                if node.atak.is_none() {
                    let pos = Position::decode(&d.payload[..]).ok();
                    self.publish_position(hub, p.from, &node, pos.as_ref());
                }
            }
            port::TEXT_MESSAGE => {
                let text = String::from_utf8_lossy(&d.payload).to_string();
                let (cs, _) = node.atak.clone().map(|a| (a.1, String::new())).unwrap_or_else(|| self.callsign(p.from, &node));
                let uid = node.atak.as_ref().map(|a| a.0.clone()).unwrap_or_else(|| format!("MESH-{}", node_id(p.from)));
                let text = if p.to != BROADCAST { vertaalf(self.en, "[privé aan gateway] {}", &[&text]) } else { text };
                // "callsign: tekst" van de server zelf (chat_as_text) of al als TAK-chat binnen: niet nog eens
                if !self.nieuw_bericht(&chat_sleutel(&uid, &text)) {
                    self.dubbel();
                    return;
                }
                tracing::info!("Meshtastic {}: text from {cs}: {text}", self.cfg.name);
                self.publish(hub, cot::chat(&uid, &cs, "All Chat Rooms", "All Chat Rooms", &text));
            }
            port::ATAK_PLUGIN => match TakPacket::decode(&d.payload[..]) {
                Ok(t) => self.handle_tak(hub, p.from, t),
                Err(e) => tracing::debug!("Meshtastic {}: unreadable TAKPacket: {e}", self.cfg.name),
            },
            port::ATAK_PLUGIN_V2 => {
                let w = self.woordenboeken.read().unwrap().clone();
                match w.uitpakken(&d.payload) {
                    Ok(t) => self.handle_tak_v2(hub, p.from, t),
                    Err(e) => tracing::debug!("Meshtastic {}: TAKPacketV2 from {}: {e}", self.cfg.name, node_id(p.from)),
                }
            }
            _ => {}
        }
    }

    fn handle_tak(&self, hub: &Hub, from: u32, t: TakPacket) {
        if t.is_compressed {
            tracing::debug!("Meshtastic {}: skipped compressed TAKPacket (old firmware?)", self.cfg.name);
            return;
        }
        let Some(c) = t.contact else { return };
        let uid = if c.device_callsign.is_empty() { format!("MESH-{}", node_id(from)) } else { c.device_callsign.clone() };
        let cs = if c.callsign.is_empty() { uid.clone() } else { c.callsign.clone() };
        {
            let mut nodes = self.nodes.write().unwrap();
            let n = nodes.entry(from).or_default();
            n.atak = Some((uid.clone(), cs.clone()));
            n.tak = Some("v1");
        }
        self.sporen.lock().unwrap().mesh.insert(uid.clone(), Instant::now());
        if let Some(pli) = t.pli {
            let (la, lo) = (pli.latitude_i as f64 * 1e-7, pli.longitude_i as f64 * 1e-7);
            if la == 0.0 && lo == 0.0 {
                return;
            }
            {
                let mut nodes = self.nodes.write().unwrap();
                let n = nodes.entry(from).or_default();
                n.lat = Some(la);
                n.lon = Some(lo);
                if let Some(s) = &t.status {
                    n.battery = Some(s.battery);
                }
            }
            let team = t.group.as_ref().and_then(|g| team_name(g.team)).unwrap_or(&self.cfg.team).to_string();
            let role = t.group.as_ref().and_then(|g| role_name(g.role)).unwrap_or(&self.cfg.role).to_string();
            let status = t.status.map(|s| format!(r#"<status battery="{}"/>"#, s.battery)).unwrap_or_default();
            let d = format!(
                r#"<contact callsign="{cs}"/><__group name="{team}" role="{role}"/><uid Droid="{cs}"/><takv platform="ATAK via Meshtastic" device="{id}" os="" version=""/><track course="{course}" speed="{speed}"/>{status}<remarks>via Meshtastic {id}</remarks>"#,
                cs = esc(&cs),
                team = esc(&team),
                role = esc(&role),
                id = node_id(from),
                course = pli.course,
                speed = pli.speed,
            );
            let stale = self.cfg.stale_min as i64 * 60;
            let mut xml = cot::event(&uid, "a-f-G-U-C", "m-g", la, lo, stale, &d);
            xml = xml.replacen(r#"hae="0""#, &format!(r#"hae="{}""#, pli.altitude), 1);
            if self.server_vers(&uid) {
                self.state.write().unwrap().dubbel += 1;
            } else {
                self.publish(hub, xml);
            }
        }
        if let Some(chat) = t.chat {
            if !self.nieuw_bericht(&chat_sleutel(&uid, &chat.message)) {
                self.dubbel();
                return;
            }
            let to = chat.to.filter(|t| !t.is_empty() && t != "All Chat Rooms");
            tracing::info!("Meshtastic {}: ATAK chat from {cs}: {}", self.cfg.name, chat.message);
            let xml = match (&to, &chat.to_callsign) {
                (Some(to_uid), Some(to_cs)) => cot::with_dest(&cot::chat(&uid, &cs, to_cs, to_uid, &chat.message), to_cs),
                _ => cot::chat(&uid, &cs, "All Chat Rooms", "All Chat Rooms", &chat.message),
            };
            self.publish(hub, xml);
        }
    }

    /// TAKPacketV2 (Meshtastic-app 2.8, lokale TAK-server; of TAK-tracker-firmware).
    fn handle_tak_v2(&self, hub: &Hub, from: u32, t: takv2::TakPacketV2) {
        let fallback = format!("MESH-{}", node_id(from));
        self.sporen.lock().unwrap().v2_gehoord = Some(Instant::now());
        let via = format!("Meshtastic {}", node_id(from));
        let Some((xml, soort)) = takv2::naar_cot(&t, &fallback, &self.cfg.team, &self.cfg.role, &via) else {
            tracing::debug!("Meshtastic {}: TAKPacketV2 {} from {} not converted", self.cfg.name, takv2::cot_type(&t), node_id(from));
            return;
        };
        let Some(ev) = Event::parse(&xml) else { return };
        match soort {
            takv2::Soort::Positie => {
                let cs = ev.callsign.clone().unwrap_or_else(|| ev.uid.clone());
                {
                    let mut nodes = self.nodes.write().unwrap();
                    let n = nodes.entry(from).or_default();
                    n.atak = Some((ev.uid.clone(), cs));
                    n.tak = Some("v2");
                    n.lat = Some(ev.lat);
                    n.lon = Some(ev.lon);
                    if t.battery > 0 {
                        n.battery = Some(t.battery);
                    }
                }
                self.sporen.lock().unwrap().mesh.insert(ev.uid.clone(), Instant::now());
                if self.server_vers(&ev.uid) {
                    self.state.write().unwrap().dubbel += 1;
                    return;
                }
            }
            takv2::Soort::Chat => {
                let afzender = ev.links.first().cloned().unwrap_or_default();
                self.sporen.lock().unwrap().mesh.insert(afzender.clone(), Instant::now());
                // zelfde bericht (uid) of zelfde tekst al via de server of als tekstbericht binnen?
                let tekst_nieuw = self.nieuw_bericht(&chat_sleutel(&afzender, &ev.remarks));
                if !self.nieuw_bericht(&ev.uid) || !tekst_nieuw {
                    self.dubbel();
                    return;
                }
                tracing::info!("Meshtastic {}: TAK chat (V2) from {}: {}", self.cfg.name, ev.chat.as_ref().map(|c| c.sender.as_str()).unwrap_or("?"), ev.remarks);
            }
            takv2::Soort::Nood => {
                if !self.nieuw_bericht(&ev.uid) {
                    self.dubbel();
                    return;
                }
                tracing::warn!("Meshtastic {}: emergency alert via LoRa from {}", self.cfg.name, ev.callsign.as_deref().unwrap_or("?"));
            }
            takv2::Soort::Marker | takv2::Soort::Anders => {
                if self.server_vers(&ev.uid) {
                    self.state.write().unwrap().dubbel += 1;
                    return;
                }
            }
        }
        self.publish(hub, xml);
    }

    /// Is deze uid kort geleden via de server (5G/wifi) binnengekomen? Dan is de LoRa-kopie overbodig.
    fn server_vers(&self, uid: &str) -> bool {
        Sporen::recent(&self.sporen.lock().unwrap().server, uid, self.cfg.dubbel_s as u64)
    }

    /// Eerste keer dat dit bericht langskomt? (onthoudt het)
    fn nieuw_bericht(&self, sleutel: &str) -> bool {
        let mut s = self.sporen.lock().unwrap();
        s.opruimen();
        if s.berichten.contains_key(sleutel) {
            return false;
        }
        s.berichten.insert(sleutel.to_string(), Instant::now());
        true
    }

    /// Dubbel binnengekomen bericht tellen.
    fn dubbel(&self) {
        self.state.write().unwrap().dubbel += 1;
    }

    fn publish_position(&self, hub: &Hub, num: u32, n: &Node, pos: Option<&Position>) {
        let (Some(la), Some(lo)) = (n.lat, n.lon) else { return };
        let (cs, team) = self.callsign(num, n);
        let id = node_id(num);
        let track = pos
            .and_then(|p| p.ground_speed.map(|s| (s, p.ground_track.unwrap_or(0))))
            .map(|(s, t)| format!(r#"<track course="{:.0}" speed="{s}"/>"#, t as f64 * 1e-5))
            .unwrap_or_default();
        let status = n.battery.map(|b| format!(r#"<status battery="{b}"/>"#)).unwrap_or_default();
        let snr = n.snr.map(|s| format!(", SNR {s:.1} dB")).unwrap_or_default();
        let hw = n.user.as_ref().map(|u| u.hw_model.to_string()).unwrap_or_default();
        let d = format!(
            r#"<contact callsign="{cs}"/><__group name="{team}" role="{role}"/><uid Droid="{cs}"/><takv platform="Meshtastic" device="hw {hw}" os="" version=""/>{track}{status}<remarks>Meshtastic {id}{snr}</remarks>"#,
            cs = esc(&cs),
            team = esc(&team),
            role = esc(&self.cfg.role),
        );
        let mut xml = cot::event(&format!("MESH-{id}"), "a-f-G-U-C", "m-g", la, lo, self.cfg.stale_min as i64 * 60, &d);
        if let Some(alt) = pos.and_then(|p| p.altitude) {
            xml = xml.replacen(r#"hae="0""#, &format!(r#"hae="{alt}""#), 1);
        }
        self.publish(hub, xml);
    }

    fn publish(&self, hub: &Hub, xml: String) {
        let Some(event) = Event::parse(&xml) else {
            tracing::error!("Meshtastic: generated CoT is invalid: {xml}");
            return;
        };
        hub.publish(Envelope { from: None, sender: Some(self.sender()), groups: effective_groups(&self.cfg.groups), event, xml: xml.into() });
    }

    // ---------------- server → mesh ----------------

    async fn forward(self: Arc<Self>, hub: Arc<Hub>) {
        let mut rx = hub.subscribe();
        loop {
            let env = match rx.recv().await {
                Ok(e) => e,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(k)) => {
                    crate::metrics::lagged("mesh_forward", k);
                    continue;
                }
                Err(_) => return,
            };
            self.consider(&env);
        }
    }

    /// Bepaalt of (en hoe) een CoT-bericht van de server het mesh in gaat.
    fn consider(&self, env: &Envelope) {
        if env.sender.as_deref().is_some_and(|s| s.starts_with("mesh:")) {
            return; // komt zelf uit een mesh: niet terugsturen (geen lussen)
        }
        let e = &env.event;
        if e.is_ping() {
            return;
        }
        // bijhouden wat via de server binnenkwam (dubbel pad 5G + LoRa)
        let afzender = e.links.first().cloned().unwrap_or_else(|| e.uid.clone());
        let op_lora = {
            let mut sp = self.sporen.lock().unwrap();
            sp.opruimen();
            sp.server.insert(e.uid.clone(), Instant::now());
            if e.chat.is_some() || e.emergency.is_some() {
                sp.berichten.insert(e.uid.clone(), Instant::now());
            }
            if e.chat.is_some() {
                sp.berichten.insert(chat_sleutel(&afzender, &e.remarks), Instant::now());
                if let Some(c) = &e.chat {
                    // "callsign: tekst" zoals chat_as_text het uitzendt, niet terug als nieuw bericht
                    let cs = if c.sender.is_empty() { e.callsign.clone().unwrap_or_default() } else { c.sender.clone() };
                    sp.berichten.insert(chat_sleutel(&format!("MESH-{cs}"), &format!("{cs}: {}", e.remarks.trim())), Instant::now());
                }
            }
            // stuurt deze speler zelf ook via LoRa (Meshtastic-app)? Dan staat het bericht al op het mesh.
            Sporen::recent(&sp.mesh, &afzender, 600)
        };
        let groups = effective_groups(&self.cfg.groups);
        if !shares(&env.groups, &groups) {
            return;
        }
        let formaat = self.formaat();
        let (v1, v2) = (formaat != "v2", formaat != "v1");
        let private = e.dests.iter().any(|d| !matches!(d, cot::Dest::Mission(_)));
        if let Some(c) = &e.chat {
            let text = e.remarks.trim();
            if text.is_empty() {
                return;
            }
            let cs = if c.sender.is_empty() { e.callsign.clone().unwrap_or_else(|| "?".into()) } else { c.sender.clone() };
            if private {
                if self.cfg.prive_to_mesh {
                    self.prive_naar_mesh(e, &cs, &afzender, text, v1, v2);
                }
                return;
            }
            if !self.cfg.chat_to_mesh {
                return;
            }
            if op_lora {
                self.state.write().unwrap().bespaard += 1;
                return;
            }
            if v2 {
                if let Some(b) = takv2::chat(e, text, None) {
                    self.enqueue(Out { prio: true, key: None, data: Data { portnum: port::ATAK_PLUGIN_V2, payload: b } });
                }
            }
            if v1 {
                let t = TakPacket {
                    contact: Some(Contact { callsign: cs.clone(), device_callsign: afzender.clone() }),
                    chat: Some(GeoChat { message: clip(text, 180), to: None, to_callsign: None }),
                    ..Default::default()
                };
                self.enqueue(Out { prio: true, key: None, data: Data { portnum: port::ATAK_PLUGIN, payload: t.encode_to_vec() } });
            }
            if self.cfg.chat_as_text {
                self.send_text(&format!("{cs}: {text}"));
            }
            return;
        }
        if let Some((kind, cancel)) = &e.emergency {
            if !self.cfg.chat_to_mesh || private {
                return;
            }
            if op_lora {
                self.state.write().unwrap().bespaard += 1;
                return;
            }
            if v2 {
                if let Some(b) = takv2::nood(e) {
                    self.enqueue(Out { prio: true, key: None, data: Data { portnum: port::ATAK_PLUGIN_V2, payload: b } });
                }
            }
            let cs = e.callsign.clone().unwrap_or_default();
            let cs = cs.trim_end_matches("-Alert");
            let text = if *cancel { vertaalf(self.en, "✓ opgeheven: {}", &[&cs]) } else { format!("⚠ {kind}: {cs} {}", e.remarks.trim()) };
            self.send_text(text.trim());
            return;
        }
        if self.cfg.positions_to_mesh_s > 0 && e.is_sa() && !private && e.how != "m-g-mesh" {
            if op_lora {
                return; // staat zelf al op LoRa
            }
            let every = Duration::from_secs(self.cfg.positions_to_mesh_s as u64);
            {
                let mut last = self.pli_sent.lock().unwrap();
                if last.get(&e.uid).is_some_and(|t| t.elapsed() < every) {
                    return;
                }
                last.insert(e.uid.clone(), Instant::now());
            }
            if v2 {
                if let Some(b) = takv2::positie(e) {
                    self.enqueue(Out { prio: false, key: Some(format!("2:{}", e.uid)), data: Data { portnum: port::ATAK_PLUGIN_V2, payload: b } });
                }
            }
            if v1 {
                let (team, role) = e.group.clone().unwrap_or_default();
                let t = TakPacket {
                    contact: Some(Contact { callsign: e.callsign.clone().unwrap_or_default(), device_callsign: e.uid.clone() }),
                    group: Some(Group { role: role_num(&role), team: team_num(&team) }),
                    pli: Some(Pli {
                        latitude_i: (e.lat * 1e7) as i32,
                        longitude_i: (e.lon * 1e7) as i32,
                        altitude: e.hae as i32,
                        speed: e.speed.unwrap_or(0.0).max(0.0) as u32,
                        course: e.course.unwrap_or(0.0).max(0.0) as u32,
                    }),
                    ..Default::default()
                };
                self.enqueue(Out { prio: false, key: Some(format!("1:{}", e.uid)), data: Data { portnum: port::ATAK_PLUGIN, payload: t.encode_to_vec() } });
            }
        }
    }

    /// Privéchat naar wie alleen via LoRa bereikbaar is (op het mesh gehoord, niet recent via de server).
    fn prive_naar_mesh(&self, e: &Event, cs: &str, afzender: &str, text: &str, v1: bool, v2: bool) {
        let ontvangers: Vec<(String, String)> = {
            let nodes = self.nodes.read().unwrap();
            let sp = self.sporen.lock().unwrap();
            e.dests
                .iter()
                .filter_map(|d| {
                    let (uid, naam) = match d {
                        cot::Dest::Uid(u) => nodes.values().filter_map(|n| n.atak.clone()).find(|a| &a.0 == u)?,
                        cot::Dest::Callsign(c) => nodes.values().filter_map(|n| n.atak.clone()).find(|a| a.1.eq_ignore_ascii_case(c))?,
                        cot::Dest::Mission(_) => return None,
                    };
                    let alleen_lora = Sporen::recent(&sp.mesh, &uid, 1800) && !Sporen::recent(&sp.server, &uid, self.cfg.dubbel_s as u64);
                    alleen_lora.then_some((uid, naam))
                })
                .collect()
        };
        for (uid, naam) in ontvangers {
            tracing::info!("Meshtastic {}: direct message from {cs} to {naam} via LoRa", self.cfg.name);
            if v2 {
                if let Some(b) = takv2::chat(e, text, Some(&uid)) {
                    self.enqueue(Out { prio: true, key: None, data: Data { portnum: port::ATAK_PLUGIN_V2, payload: b } });
                }
            }
            if v1 {
                let t = TakPacket {
                    contact: Some(Contact { callsign: cs.to_string(), device_callsign: afzender.to_string() }),
                    chat: Some(GeoChat { message: clip(text, 160), to: Some(uid.clone()), to_callsign: Some(naam.clone()) }),
                    ..Default::default()
                };
                self.enqueue(Out { prio: true, key: None, data: Data { portnum: port::ATAK_PLUGIN, payload: t.encode_to_vec() } });
            }
        }
    }
}

fn latlon(p: &Position) -> Option<(f64, f64)> {
    let (la, lo) = (p.latitude_i? as f64 * 1e-7, p.longitude_i? as f64 * 1e-7);
    (la != 0.0 || lo != 0.0).then_some((la, lo))
}

/// Teamkleur in het Nederlands of Engels → ATAK-kleur.
pub fn kleur(s: &str) -> String {
    let k = match s.trim().to_lowercase().as_str() {
        "blauw" => "Blue",
        "donkerblauw" => "Dark Blue",
        "rood" => "Red",
        "groen" => "Green",
        "donkergroen" => "Dark Green",
        "geel" => "Yellow",
        "oranje" => "Orange",
        "paars" => "Purple",
        "wit" => "White",
        "bruin" => "Brown",
        "cyaan" => "Cyan",
        "kastanje" => "Maroon",
        _ => return TEAMS.iter().find(|t| t.eq_ignore_ascii_case(s.trim())).map(|t| t.to_string()).unwrap_or_else(|| "Cyan".into()),
    };
    k.to_string()
}

/// Inkorten op hele tekens (Meshtastic-berichten zijn maximaal ~230 bytes).
fn clip(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &s[..end])
}

// ---------------- transport ----------------

pub struct Link {
    rx: mpsc::Receiver<Vec<u8>>,
    tx: mpsc::Sender<Vec<u8>>,
    serial: bool,
}

async fn connect(source: &str) -> anyhow::Result<Link> {
    if let Some(addr) = source.strip_prefix("tcp://") {
        let addr = if addr.contains(':') { addr.to_string() } else { format!("{addr}:4403") };
        let s = tokio::time::timeout(Duration::from_secs(10), tokio::net::TcpStream::connect(&addr)).await??;
        s.set_nodelay(true)?;
        let (mut r, mut w) = s.into_split();
        let (in_tx, in_rx) = mpsc::channel(64);
        let (out_tx, mut out_rx) = mpsc::channel::<Vec<u8>>(64);
        tokio::spawn(async move {
            use tokio::io::AsyncReadExt;
            let mut buf = vec![0u8; 2048];
            while let Ok(n) = r.read(&mut buf).await {
                if n == 0 || in_tx.send(buf[..n].to_vec()).await.is_err() {
                    break;
                }
            }
        });
        tokio::spawn(async move {
            use tokio::io::AsyncWriteExt;
            while let Some(b) = out_rx.recv().await {
                if w.write_all(&b).await.is_err() {
                    break;
                }
            }
        });
        return Ok(Link { rx: in_rx, tx: out_tx, serial: false });
    }
    if let Some(path) = source.strip_prefix("serial:") {
        let path = path.to_string();
        let port = tokio::task::spawn_blocking(move || serialport::new(&path, 115_200).timeout(Duration::from_millis(200)).open()).await??;
        let mut reader = port.try_clone()?;
        let mut writer = port;
        let (in_tx, in_rx) = mpsc::channel(64);
        let (out_tx, mut out_rx) = mpsc::channel::<Vec<u8>>(64);
        std::thread::Builder::new().name("mesh-lezen".into()).spawn(move || {
            let mut buf = vec![0u8; 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        if in_tx.blocking_send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::TimedOut => {
                        if in_tx.is_closed() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        })?;
        std::thread::Builder::new().name("mesh-schrijven".into()).spawn(move || {
            while let Some(b) = out_rx.blocking_recv() {
                if writer.write_all(&b).and_then(|_| writer.flush()).is_err() {
                    break;
                }
            }
        })?;
        return Ok(Link { rx: in_rx, tx: out_tx, serial: true });
    }
    anyhow::bail!("unknown source {source:?} (serial:/dev/ttyACM0 or tcp://host:4403)")
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn pakket(from: u32, portnum: i32, payload: Vec<u8>) -> FromRadio {
        FromRadio {
            packet: Some(MeshPacket { from, to: BROADCAST, decoded: Some(Data { portnum, payload }), rx_snr: 6.5, hop_start: 3, hop_limit: 2, ..Default::default() }),
            ..Default::default()
        }
    }

    /// Nagebootste node op TCP: config-uitwisseling, een tracker (T1000-E) met positie, een telefoon met
    /// de ATAK-plugin, en daarna kijken of chat van de server als TAKPacket + tekst bij de node aankomt.
    #[tokio::test]
    async fn gateway_met_nagebootste_node() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = l.local_addr().unwrap();
        let hub = Hub::new(crate::db::Db::memory(), None, true);
        let mut cfg = Meshtastic { source: format!("tcp://{addr}"), min_gap_ms: 50, woordenboek_url: String::new(), ..Default::default() };
        cfg.names.insert("!00000022".into(), "viper, Blauw".into());
        let mesh = Mesh::new(&[cfg], &std::env::temp_dir(), false);
        mesh.spawn(hub.clone(), crate::mqtt::Broker::new(&Default::default()));

        let (mut s, _) = l.accept().await.unwrap();
        // want_config_id lezen
        let mut d = Deframer::default();
        let mut buf = [0u8; 512];
        let want = loop {
            let n = s.read(&mut buf).await.unwrap();
            d.push(&buf[..n]);
            if let Some(f) = d.next_frame() {
                break ToRadio::decode(&f[..]).unwrap().want_config_id.unwrap();
            }
        };
        let now = chrono::Utc::now().timestamp() as u32;
        let mut out = vec![];
        out.extend(from_frame(&FromRadio { my_info: Some(MyNodeInfo { my_node_num: 0x11 }), ..Default::default() }));
        out.extend(from_frame(&FromRadio {
            node_info: Some(NodeInfo {
                num: 0x22,
                user: Some(User { id: "!00000022".into(), long_name: "T1000 viper".into(), short_name: "VIP".into(), hw_model: 71 }),
                position: Some(Position { latitude_i: Some(525290500), longitude_i: Some(55287000), ..Default::default() }),
                last_heard: now,
                ..Default::default()
            }),
            ..Default::default()
        }));
        out.extend(from_frame(&FromRadio { config_complete_id: Some(want), ..Default::default() }));
        out.extend(b"INFO | debugtekst tussendoor\r\n");
        // telefoon met ATAK-plugin
        let tak = TakPacket {
            contact: Some(Contact { callsign: "hawk".into(), device_callsign: "ANDROID-hawk".into() }),
            group: Some(Group { role: 5, team: 9 }),
            status: Some(Status { battery: 77 }),
            pli: Some(Pli { latitude_i: 525300000, longitude_i: 55290000, altitude: 3, speed: 1, course: 90 }),
            ..Default::default()
        };
        out.extend(from_frame(&pakket(0x33, port::ATAK_PLUGIN, tak.encode_to_vec())));
        out.extend(from_frame(&pakket(0x22, port::TEXT_MESSAGE, b"contact bij de bunker".to_vec())));
        s.write_all(&out).await.unwrap();

        // even wachten tot alles verwerkt is
        for _ in 0..50 {
            if mesh.status()[0].connected && hub.snapshot(&["*".into()]).len() >= 2 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let snap = hub.snapshot(&["*".into()]);
        let viper = snap.iter().find(|c| c.uid == "MESH-!00000022").expect("tracker on the map");
        assert_eq!(viper.callsign.as_deref(), Some("viper"));
        assert_eq!(viper.team.as_deref(), Some("Blue"));
        assert!((viper.lat - 52.52905).abs() < 1e-6);
        let hawk = snap.iter().find(|c| c.uid == "ANDROID-hawk").expect("ATAK plugin player on the map");
        assert_eq!(hawk.team.as_deref(), Some("Blue"));
        assert_eq!(hawk.role.as_deref(), Some("Medic"));
        let st = &mesh.status()[0];
        assert_eq!(st.my_node.as_deref(), Some("!00000011"));
        assert!(st.nodes.iter().any(|n| n.id == "!00000033" && n.atak && n.battery == Some(77)));

        // chat van de commandopost → mesh
        let xml = cot::chat("SKIRMTAK-HQ", "HQ", "All Chat Rooms", "All Chat Rooms", "Iedereen terug naar de basis");
        let ev = Event::parse(&xml).unwrap();
        hub.publish(Envelope { from: None, sender: Some("patrick".into()), groups: vec!["*".into()], event: ev, xml: xml.into() });
        let mut ports = vec![];
        let mut d = Deframer::default();
        let t0 = Instant::now();
        while ports.len() < 2 && t0.elapsed() < Duration::from_secs(5) {
            let n = tokio::time::timeout(Duration::from_secs(2), s.read(&mut buf)).await.unwrap().unwrap();
            d.push(&buf[..n]);
            while let Some(f) = d.next_frame() {
                let m = ToRadio::decode(&f[..]).unwrap();
                if let Some(p) = m.packet {
                    let data = p.decoded.unwrap();
                    assert_eq!(p.to, BROADCAST);
                    if data.portnum == port::ATAK_PLUGIN {
                        let t = TakPacket::decode(&data.payload[..]).unwrap();
                        assert_eq!(t.chat.unwrap().message, "Iedereen terug naar de basis");
                        assert_eq!(t.contact.unwrap().callsign, "HQ");
                    } else {
                        assert_eq!(String::from_utf8(data.payload).unwrap(), "HQ: Iedereen terug naar de basis");
                    }
                    ports.push(data.portnum);
                }
            }
        }
        assert_eq!(ports, vec![port::ATAK_PLUGIN, port::TEXT_MESSAGE]);

        // wat uit het mesh kwam, gaat niet terug het mesh in
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(mesh.status()[0].queued, 0);
    }

    fn v2_pakket(from: u32, t: &takv2::TakPacketV2) -> FromRadio {
        let mut b = vec![0xFF];
        b.extend(t.encode_to_vec());
        pakket(from, port::ATAK_PLUGIN_V2, b)
    }

    fn van_server(hub: &Hub, g: &Gateway, xml: &str) {
        let ev = Event::parse(xml).unwrap();
        let env = Envelope { from: Some(7), sender: Some("viper".into()), groups: vec!["*".into()], event: ev, xml: xml.to_string().into() };
        g.consider(&env);
        hub.publish(env);
    }

    fn wachtrij(g: &Gateway) -> Vec<(i32, Vec<u8>)> {
        g.queue.lock().unwrap().drain(..).map(|o| (o.data.portnum, o.data.payload)).collect()
    }

    /// Speler met 5G én LoRa (ATAK aan skirmtak én aan de lokale TAK-server van de Meshtastic-app).
    #[test]
    fn dubbel_pad_5g_en_lora() {
        let hub = Hub::new(crate::db::Db::memory(), None, true);
        let cfg = Meshtastic { woordenboek_url: String::new(), chat_as_text: false, ..Default::default() };
        let g = Gateway::new(cfg, std::env::temp_dir());
        // firmware 2.8 → V2
        g.handle(&hub, FromRadio { metadata: Some(DeviceMetadata { firmware_version: "2.8.1.abcdef".into() }), ..Default::default() });
        assert_eq!(g.formaat(), "v2");

        let pli = |lat: f64| takv2::TakPacketV2 {
            cot_type_id: 1, how: 2, callsign: "viper".into(), team: 9, role: 1,
            latitude_i: (lat * 1e7) as i32, longitude_i: 55_000_000, uid: "ANDROID-viper".into(), device_callsign: "ANDROID-viper".into(), stale_seconds: 120,
            ..Default::default()
        };
        let sa = |lat: f64| format!(r#"<event version="2.0" uid="ANDROID-viper" type="a-f-G-U-C" how="m-g" time="2026-12-20T10:00:00Z" start="2026-12-20T10:00:00Z" stale="2099-12-20T10:06:00Z"><point lat="{lat}" lon="5.5" hae="3" ce="5" le="9"/><detail><contact callsign="viper"/><__group name="Blue" role="Team Member"/></detail></event>"#);

        // 1. positie via 5G, daarna dezelfde via LoRa: LoRa-kopie valt weg
        van_server(&hub, &g, &sa(52.0));
        g.handle(&hub, v2_pakket(0x44, &pli(52.1)));
        let lat = |hub: &Hub| hub.snapshot(&["*".into()]).iter().find(|c| c.uid == "ANDROID-viper").map(|c| c.lat);
        assert_eq!(lat(&hub), Some(52.0), "server-kopie blijft staan");
        assert_eq!(g.status().dubbel, 1);
        let st = g.status();
        let n = st.nodes.iter().find(|n| n.id == "!00000044").unwrap();
        assert!(n.ook_server && n.atak && n.tak.as_deref() == Some("v2"));

        // 2. 5G valt weg (server-kopie ouder dan dubbel_s): LoRa neemt het over
        g.sporen.lock().unwrap().server.insert("ANDROID-viper".into(), Instant::now() - Duration::from_secs(200));
        g.handle(&hub, v2_pakket(0x44, &pli(52.2)));
        assert!((lat(&hub).unwrap() - 52.2).abs() < 1e-6, "LoRa neemt het over");

        // 3. chat van viper via 5G: zijn eigen telefoon zet hem al op LoRa → niet nog eens uitzenden
        let chat = cot::chat_met_id("ANDROID-viper", "viper", "All Chat Rooms", "All Chat Rooms", "contact noord", "m1");
        van_server(&hub, &g, &chat);
        assert!(wachtrij(&g).is_empty());
        assert_eq!(g.status().bespaard, 1);
        // ... en de LoRa-kopie (zelfde bericht-uid) komt niet dubbel in de chat
        let ev = Event::parse(&chat).unwrap();
        let v2chat = takv2::TakPacketV2 { cot_type_id: 25, how: 3, uid: ev.uid.clone(), chat: Some(takv2::GeoChatV2 { message: "contact noord".into(), to_callsign: Some("viper".into()), ..Default::default() }), ..Default::default() };
        let voor = g.status().dubbel;
        g.handle(&hub, v2_pakket(0x44, &v2chat));
        assert_eq!(g.status().dubbel, voor + 1);

        // 4. chat van HQ (alleen 5G) → wel naar het mesh, als V2 met dezelfde bericht-uid
        let hq = cot::chat_met_id("SKIRMTAK-HQ", "HQ", "All Chat Rooms", "All Chat Rooms", "terug naar de basis", "m2");
        van_server(&hub, &g, &hq);
        let q = wachtrij(&g);
        assert_eq!(q.len(), 1);
        assert_eq!(q[0].0, port::ATAK_PLUGIN_V2);
        let t = takv2::Woordenboeken::leeg().uitpakken(&q[0].1).unwrap();
        assert_eq!(t.uid, Event::parse(&hq).unwrap().uid);

        // 5. privé van HQ naar hawk, die alleen via LoRa bereikbaar is → V2-privébericht met to = uid
        g.handle(&hub, v2_pakket(0x55, &takv2::TakPacketV2 { uid: "ANDROID-hawk".into(), callsign: "hawk".into(), latitude_i: 520_000_000, longitude_i: 55_000_000, cot_type_id: 1, ..Default::default() }));
        let prive = cot::with_dest(&cot::chat("SKIRMTAK-HQ", "HQ", "hawk", "ANDROID-hawk", "kom naar punt B"), "hawk");
        van_server(&hub, &g, &prive);
        let q = wachtrij(&g);
        assert_eq!(q.len(), 1, "privé naar LoRa-speler");
        let t = takv2::Woordenboeken::leeg().uitpakken(&q[0].1).unwrap();
        assert_eq!(t.chat.unwrap().to.as_deref(), Some("ANDROID-hawk"));
        // privé naar viper (ook 5G, net nog gezien) gaat niet over LoRa
        g.sporen.lock().unwrap().server.insert("ANDROID-viper".into(), Instant::now());
        van_server(&hub, &g, &cot::with_dest(&cot::chat("SKIRMTAK-HQ", "HQ", "viper", "ANDROID-viper", "alles goed?"), "viper"));
        assert!(wachtrij(&g).is_empty());

        // 6. chat van een speler die alleen op LoRa zit → op de server, één keer
        let lchat = takv2::TakPacketV2 { cot_type_id: 25, how: 3, uid: "GeoChat.ANDROID-hawk.All Chat Rooms.x9".into(), chat: Some(takv2::GeoChatV2 { message: "ik zie ze".into(), to_callsign: Some("hawk".into()), ..Default::default() }), ..Default::default() };
        let mut rx = hub.subscribe();
        g.handle(&hub, v2_pakket(0x55, &lchat));
        g.handle(&hub, v2_pakket(0x55, &lchat)); // herhaald door een andere node
        let mut n = 0;
        while let Ok(e) = rx.try_recv() {
            if e.event.chat.is_some() {
                n += 1;
                assert_eq!(e.event.chat.as_ref().unwrap().sender, "hawk");
            }
        }
        assert_eq!(n, 1);
    }

    /// Node (of Meshtastic-app als MQTT-proxy) uplinkt via de ingebouwde broker; skirmtak stuurt terug.
    #[tokio::test]
    async fn via_mqtt() {
        let hub = Hub::new(crate::db::Db::memory(), None, true);
        let broker = crate::mqtt::Broker::new(&skirmtak_api::Mqtt { listen: "127.0.0.1:0".into(), ..Default::default() });
        let mut downlink = broker.test_abonnee("msh/#", crate::mqtt::Role::Mesh);
        let cfg = Meshtastic { source: "mqtt".into(), min_gap_ms: 10, woordenboek_url: String::new(), tak_formaat: "v2".into(), chat_as_text: false, ..Default::default() };
        let mesh = Mesh::new(&[cfg], &std::env::temp_dir(), false);
        mesh.spawn(hub.clone(), broker.clone());
        let g = mesh.gateways[0].clone();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(g.status().connected);
        // nodeinfo van de gateway zelf komt als eerste langs
        let eerste = tokio::time::timeout(Duration::from_secs(2), downlink.recv()).await.unwrap().unwrap();
        assert!(!eerste.is_empty());

        // een speler (Meshtastic-app 2.8 met lokale TAK-server) uplinkt zijn positie, versleuteld met LongFast
        let key = mqttbron::sleutel("AQ==").unwrap();
        let hash = mqttbron::kanaal_hash("LongFast", &key);
        let t = takv2::TakPacketV2 { cot_type_id: 1, callsign: "hawk".into(), uid: "ANDROID-hawk".into(), latitude_i: 521_000_000, longitude_i: 55_000_000, team: 9, ..Default::default() };
        let mut b = vec![0xFF];
        b.extend(t.encode_to_vec());
        let p = MeshPacket { from: 0x0a0b0c0d, to: BROADCAST, channel: hash, id: 777, decoded: Some(Data { portnum: port::ATAK_PLUGIN_V2, payload: b }), hop_start: 3, hop_limit: 3, ..Default::default() };
        let env = mqttbron::inpakken(p, &key, "LongFast", "!0a0b0c0d");
        let mesh_rol = crate::mqtt::Role::Mesh;
        crate::mqtt::inbound(&broker, &mesh_rol, "meshtastic", "msh/EU_868/2/e/LongFast/!0a0b0c0d", env.clone().into(), false);
        // dezelfde via een tweede node: één keer verwerkt
        crate::mqtt::inbound(&broker, &mesh_rol, "meshtastic", "msh/EU_868/2/e/LongFast/!99999999", env.into(), false);
        tokio::time::sleep(Duration::from_millis(200)).await;
        let snap = hub.snapshot(&["*".into()]);
        let hawk = snap.iter().find(|c| c.uid == "ANDROID-hawk").expect("hawk on the map");
        assert!((hawk.lat - 52.1).abs() < 1e-6);
        assert_eq!(g.status().received, 1, "tweede kopie overgeslagen");
        while downlink.try_recv().is_ok() {}

        // chat van HQ → versleuteld terug naar het mesh als downlink
        let hq = cot::chat_met_id("SKIRMTAK-HQ", "HQ", "All Chat Rooms", "All Chat Rooms", "verzamelen", "m9");
        let ev = Event::parse(&hq).unwrap();
        hub.publish(Envelope { from: None, sender: Some("baas".into()), groups: vec!["*".into()], event: ev, xml: hq.into() });
        let pkt = tokio::time::timeout(Duration::from_secs(2), downlink.recv()).await.unwrap().unwrap();
        // MQTT-PUBLISH uitpakken: topic en payload
        let mut b = bytes::Bytes::from(pkt);
        let mut i = 1;
        while b[i] & 0x80 != 0 {
            i += 1;
        }
        let _ = b.split_to(i + 1);
        let tl = u16::from_be_bytes([b[0], b[1]]) as usize;
        let topic = String::from_utf8(b[2..2 + tl].to_vec()).unwrap();
        assert_eq!(topic, format!("msh/EU_868/2/e/LongFast/{}", node_id(mqttbron::eigen_num("mesh"))));
        let p = mqttbron::uitpakken(&b[2 + tl..], &key, hash).unwrap();
        let d = p.decoded.unwrap();
        assert_eq!(d.portnum, port::ATAK_PLUGIN_V2);
        let t = takv2::Woordenboeken::leeg().uitpakken(&d.payload).unwrap();
        assert_eq!(t.chat.unwrap().message, "verzamelen");
    }

    #[test]
    fn kleuren_en_inkorten() {
        assert_eq!(kleur("Blauw"), "Blue");
        assert_eq!(kleur("dark green"), "Dark Green");
        assert_eq!(kleur("onzin"), "Cyan");
        assert_eq!(clip("ééé", 3), "é…");
    }
}
