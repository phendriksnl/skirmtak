//! De interne berichtenbus (vervangt RabbitMQ van OpenTAKServer): verbonden clients, routering op
//! groep en bestemming, laatste positie per uid (voor nieuwe verbindingen) en een "firehose" voor
//! web-UI, dashboard, opslag en koppelingen.
//!
//! Routering:
//! - `<marti><dest callsign|uid>`: alleen naar die clients (privéchat, gericht delen).
//! - anders: naar iedere andere client die minstens één groep deelt met de afzender.
//!   Groep `*` ziet alles en wordt door iedereen gezien (commandopost, server zelf).
//!   Geen groepen = `__ANON__`.

use crate::cot::{Dest, Event};
use crate::db::{Db, Eud};
pub use skirmtak_api::{ClientInfo, CotNotice, Notice};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use tokio::sync::{broadcast, mpsc};

pub const ANON: &str = "__ANON__";
pub const ALL: &str = "*";
/// Wachtrij per client; loopt hij vol, dan is de telefoon te traag/weg en verbreken we.
const CLIENT_QUEUE: usize = 2000;

struct Client {
    info: ClientInfo,
    tx: mpsc::Sender<Arc<str>>,
    /// `info.messages_in`, maar zonder schrijflock op de clientlijst per bericht.
    ontvangen: AtomicU64,
}

impl Client {
    fn info(&self) -> ClientInfo {
        ClientInfo { messages_in: self.ontvangen.load(Ordering::Relaxed), ..self.info.clone() }
    }
}

/// Bericht op de bus.
#[derive(Debug, Clone)]
pub struct Envelope {
    /// Verbinding waar het vandaan kwam (niet terugsturen); `None` = server, web, API.
    pub from: Option<u64>,
    /// Gebruiker of koppeling die het stuurde.
    pub sender: Option<String>,
    pub groups: Vec<String>,
    pub event: Event,
    pub xml: Arc<str>,
}

struct Latest {
    xml: Arc<str>,
    groups: Vec<String>,
    stale: String,
    notice: CotNotice,
}

pub struct Hub {
    next_id: AtomicU64,
    clients: RwLock<HashMap<u64, Client>>,
    latest: RwLock<HashMap<String, Latest>>,
    /// laatste chatberichten, voor de webapp bij (her)verbinden
    chats: RwLock<std::collections::VecDeque<CotNotice>>,
    firehose: broadcast::Sender<Arc<Envelope>>,
    notices: broadcast::Sender<Arc<Notice>>,
    pub store: Option<Store>,
    db: Db,
    replay: bool,
    /// Nieuwste positie per toestel-uid, nog niet in de database. Wordt elke seconde in één transactie
    /// weggeschreven (`flush_posities`), zodat `publish` bij gewone posities geen schijf-I/O doet.
    posities: Mutex<HashMap<String, Eud>>,
}

/// Berichtklasse: `true` = blijvend (mag nooit stil wegvallen: chat, SOS en intrekking, verwijderen,
/// leesbevestigingen, gerichte berichten); `false` = vervangbaar (positie, marker, status: alleen de
/// nieuwste stand per uid telt). Gebruikt door de federatie-uitgang (`uitgang.rs`) en het opsparen.
pub fn blijvend(e: &Event) -> bool {
    let gericht = e.dests.iter().any(|d| !matches!(d, Dest::Mission(_)));
    e.chat.is_some() || gericht || e.cot_type.starts_with("t-x-d-d") || e.cot_type.starts_with("b-t-f") || e.emergency.is_some()
}

pub fn shares(a: &[String], b: &[String]) -> bool {
    a.iter().any(|g| g == ALL) || b.iter().any(|g| g == ALL) || a.iter().any(|g| b.contains(g))
}

pub fn effective_groups(groups: &[String]) -> Vec<String> {
    if groups.is_empty() {
        vec![ANON.to_string()]
    } else {
        groups.to_vec()
    }
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

impl Hub {
    pub fn new(db: Db, store: Option<Store>, replay: bool) -> Arc<Hub> {
        let (firehose, _) = broadcast::channel(4096);
        let (notices, _) = broadcast::channel(4096);
        Arc::new(Hub {
            next_id: AtomicU64::new(1),
            clients: RwLock::default(),
            latest: RwLock::default(),
            chats: RwLock::default(),
            firehose,
            notices,
            store,
            db,
            replay,
            posities: Mutex::default(),
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Arc<Envelope>> {
        self.firehose.subscribe()
    }

    pub fn notices(&self) -> broadcast::Receiver<Arc<Notice>> {
        self.notices.subscribe()
    }

    pub fn register(
        &self,
        addr: SocketAddr,
        transport: &str,
        username: Option<String>,
        groups: Vec<String>,
    ) -> (u64, mpsc::Receiver<Arc<str>>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel(CLIENT_QUEUE);
        let info = ClientInfo {
            id,
            addr: addr.to_string(),
            transport: transport.to_string(),
            username,
            groups: effective_groups(&groups),
            uid: None,
            callsign: None,
            team: None,
            connected: now(),
            messages_in: 0,
        };
        let _ = self.notices.send(Arc::new(Notice::Connected { client: info.clone() }));
        self.clients.write().unwrap().insert(id, Client { info, tx, ontvangen: AtomicU64::new(0) });
        (id, rx)
    }

    /// Login via `<auth>` op een TCP-verbinding: gebruiker en groepen bijwerken.
    pub fn set_user(&self, id: u64, username: &str, groups: Vec<String>) {
        if let Some(c) = self.clients.write().unwrap().get_mut(&id) {
            c.info.username = Some(username.to_string());
            c.info.groups = effective_groups(&groups);
        }
    }

    /// Verbinding is gesloten (door de telefoon of het netwerk).
    pub fn unregister(&self, id: u64) {
        self.verwijder(&[id], "closed");
    }

    /// Clients uit de lijst halen en afmelden: `euds.connected`, `Notice::Disconnected`. Eén plek voor
    /// sluiten, kick, intrekken en achterstand, zodat geen toestel als "verbonden" blijft hangen. De
    /// wachtrij van de client sluit, waarna `stream.rs` de socket dichtdoet; zijn latere `unregister` vindt
    /// dan niets meer en meldt dus niet dubbel af.
    fn verwijder(&self, ids: &[u64], reden: &str) {
        let weg: Vec<Client> = {
            let mut cl = self.clients.write().unwrap();
            ids.iter().filter_map(|id| cl.remove(id)).collect()
        };
        for c in weg {
            if reden != "closed" {
                tracing::info!(id = c.info.id, reden, "connection removed");
            }
            if let Some(uid) = &c.info.uid {
                // alleen als er geen andere verbinding met dezelfde uid is
                if !self.clients.read().unwrap().values().any(|o| o.info.uid.as_ref() == Some(uid)) {
                    match self.posities.lock().unwrap().remove(uid) {
                        Some(mut e) => {
                            e.connected = false;
                            self.db.upsert_eud(&e);
                        }
                        None => self.db.set_eud_connected(uid, false),
                    }
                }
            }
            let _ = self.notices.send(Arc::new(Notice::Disconnected { id: c.info.id, uid: c.info.uid, callsign: c.info.callsign }));
        }
    }

    pub fn clients(&self) -> Vec<ClientInfo> {
        let mut v: Vec<_> = self.clients.read().unwrap().values().map(Client::info).collect();
        v.sort_by_key(|c| c.id);
        v
    }

    pub fn client(&self, id: u64) -> Option<ClientInfo> {
        self.clients.read().unwrap().get(&id).map(Client::info)
    }

    /// Verbinding verbreken (bijv. na intrekken van een certificaat): wachtrij sluiten.
    pub fn kick_user(&self, username: &str) -> usize {
        let ids: Vec<u64> = self.clients.read().unwrap().values()
            .filter(|c| c.info.username.as_deref() == Some(username)).map(|c| c.info.id).collect();
        self.verwijder(&ids, "kicked");
        ids.len()
    }

    /// Melding voor de webapp (bijv. PMR-activiteit).
    pub fn notify(&self, n: Notice) {
        let _ = self.notices.send(Arc::new(n));
    }

    /// Eén verbinding verbreken.
    pub fn kick(&self, id: u64) {
        self.verwijder(&[id], "kicked");
    }

    /// Rechtstreeks naar één verbinding (pong, replay).
    pub fn send_to(&self, id: u64, xml: Arc<str>) {
        if let Some(c) = self.clients.read().unwrap().get(&id).filter(|c| c.info.transport != "meshcore") {
            let _ = c.tx.try_send(xml);
        }
    }

    /// Alleen lokale TAK/TLS-clients met de expliciete groep. Geen federatie,
    /// algemene replay, historie, MQTT of andere uitgaande koppelingen.
    pub fn meshcore_position(&self, group: &str, xml: Arc<str>, only: Option<u64>) {
        for c in self.clients.read().unwrap().values() {
            if c.info.transport == "tls" && only.is_none_or(|id| id == c.info.id)
                && c.info.groups.iter().any(|g| g == group)
            {
                let _ = c.tx.try_send(xml.clone());
            }
        }
    }

    /// Bericht van een verbinding of van de server verwerken en doorsturen.
    pub fn publish(&self, env: Envelope) {
        let env = Arc::new(env);
        let e = &env.event;

        // eerste SA van een verbinding: dit is de telefoon zelf
        if let (Some(from), true) = (env.from, e.is_sa()) {
            self.identify(from, &env);
        }
        if let Some(from) = env.from {
            if let Some(c) = self.clients.read().unwrap().get(&from) {
                c.ontvangen.fetch_add(1, Ordering::Relaxed);
            }
        }

        let direct: Vec<&Dest> = e.dests.iter().filter(|d| !matches!(d, Dest::Mission(_))).collect();
        let private = !direct.is_empty();

        let notice = CotNotice {
            uid: e.uid.clone(),
            cot_type: e.cot_type.clone(),
            callsign: e.callsign.clone(),
            team: e.group.as_ref().map(|g| g.0.clone()),
            role: e.group.as_ref().map(|g| g.1.clone()),
            lat: e.lat,
            lon: e.lon,
            time: e.time.clone(),
            stale: e.stale.clone(),
            sender: env.sender.clone(),
            groups: env.groups.clone(),
            chat: e.chat.as_ref().map(|c| c.chatroom.clone()),
            chat_sender: e.chat.as_ref().map(|c| c.sender.clone()),
            remarks: e.remarks.clone(),
            emergency: e.emergency.clone(),
            private,
            links: e.links.clone(),
            course: e.course,
            speed: e.speed,
        };
        // laatste stand per uid bewaren voor nieuwe verbindingen (geen chat, ping, privé of verwijderen)
        if !private && !e.cot_type.starts_with("t-x") && e.chat.is_none() && !e.cot_type.starts_with("b-t-f") {
            self.latest
                .write()
                .unwrap()
                .insert(e.uid.clone(), Latest { xml: env.xml.clone(), groups: env.groups.clone(), stale: e.stale.clone(), notice: notice.clone() });
        }
        if e.chat.is_some() {
            let mut c = self.chats.write().unwrap();
            c.push_back(notice.clone());
            while c.len() > 200 {
                c.pop_front();
            }
        }
        if e.cot_type == "t-x-d-d" {
            // verwijderd: ook uit de replay
            for l in &e.links {
                self.forget(l);
            }
        }

        let mut dead = vec![];
        {
            let clients = self.clients.read().unwrap();
            for c in clients.values() {
                // meshcore heeft een eigen feed; de federatie leest de firehose via haar eigen `Uitgang`
                if Some(c.info.id) == env.from || c.info.transport == "meshcore" || c.info.transport == "federatie" {
                    continue;
                }
                let deliver = if private {
                    direct.iter().any(|d| match d {
                        Dest::Callsign(cs) => c.info.callsign.as_deref() == Some(cs.as_str()),
                        Dest::Uid(u) => c.info.uid.as_deref() == Some(u.as_str()),
                        Dest::Mission(_) => false,
                    })
                } else {
                    shares(&env.groups, &c.info.groups)
                };
                if deliver && c.tx.try_send(env.xml.clone()).is_err() {
                    dead.push(c.info.id);
                }
            }
        }
        if !dead.is_empty() {
            tracing::warn!(clients = ?dead, "client queue full (lagging), closing connection");
            self.verwijder(&dead, "lagging");
        }

        if let Some(s) = &self.store {
            if !e.is_ping() {
                s.submit(&env);
            }
        }
        if e.emergency.is_some() && e.dests.is_empty() {
            if let Err(error) = self.db.sos_ontvang(&notice) {
                tracing::error!(%error, "SOS niet opgeslagen");
            }
        }
        let _ = self.notices.send(Arc::new(Notice::Cot(notice)));
        let _ = self.firehose.send(env);
    }

    fn identify(&self, from: u64, env: &Envelope) {
        let e = &env.event;
        let team = e.group.as_ref().map(|g| g.0.clone());
        // meestal verandert er niets: dan alleen een leeslock (publish loopt voor alle verbindingen hier doorheen)
        let ongewijzigd = match self.clients.read().unwrap().get(&from) {
            None => return,
            Some(c) if c.info.transport == "federatie" => return,
            Some(c) => c.info.uid.as_deref() == Some(e.uid.as_str()) && c.info.callsign == e.callsign && c.info.team == team,
        };
        let (first, gewijzigd) = if ongewijzigd { (false, false) } else {
            let mut cl = self.clients.write().unwrap();
            let Some(c) = cl.get_mut(&from) else { return };
            if c.info.transport == "federatie" {
                return; // koppeling met een andere server, geen telefoon
            }
            let first = c.info.uid.is_none();
            let gewijzigd = c.info.uid.as_deref() != Some(e.uid.as_str()) || c.info.callsign != e.callsign || c.info.team != team;
            c.info.uid = Some(e.uid.clone());
            c.info.callsign = e.callsign.clone();
            c.info.team = team.clone();
            (first, gewijzigd)
        };
        let t = e.takv.clone().unwrap_or_default();
        let s = |v: String| (!v.is_empty()).then_some(v);
        let mut eud = Eud {
            uid: e.uid.clone(),
            callsign: e.callsign.clone(),
            username: env.sender.clone(),
            device: s(t.device),
            os: s(t.os),
            platform: s(t.platform),
            version: s(t.version),
            team,
            role: e.group.as_ref().map(|g| g.1.clone()),
            lat: Some(e.lat),
            lon: Some(e.lon),
            last_seen: Some(now()),
            connected: true,
        };
        let mut posities = self.posities.lock().unwrap();
        if let Some(oud) = posities.remove(&e.uid) {
            // apparaatgegevens staan niet in elke SA: de laatst bekende bewaren
            eud.device = eud.device.or(oud.device);
            eud.os = eud.os.or(oud.os);
            eud.platform = eud.platform.or(oud.platform);
            eud.version = eud.version.or(oud.version);
            eud.username = eud.username.or(oud.username);
        }
        if gewijzigd {
            // nieuwe verbinding of andere callsign/team: meteen vastleggen (zeldzaam)
            drop(posities);
            self.db.upsert_eud(&eud);
        } else {
            // gewone positie-update: laatste wint, `flush_posities` schrijft hem weg
            posities.insert(e.uid.clone(), eud);
        }
        if first {
            tracing::info!("{} is {} ({})", from, e.callsign.as_deref().unwrap_or("?"), e.uid);
            if self.replay {
                self.replay_to(from, &env.groups, &e.uid);
            }
        }
    }

    /// Wachtende posities in één transactie naar `euds` (elke seconde vanuit `spawn_posities`, en bij afsluiten).
    /// Blokkerend: aanroepen vanuit `spawn_blocking`.
    pub fn flush_posities(&self) -> usize {
        let rijen: Vec<Eud> = self.posities.lock().unwrap().drain().map(|(_, e)| e).collect();
        if !rijen.is_empty() {
            if let Err(error) = self.db.upsert_euds(&rijen) {
                tracing::warn!(%error, rows = rijen.len(), "saving EUD positions");
            }
        }
        rijen.len()
    }

    /// Laatste (niet verlopen) stand van anderen naar een nieuwe verbinding.
    fn replay_to(&self, id: u64, groups: &[String], own_uid: &str) {
        let now = now();
        let mut latest = self.latest.write().unwrap();
        latest.retain(|_, l| l.stale.is_empty() || l.stale > now);
        let client_groups = self.client(id).map(|c| c.groups).unwrap_or_else(|| groups.to_vec());
        for (uid, l) in latest.iter() {
            if uid != own_uid && shares(&l.groups, &client_groups) {
                self.send_to(id, l.xml.clone());
            }
        }
    }

    /// Laatste (niet verlopen) stand van alles, met groepen: voor de federatie bij (her)verbinden.
    /// `(uid, xml, groepen)`, oudste eerst.
    pub fn latest_all(&self) -> Vec<(String, Arc<str>, Vec<String>)> {
        let now = now();
        let latest = self.latest.read().unwrap();
        let mut v: Vec<(String, String, Arc<str>, Vec<String>)> = latest
            .iter()
            .filter(|(_, l)| l.stale.is_empty() || l.stale > now)
            .map(|(uid, l)| (l.notice.time.clone(), uid.clone(), l.xml.clone(), l.groups.clone()))
            .collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v.into_iter().map(|(_, u, x, g)| (u, x, g)).collect()
    }

    /// Huidige stand (laatste bericht per uid, niet verlopen) voor wie `groups` heeft.
    pub fn snapshot(&self, groups: &[String]) -> Vec<CotNotice> {
        let now = now();
        let latest = self.latest.read().unwrap();
        let mut v: Vec<CotNotice> = latest
            .values()
            .filter(|l| (l.stale.is_empty() || l.stale > now) && shares(&l.groups, groups))
            .map(|l| l.notice.clone())
            .collect();
        v.sort_by(|a, b| a.time.cmp(&b.time));
        v
    }

    /// Recente chat die `groups` mag zien (privéberichten alleen voor `*`).
    pub fn recent_chats(&self, groups: &[String]) -> Vec<CotNotice> {
        let all = groups.iter().any(|g| g == ALL);
        self.chats.read().unwrap().iter().filter(|c| if c.private { all } else { shares(&c.groups, groups) }).cloned().collect()
    }

    /// Uit de replay halen (na verwijderen of opruimen).
    pub fn forget(&self, uid: &str) {
        self.latest.write().unwrap().remove(uid);
    }
}

#[derive(Default)]
struct Counts {
    offered: AtomicU64,
    dropped: AtomicU64,
    written: AtomicU64,
    failed: AtomicU64,
}

pub struct Store {
    tx: mpsc::Sender<(Event, Option<String>, String)>,
    counts: Arc<Counts>,
}

impl Store {
    fn submit(&self, env: &Envelope) {
        self.counts.offered.fetch_add(1, Ordering::Relaxed);
        if self.tx.try_send((env.event.clone(), env.sender.clone(), env.xml.to_string())).is_err() {
            let n = self.counts.dropped.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_power_of_two() {
                tracing::warn!(dropped = n, "CoT history queue full or closed");
            }
        }
    }

    pub fn counters(&self) -> [(&'static str, u64); 4] {
        let c = &self.counts;
        [("offered", &c.offered), ("dropped", &c.dropped), ("written", &c.written), ("failed", &c.failed)]
            .map(|(name, count)| (name, count.load(Ordering::Relaxed)))
    }

    /// Wacht tot alles wat is aangeboden is weggeschreven (of mislukt/weggevallen). Voor netjes afsluiten.
    pub async fn wacht_leeg(&self) {
        let c = &self.counts;
        loop {
            let klaar = c.written.load(Ordering::Relaxed) + c.failed.load(Ordering::Relaxed) + c.dropped.load(Ordering::Relaxed);
            if klaar >= c.offered.load(Ordering::Relaxed) {
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }

    pub fn queued(&self) -> usize {
        self.tx.max_capacity() - self.tx.capacity()
    }
}

/// Schrijft elke seconde de wachtende posities weg (zie `Hub::flush_posities`).
pub fn spawn_posities(hub: Arc<Hub>, mut stop: tokio::sync::watch::Receiver<bool>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut t = tokio::time::interval(std::time::Duration::from_secs(1));
        t.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            let stoppen = tokio::select! {
                _ = t.tick() => false,
                _ = stop.changed() => true,
            };
            let h = hub.clone();
            let _ = tokio::task::spawn_blocking(move || h.flush_posities()).await;
            if stoppen {
                break;
            }
        }
    })
}

/// Schrijft CoT-berichten in groepjes naar de database.
pub fn spawn_store(db: Db) -> Store {
    let (tx, mut rx) = mpsc::channel::<(Event, Option<String>, String)>(10_000);
    let store = Store { tx, counts: Arc::default() };
    let counts = store.counts.clone();
    tokio::spawn(async move {
        let mut batch = Vec::with_capacity(256);
        while rx.recv_many(&mut batch, 256).await > 0 {
            let rows = std::mem::take(&mut batch);
            let db = db.clone();
            let n = rows.len() as u64;
            match tokio::task::spawn_blocking(move || db.insert_cots(&rows)).await {
                Ok(Ok(())) => { counts.written.fetch_add(n, Ordering::Relaxed); }
                result => {
                    counts.failed.fetch_add(n, Ordering::Relaxed);
                    tracing::error!(rows = n, ?result, "CoT history batch failed");
                }
            }
        }
    });
    store
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sa(uid: &str, cs: &str) -> String {
        format!(
            r#"<event version="2.0" uid="{uid}" type="a-f-G-U-C" how="m-g" time="2026-01-01T00:00:00Z" start="2026-01-01T00:00:00Z" stale="2099-01-01T00:00:00Z"><point lat="52" lon="5" hae="0" ce="0" le="0"/><detail><contact callsign="{cs}"/><__group name="Cyan" role="Team Member"/></detail></event>"#
        )
    }

    fn env(from: u64, groups: &[&str], xml: String) -> Envelope {
        Envelope {
            from: Some(from),
            sender: None,
            groups: groups.iter().map(|s| s.to_string()).collect(),
            event: Event::parse(&xml).unwrap(),
            xml: xml.into(),
        }
    }

    fn addr() -> SocketAddr {
        "127.0.0.1:1".parse().unwrap()
    }

    #[tokio::test]
    #[ignore = "lokale meting: cargo test -p skirmtak hub_nulmeting -- --ignored --nocapture"]
    async fn hub_nulmeting() {
        // Alleen de interne route: synthetische posities, geen netwerk, geen historie en geen replay
        // bij registratie. Eén keer met SQLite in geheugen en één keer met een databasebestand
        // (WAL, zoals op een veldserver), om schrijfacties in het publiceerpad zichtbaar te maken.
        let dir = std::env::var_os("NULMETING_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir)
            .join(format!("skirmtak-nulmeting-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (soort, n) in [("geheugen", 30usize), ("geheugen", 150), ("geheugen", 300), ("bestand", 30), ("bestand", 150), ("bestand", 300)] {
            let db = if soort == "bestand" { Db::open(&dir.join(format!("{n}.db"))).unwrap() } else { Db::memory() };
            let hub = Hub::new(db, None, false);
            let mut clients: Vec<_> = (0..n)
                .map(|_| hub.register(addr(), "test", None, vec!["veld".into()]))
                .collect();
            let positions: Vec<_> = clients.iter().map(|(id, _)| {
                let uid = format!("test-{id}");
                env(*id, &["veld"], sa(&uid, &uid))
            }).collect();
            let mut samples = Vec::new();
            for round in 0..11 {
                for position in &positions {
                    let message = position.clone();
                    let start = std::time::Instant::now();
                    hub.publish(message);
                    let elapsed = start.elapsed().as_nanos();
                    if round > 0 { samples.push(elapsed); }
                    for (id, rx) in &mut clients {
                        if Some(*id) != position.from {
                            assert_eq!(rx.try_recv().unwrap(), position.xml);
                        } else {
                            assert!(rx.try_recv().is_err());
                        }
                    }
                }
            }
            samples.sort_unstable();
            let percentile = |p| samples[(samples.len() * p) / 100 - 1] as f64 / 1000.0;
            println!("{soort:8} {n} clients: {} berichten, {} afleveringen, p95 {:.1} µs, p99 {:.1} µs",
                samples.len(), samples.len() * (n - 1), percentile(95), percentile(99));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn historie_telt_volle_rij_en_schrijffouten() {
        let db = Db::memory();
        let (tx, _rx) = mpsc::channel(1);
        let store = Store { tx, counts: Arc::default() };
        let a = env(1, &[ANON], sa("A", "alfa"));
        store.submit(&a);
        store.submit(&a);
        assert_eq!(store.queued(), 1);
        assert_eq!(store.counters()[1], ("dropped", 1));
        db.met(|c| c.execute_batch("CREATE TRIGGER stop_b BEFORE INSERT ON cot WHEN NEW.uid='B' BEGIN SELECT RAISE(ABORT,'test'); END;")).unwrap();
        let store = spawn_store(db.clone());
        store.submit(&a);
        store.submit(&env(1, &[ANON], sa("B", "bravo")));
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            while store.counts.failed.load(Ordering::Relaxed) < 2 { tokio::task::yield_now().await; }
        }).await.unwrap();
        assert_eq!(db.met(|c| c.query_row("SELECT count(*) FROM cot", [], |r| r.get::<_, i64>(0))).unwrap(), 0);
    }

    /// Afsluiten wacht tot de historie in de database staat.
    #[tokio::test]
    async fn historie_wacht_leeg() {
        let db = Db::memory();
        let store = spawn_store(db.clone());
        for i in 0..500 {
            store.submit(&env(1, &[ANON], sa(&format!("U{i}"), "x")));
        }
        tokio::time::timeout(std::time::Duration::from_secs(5), store.wacht_leeg()).await.unwrap();
        assert_eq!(db.met(|c| c.query_row("SELECT count(*) FROM cot", [], |r| r.get::<_, i64>(0))).unwrap(), 500);
    }

    #[tokio::test]
    async fn groepen_en_privé() {
        let hub = Hub::new(Db::memory(), None, true);
        let (a, mut ra) = hub.register(addr(), "tls", Some("a".into()), vec!["Blauw".into()]);
        let (b, mut rb) = hub.register(addr(), "tls", Some("b".into()), vec!["Blauw".into()]);
        let (r, mut rr) = hub.register(addr(), "tls", Some("r".into()), vec!["Rood".into()]);
        let (_hq, mut rhq) = hub.register(addr(), "tls", Some("hq".into()), vec!["*".into()]);

        hub.publish(env(a, &["Blauw"], sa("A", "alfa")));
        assert!(rb.try_recv().is_ok(), "zelfde groep");
        assert!(rr.try_recv().is_err(), "andere groep ziet niets");
        assert!(rhq.try_recv().is_ok(), "commandopost ziet alles");
        assert!(ra.try_recv().is_err(), "niet terug naar afzender");

        hub.publish(env(b, &["Blauw"], sa("B", "bravo")));
        hub.publish(env(r, &["Rood"], sa("R", "romeo")));
        while ra.try_recv().is_ok() {}
        while rhq.try_recv().is_ok() {}

        // privébericht van rood aan bravo, over de groepsgrens heen
        let chat = r#"<event version="2.0" uid="GeoChat.R.B.1" type="b-t-f" how="h-g-i-g-o" time="t" start="t" stale="2099-01-01T00:00:00Z"><point lat="0" lon="0" hae="0" ce="0" le="0"/><detail><__chat chatroom="bravo" id="B" senderCallsign="romeo"/><marti><dest callsign="bravo"/></marti><remarks>hoi</remarks></detail></event>"#;
        while rb.try_recv().is_ok() {}
        hub.publish(env(r, &["Rood"], chat.to_string()));
        assert!(rb.try_recv().unwrap().contains("hoi"));
        assert!(ra.try_recv().is_err());
        assert!(rhq.try_recv().is_err(), "privé is privé, ook voor HQ");
    }

    fn sa_op(uid: &str, cs: &str, lat: f64) -> String {
        sa(uid, cs).replace(r#"lat="52""#, &format!(r#"lat="{lat}""#))
    }

    fn afgemeld(rx: &mut broadcast::Receiver<Arc<Notice>>) -> Vec<u64> {
        let mut v = vec![];
        while let Ok(n) = rx.try_recv() {
            if let Notice::Disconnected { id, .. } = &*n {
                v.push(*id);
            }
        }
        v
    }

    /// Kick, intrekken en achterstand melden het toestel af; de latere `unregister` meldt niet dubbel.
    #[tokio::test]
    async fn verwijderen_meldt_af() {
        let db = Db::memory();
        let hub = Hub::new(db.clone(), None, false);
        let mut notices = hub.notices();
        let (a, _ra) = hub.register(addr(), "tls", Some("alfa".into()), vec!["Blauw".into()]);
        hub.publish(env(a, &["Blauw"], sa("A", "alfa")));
        assert!(db.euds().iter().any(|e| e.uid == "A" && e.connected));
        hub.kick(a);
        hub.unregister(a);
        assert_eq!(afgemeld(&mut notices), [a]);
        assert!(db.euds().iter().any(|e| e.uid == "A" && !e.connected), "na kick niet meer verbonden");

        let (b, _rb) = hub.register(addr(), "tls", Some("bravo".into()), vec!["Blauw".into()]);
        let (c, _rc) = hub.register(addr(), "tls", Some("bravo".into()), vec!["Blauw".into()]);
        assert_eq!(hub.kick_user("bravo"), 2);
        let mut weg = afgemeld(&mut notices);
        weg.sort();
        assert_eq!(weg, [b, c]);

        // achterlopende client: wachtrij vol -> verwijderd en afgemeld
        let (traag, _rt) = hub.register(addr(), "tls", Some("traag".into()), vec!["Blauw".into()]);
        let (d, _rd) = hub.register(addr(), "tls", Some("delta".into()), vec!["Blauw".into()]);
        for i in 0..=CLIENT_QUEUE {
            hub.publish(env(d, &["Blauw"], sa_op("D", "delta", 52.0 + i as f64 * 1e-6)));
        }
        assert!(hub.client(traag).is_none());
        assert!(afgemeld(&mut notices).contains(&traag));
    }

    /// Gewone posities gaan niet meer synchroon naar de database, maar gebundeld via `flush_posities`.
    #[tokio::test]
    async fn posities_gebundeld() {
        let db = Db::memory();
        let hub = Hub::new(db.clone(), None, false);
        let (a, _ra) = hub.register(addr(), "tls", Some("alfa".into()), vec!["Blauw".into()]);
        let lat = |db: &Db| db.euds().into_iter().find(|e| e.uid == "A").and_then(|e| e.lat);
        hub.publish(env(a, &["Blauw"], sa_op("A", "alfa", 52.0)));
        assert_eq!(lat(&db), Some(52.0), "eerste SA meteen vastgelegd");
        for i in 1..=100 {
            hub.publish(env(a, &["Blauw"], sa_op("A", "alfa", 52.0 + i as f64 * 1e-4)));
        }
        assert_eq!(lat(&db), Some(52.0), "geen schrijfactie per positie");
        assert_eq!(hub.flush_posities(), 1, "100 posities -> 1 rij");
        assert!((lat(&db).unwrap() - 52.01).abs() < 1e-9);
        // nieuwe callsign: meteen vastleggen
        hub.publish(env(a, &["Blauw"], sa_op("A", "alfa-2", 52.5)));
        assert_eq!(db.euds().into_iter().find(|e| e.uid == "A").unwrap().callsign.as_deref(), Some("alfa-2"));
        // afmelden schrijft de laatste wachtende positie mee weg
        hub.publish(env(a, &["Blauw"], sa_op("A", "alfa-2", 52.7)));
        hub.unregister(a);
        let e = db.euds().into_iter().find(|e| e.uid == "A").unwrap();
        assert_eq!((e.lat, e.connected), (Some(52.7), false));
        assert_eq!(hub.flush_posities(), 0);
    }

    #[tokio::test]
    async fn replay_bij_verbinden() {
        let hub = Hub::new(Db::memory(), None, true);
        let (a, _ra) = hub.register(addr(), "tcp", None, vec![]);
        hub.publish(env(a, &[ANON], sa("A", "alfa")));
        let (c, mut rc) = hub.register(addr(), "tcp", None, vec![]);
        hub.publish(env(c, &[ANON], sa("C", "charlie")));
        let got = rc.try_recv().unwrap();
        assert!(got.contains(r#"uid="A""#));
        assert_eq!(hub.client(c).unwrap().callsign.as_deref(), Some("charlie"));
    }
}
