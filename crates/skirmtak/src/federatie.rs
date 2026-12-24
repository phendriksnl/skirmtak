//! Federatie: een veldserver (bijv. skirmtak op een Flipper One met SDR, LoRa en een wifi-hotspot) koppelen aan
//! de centrale server (tak.example.org) over 5G/4G.
//!
//! - De veldserver maakt één WebSocket naar `wss://<centraal>/api/federatie` met een API-token van de centrale
//!   server (🔑 API). Geen extra poort: het loopt over de gewone HTTPS (Let's Encrypt).
//! - Aan beide kanten is de koppeling een hub-client (`transport = "federatie"`, groep `*`): wat binnenkomt wordt
//!   gepubliceerd met `from` = die client en gaat dus nooit terug naar waar het vandaan kwam (geen lussen, ook niet
//!   met meerdere veldservers: veld A → centraal → veld B).
//! - Bij (her)verbinden stuurt elke kant zijn laatste stand (posities, markers). Is de verbinding weg, dan spaart de
//!   veldserver chat, privéberichten en verwijderingen op (`[federatie] wachtrij`) en stuurt ze daarna alsnog.
//! - Berichten zijn JSON-tekstframes (`Bericht`); spraak en tunnels gaan als binaire frames.

use crate::cot::Event;
use crate::hub::Envelope;
use crate::uitgang::Uitgang;
use crate::web::{err, Auth};
use crate::App;
use axum::extract::ws::{Message as AxMsg, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use skirmtak_api::FederatieLink;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// Berichten over de koppeling (JSON, veld `t`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Bericht {
    /// Veld → centraal, als eerste: wie ben ik, en onder welke namen/IP's ben ik op het veld bereikbaar.
    Hallo {
        naam: String,
        versie: String,
        #[serde(default)]
        namen: Vec<String>,
        /// De veldserver heeft (voor deze namen) nog geen servercertificaat van de centrale CA.
        #[serde(default)]
        cert_nodig: bool,
    },
    /// Centraal → veld.
    Welkom { naam: String },
    Cot { xml: String, groepen: Vec<String>, afzender: Option<String> },
    /// Centraal → veld: accounts (argon2-hash), certificaten en de CA (telefoons werken dan ook op het veld).
    Accounts { gebruikers: Vec<SyncGebruiker>, certs: Vec<skirmtak_api::CertRow>, ca_pem: String },
    /// Centraal → veld: servercertificaat van de centrale CA voor de namen uit `Hallo`.
    ServerCert { namen: Vec<String>, cert_pem: String, key_pem: String },
    /// Veld → centraal: Mumble-kanalen (centraal toont ze onder "Veld <naam>").
    Kanalen { lijst: Vec<crate::mumble::KanaalInfo> },
    /// Veld → centraal: live videostreams en het kijktoken van het veld.
    Streams { token: String, paden: Vec<String> },
    /// Centraal → veld: open een tunnel naar de eigen RTSP-poort (MediaMTX haalt een stream op).
    TunnelOpen { id: u32 },
    /// Tunnel dicht (beide kanten).
    TunnelDicht { id: u32 },
    #[serde(other)]
    Onbekend,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SyncGebruiker {
    pub username: String,
    pub hash: String,
    pub role: String,
    pub groups: String,
    pub active: bool,
}

/// Frames tussen de WebSocket en de koppeling (los van de WebSocket-bibliotheek: axum aan de centrale kant,
/// tungstenite aan de veldkant).
pub enum Frame {
    Tekst(String),
    Binair(Vec<u8>),
    Ping,
}

/// Status per koppeling (voor de webapp), sleutel = rol + naam.
static LINKS: RwLock<BTreeMap<String, FederatieLink>> = RwLock::new(BTreeMap::new());

fn status(rol: &str, naam: &str, f: impl FnOnce(&mut FederatieLink)) {
    let mut l = LINKS.write().unwrap();
    // er is maar één centrale server: vaste sleutel
    let k = if rol == "centraal" { "centraal".to_string() } else { format!("veld:{naam}") };
    let s = l.entry(k).or_insert_with(|| FederatieLink { naam: naam.into(), rol: rol.into(), ..Default::default() });
    f(s);
}

fn nu() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

pub fn routes() -> Router<Arc<App>> {
    Router::new().route("/api/federatie", get(centraal_ws)).route("/api/federatie/status", get(status_api))
}

async fn status_api(Auth(u): Auth) -> Response {
    if !u.is_admin() {
        return err(StatusCode::FORBIDDEN, "alleen beheerders");
    }
    Json(LINKS.read().unwrap().values().cloned().collect::<Vec<_>>()).into_response()
}

// ---------------- opsparen (veldkant, verbinding weg) ----------------

/// Wat de veldserver bewaart zolang de verbinding weg is. Posities en markers niet: die gaan bij het verbinden mee
/// met de laatste stand.
pub struct Wachtrij {
    pub verbonden: AtomicBool,
    pub rij: Mutex<VecDeque<Bericht>>,
    pub max: usize,
}

fn spawn_opsparen(app: Arc<App>, w: Arc<Wachtrij>) {
    let mut fire = app.hub.subscribe();
    tokio::spawn(async move {
        loop {
            match fire.recv().await {
                Ok(env) => {
                    if w.verbonden.load(Ordering::Relaxed) || env.event.is_ping() || !crate::hub::blijvend(&env.event) {
                        continue;
                    }
                    let mut r = w.rij.lock().unwrap();
                    r.push_back(Bericht::Cot { xml: env.xml.to_string(), groepen: env.groups.clone(), afzender: env.sender.clone() });
                    while r.len() > w.max {
                        r.pop_front();
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(k)) => {
                    // alleen relevant als de verbinding weg is: dan zijn dit gemiste blijvende berichten
                    if !w.verbonden.load(Ordering::Relaxed) {
                        crate::metrics::lagged("federatie_opsparen", k);
                    }
                }
                Err(_) => return,
            }
        }
    });
}

/// Zoveel blijvende berichten (chat, SOS, verwijderen) mogen klaarstaan voor één koppeling. Loopt de rij vol
/// (WAN te traag), dan wordt de koppeling verbroken en op de veldserver opgespaard tot hij terug is.
const FED_BLIJVEND_MAX: usize = 10_000;

/// Firehose-bericht in de uitgang van een koppeling. `Err` = blijvende rij vol.
fn naar_uitgang(u: &mut Uitgang<Bericht>, env: &Envelope) -> Result<(), Bericht> {
    let b = Bericht::Cot { xml: env.xml.to_string(), groepen: env.groups.clone(), afzender: env.sender.clone() };
    if crate::hub::blijvend(&env.event) {
        let vergeet: &[String] = if env.event.cot_type == "t-x-d-d" { &env.event.links } else { &[] };
        u.blijvend(b, vergeet)
    } else {
        u.vervangbaar(env.event.uid.clone(), b);
        Ok(())
    }
}

/// Laatste stand van alles opnieuw klaarzetten (bij verbinden en na een achterstand op de firehose).
fn laatste_stand(app: &App, u: &mut Uitgang<Bericht>) {
    for (uid, xml, groepen) in app.hub.latest_all() {
        u.vervangbaar(uid, Bericht::Cot { xml: xml.to_string(), groepen, afzender: None });
    }
}

// ---------------- de koppeling zelf (beide kanten) ----------------

/// Laatst geziene berichten (tegen dubbelingen als hetzelfde via twee wegen binnenkomt).
struct Gezien {
    set: HashSet<u64>,
    rij: VecDeque<u64>,
}

impl Gezien {
    fn nieuw(&mut self, xml: &str) -> bool {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        xml.hash(&mut h);
        let k = h.finish();
        if !self.set.insert(k) {
            return false;
        }
        self.rij.push_back(k);
        if self.rij.len() > 4000 {
            if let Some(o) = self.rij.pop_front() {
                self.set.remove(&o);
            }
        }
        true
    }
}

/// Spraakframe: `[1][kanaal u32][lengte naam u8][naam][Opus-body]`.
fn stem_frame(kanaal: u32, spreker: &str, body: &[u8]) -> Vec<u8> {
    let n = spreker.as_bytes();
    let n = &n[..n.len().min(64)];
    let mut v = Vec::with_capacity(6 + n.len() + body.len());
    v.push(1);
    v.extend_from_slice(&kanaal.to_be_bytes());
    v.push(n.len() as u8);
    v.extend_from_slice(n);
    v.extend_from_slice(body);
    v
}

fn lees_stem(b: &[u8]) -> Option<(u32, String, &[u8])> {
    if b.first() != Some(&1) || b.len() < 6 {
        return None;
    }
    let k = u32::from_be_bytes(b[1..5].try_into().ok()?);
    let n = b[5] as usize;
    let naam = std::str::from_utf8(b.get(6..6 + n)?).ok()?.to_string();
    Some((k, naam, b.get(6 + n..)?))
}

/// Tunnel: TCP-verbinding over de koppeling. Binaire frames `[2][id u32][data]`.
fn tunnel_start(id: u32, s: tokio::net::TcpStream, tx: mpsc::Sender<Frame>, dicht: mpsc::Sender<u32>) -> mpsc::Sender<Vec<u8>> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let _ = s.set_nodelay(true);
    let (mut rd, mut wr) = s.into_split();
    let (stx, mut srx) = mpsc::channel::<Vec<u8>>(256);
    tokio::spawn(async move {
        while let Some(b) = srx.recv().await {
            if wr.write_all(&b).await.is_err() {
                break;
            }
        }
        let _ = wr.shutdown().await;
    });
    tokio::spawn(async move {
        let mut buf = vec![0u8; 16384];
        loop {
            match rd.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let mut f = Vec::with_capacity(n + 5);
                    f.push(2);
                    f.extend_from_slice(&id.to_be_bytes());
                    f.extend_from_slice(&buf[..n]);
                    if tx.send(Frame::Binair(f)).await.is_err() {
                        break;
                    }
                }
            }
        }
        if let Ok(t) = serde_json::to_string(&Bericht::TunnelDicht { id }) {
            let _ = tx.send(Frame::Tekst(t)).await;
        }
        let _ = dicht.send(id).await;
    });
    stx
}

/// Koppeling met één andere server. `rol` = wat de ander is ("veld" of "centraal").
pub async fn koppel(app: Arc<App>, naam: String, rol: &'static str, mut rx: mpsc::Receiver<Frame>, tx: mpsc::Sender<Frame>, wachtrij: Option<Arc<Wachtrij>>) {
    let addr: std::net::SocketAddr = "0.0.0.0:0".parse().unwrap();
    let (id, mut hub_rx) = app.hub.register(addr, "federatie", Some(format!("fed:{naam}")), vec!["*".into()]);
    tracing::info!("federation: connected to {rol} {naam} (client {id})");
    status(rol, &naam, |s| {
        s.naam = naam.clone();
        s.verbonden = true;
        s.sinds = Some(nu());
        s.fout = None;
    });
    let stuur = |b: &Bericht| serde_json::to_string(b).map(Frame::Tekst).ok();
    let mut fire = app.hub.subscribe();
    let mut uit = 0u64;
    // Alles wat naar de ander gaat, loopt via deze uitgang: een trage WAN houdt de lus niet meer op
    // (inkomende berichten, pings en afmelden blijven werken) en posities worden samengevoegd.
    let mut uitgang: Uitgang<Bericht> = Uitgang::new(FED_BLIJVEND_MAX.max(wachtrij.as_ref().map_or(0, |w| w.max)));
    // eerst het opgespaarde, dan de laatste stand
    if let Some(w) = &wachtrij {
        let rij: Vec<Bericht> = w.rij.lock().unwrap().drain(..).collect();
        w.verbonden.store(true, Ordering::Relaxed);
        if !rij.is_empty() {
            tracing::info!("federation: {} queued messages to {naam}", rij.len());
        }
        for b in rij {
            let _ = uitgang.blijvend(b, &[]);
        }
    }
    laatste_stand(&app, &mut uitgang);
    let mut reden = "connection closed";
    let mut overloop: Option<Bericht> = None;
    // spraak (Mumble): veld stuurt kanalen en alle spraak; centraal spiegelt en stuurt spraak uit de spiegels terug
    let mumble = app.mumble.clone();
    let mut stem_rx = mumble.as_ref().map(|m| m.stemmen());
    let mut spiegel: HashMap<u32, u32> = HashMap::new(); // centraal: kanaal veld → kanaal hier
    let mut terug: HashMap<u32, u32> = HashMap::new(); // centraal: kanaal hier → kanaal veld
    let mut vorige_kanalen = String::new();
    let stuur_kanalen = |vorige: &mut String| -> Option<Frame> {
        let m = mumble.as_ref()?;
        let b = serde_json::to_string(&Bericht::Kanalen { lijst: m.kanalen_info() }).ok()?;
        if *vorige == b {
            return None;
        }
        *vorige = b.clone();
        Some(Frame::Tekst(b))
    };
    if rol == "centraal" {
        if let Some(f) = stuur_kanalen(&mut vorige_kanalen) {
            if tx.try_send(f).is_err() {
                vorige_kanalen.clear(); // volgende tik opnieuw
            }
        }
    }
    // video: veld meldt streams; centraal biedt ze aan als "veld-<naam>/<stream>" via een tunnel naar het veld
    let mut tunnels: HashMap<u32, mpsc::Sender<Vec<u8>>> = HashMap::new();
    let (dicht_tx, mut dicht_rx) = mpsc::channel::<u32>(64);
    let (nieuw_tx, mut nieuw_rx) = mpsc::channel::<tokio::net::TcpStream>(16);
    let mut tunnel_poort: Option<(u16, tokio::task::JoinHandle<()>)> = None;
    let mut volgende_tunnel = 1u32;
    let mut aangeboden: Vec<String> = vec![];
    let mut vorige_streams = String::new();
    let mut video_tik = tokio::time::interval(Duration::from_secs(10));
    let mut gezien = Gezien { set: HashSet::new(), rij: VecDeque::new() };
    let mut laatst_in = Instant::now();
    let mut tik = tokio::time::interval(Duration::from_secs(20));
    let (mut cot_in, mut teller) = (0u64, Instant::now());
    loop {
        tokio::select! {
            k = hub_rx.recv() => if k.is_none() { reden = "removed from the hub (kicked)"; break },
            e = fire.recv() => match e {
                Ok(env) => {
                    if env.from == Some(id) || env.event.is_ping() {
                        continue;
                    }
                    if let Err(b) = naar_uitgang(&mut uitgang, &env) {
                        overloop = Some(b);
                        reden = "outgoing queue full (link too slow)";
                        break;
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(n)) => {
                    // de lus zelf liep achter: blijvende berichten kunnen weg zijn, de stand zetten we opnieuw klaar
                    crate::metrics::lagged("federatie", n);
                    tracing::warn!("federation: {naam}: missed {n} messages on the internal bus; resending latest state");
                    laatste_stand(&app, &mut uitgang);
                }
                Err(_) => break,
            },
            plek = tx.reserve(), if !uitgang.leeg() => {
                let Ok(plek) = plek else { break };
                if let Some(f) = uitgang.volgende().as_ref().and_then(stuur) {
                    plek.send(f);
                    uit += 1;
                }
            },
            f = rx.recv() => {
                let Some(f) = f else { break };
                laatst_in = Instant::now();
                match f {
                    Frame::Tekst(t) => match serde_json::from_str::<Bericht>(&t) {
                        Ok(Bericht::Cot { xml, groepen, afzender }) => {
                            if !gezien.nieuw(&xml) { continue }
                            let Some(event) = Event::parse(&xml) else { continue };
                            let sender = Some(match afzender {
                                Some(s) if s.contains('@') || s.starts_with("fed:") => s,
                                Some(s) => format!("{s}@{naam}"),
                                None => format!("fed:{naam}"),
                            });
                            let groups = crate::hub::effective_groups(&groepen);
                            app.hub.publish(Envelope { from: Some(id), sender, groups, event, xml: xml.into() });
                            cot_in += 1;
                        }
                        Ok(Bericht::Streams { token, paden }) if rol == "veld" && app.cfg.video.enabled => {
                            if tunnel_poort.is_none() {
                                match tokio::net::TcpListener::bind("127.0.0.1:0").await {
                                    Ok(l) => {
                                        let p = l.local_addr().map(|a| a.port()).unwrap_or(0);
                                        let nt = nieuw_tx.clone();
                                        let h = tokio::spawn(async move {
                                            while let Ok((s, _)) = l.accept().await {
                                                if nt.send(s).await.is_err() { break }
                                            }
                                        });
                                        tunnel_poort = Some((p, h));
                                    }
                                    Err(e) => tracing::warn!("federation: tunnel port: {e}"),
                                }
                            }
                            if let Some((p, _)) = &tunnel_poort {
                                let (a, n, p) = (app.clone(), naam.clone(), *p);
                                let oud = std::mem::take(&mut aangeboden);
                                let nieuw: Vec<String> = paden.iter().filter(|x| crate::video::geldig_pad(x)).map(|x| format!("veld-{n}/{x}")).collect();
                                aangeboden = nieuw.clone();
                                tracing::info!("federation: video from {naam}: {paden:?}");
                                let _ = tokio::task::spawn_blocking(move || {
                                    for (pad, hier) in paden.iter().zip(&nieuw) {
                                        if let Err(e) = crate::video::pad_aanbieden(&a, hier, &format!("rtsp://video:{token}@127.0.0.1:{p}/{pad}")) {
                                            tracing::warn!("federation: publishing stream {hier}: {e}");
                                        }
                                    }
                                    for o in oud.iter().filter(|o| !nieuw.contains(o)) {
                                        crate::video::pad_weg(&a, o);
                                    }
                                }).await;
                            }
                        }
                        Ok(Bericht::TunnelOpen { id }) if rol == "centraal" => {
                            let rtsp = crate::video::rtsp_lokaal(&app);
                            match tokio::net::TcpStream::connect(&rtsp).await {
                                Ok(s) => { tunnels.insert(id, tunnel_start(id, s, tx.clone(), dicht_tx.clone())); }
                                Err(e) => {
                                    tracing::warn!("federation: tunnel to {rtsp}: {e}");
                                    let _ = uitgang.blijvend(Bericht::TunnelDicht { id }, &[]);
                                }
                            }
                        }
                        Ok(Bericht::TunnelDicht { id }) => { tunnels.remove(&id); }
                        Ok(Bericht::Kanalen { lijst }) if rol == "veld" => {
                            if let Some(m) = &mumble {
                                spiegel = m.spiegel(&naam, &lijst);
                                terug = spiegel.iter().map(|(a, b)| (*b, *a)).collect();
                                tracing::info!("federation: mirrored {} Mumble channels from {naam}", lijst.len());
                            }
                        }
                        Ok(Bericht::Accounts { gebruikers, certs, ca_pem }) if rol == "centraal" && app.cfg.federatie.accounts => {
                            let a = app.clone();
                            match tokio::task::spawn_blocking(move || accounts_overnemen(&a, &gebruikers, &certs, &ca_pem)).await {
                                Ok(Ok(herstart)) => if herstart { herstarten(&app, "received CA from the central server") },
                                Ok(Err(e)) => tracing::warn!("federation: syncing accounts: {e:#}"),
                                Err(_) => {}
                            }
                        }
                        Ok(Bericht::ServerCert { namen, cert_pem, key_pem }) if rol == "centraal" && app.cfg.federatie.accounts => {
                            match servercert_opslaan(&app, &namen, &cert_pem, &key_pem) {
                                Ok(true) => herstarten(&app, "received server certificate from the central CA"),
                                Ok(false) => {}
                                Err(e) => tracing::warn!("federation: saving server certificate: {e:#}"),
                            }
                        }
                        Ok(_) => {}
                        Err(e) => tracing::debug!("federation: {naam}: unreadable message: {e}"),
                    },
                    Frame::Binair(b) if b.first() == Some(&2) && b.len() >= 5 => {
                        let id = u32::from_be_bytes(b[1..5].try_into().unwrap());
                        if let Some(t) = tunnels.get(&id) {
                            if t.send(b[5..].to_vec()).await.is_err() { tunnels.remove(&id); }
                        }
                    }
                    Frame::Binair(b) => {
                        if let (Some(m), Some((k, spreker, body))) = (&mumble, lees_stem(&b)) {
                            let wie = format!("{spreker}@{naam}");
                            if rol == "centraal" {
                                m.virtueel_spreek(&naam, &wie, k, body);
                            } else if let Some(hier) = spiegel.get(&k) {
                                m.virtueel_spreek(&naam, &wie, *hier, body);
                            }
                        }
                    }
                    Frame::Ping => {}
                }
            }
            s = async {
                match stem_rx.as_mut() {
                    Some(r) => r.recv().await.map_err(|e| matches!(e, tokio::sync::broadcast::error::RecvError::Closed)),
                    None => std::future::pending().await,
                }
            } => match s {
                Ok(s) => {
                    let doel = if rol == "centraal" { Some(s.kanaal) } else { terug.get(&s.kanaal).copied() };
                    if let Some(k) = doel {
                        let _ = tx.try_send(Frame::Binair(stem_frame(k, &s.spreker, &s.body))); // vol: pakket laten vallen
                    }
                }
                Err(true) => stem_rx = None,
                Err(false) => {}
            },
            _ = video_tik.tick(), if rol == "centraal" && app.cfg.video.enabled => {
                let a = app.clone();
                if let Ok(Ok(paden)) = tokio::task::spawn_blocking(move || crate::video::lokale_paden(&a)).await {
                    let b = Bericht::Streams { token: crate::video::token(&app), paden };
                    if let Ok(t) = serde_json::to_string(&b) {
                        if t != vorige_streams {
                            vorige_streams = t;
                            let _ = uitgang.blijvend(b, &[]);
                        }
                    }
                }
            }
            s = nieuw_rx.recv() => if let Some(s) = s {
                let id = volgende_tunnel;
                volgende_tunnel += 1;
                tunnels.insert(id, tunnel_start(id, s, tx.clone(), dicht_tx.clone()));
                let _ = uitgang.blijvend(Bericht::TunnelOpen { id }, &[]);
            },
            d = dicht_rx.recv() => if let Some(d) = d { tunnels.remove(&d); },
            _ = tik.tick() => {
                if rol == "centraal" {
                    if let Some(f) = stuur_kanalen(&mut vorige_kanalen) {
                        if tx.try_send(f).is_err() {
                            vorige_kanalen.clear(); // vol: volgende tik opnieuw
                        }
                    }
                }
                if laatst_in.elapsed() > Duration::from_secs(70) {
                    reden = "stopped responding";
                    break;
                }
                let _ = tx.try_send(Frame::Ping); // vol: er gaat al verkeer, ping is dan overbodig
            }
        }
        if teller.elapsed() > Duration::from_secs(2) {
            teller = Instant::now();
            status(rol, &naam, |s| {
                s.cot_in = cot_in;
                s.cot_uit = uit;
            });
        }
    }
    let nog = uitgang.len() + overloop.is_some() as usize;
    if let Some(w) = &wachtrij {
        w.verbonden.store(false, Ordering::Relaxed);
        // wat nog niet verstuurd was, vooraan in de opspaarrij (ouder dan alles wat nu nog binnenkomt)
        let mut rest = uitgang.neem_blijvend();
        rest.extend(overloop.take());
        rest.retain(|b| matches!(b, Bericht::Cot { .. }));
        if !rest.is_empty() {
            let mut r = w.rij.lock().unwrap();
            for b in rest.into_iter().rev() {
                r.push_front(b);
            }
            while r.len() > w.max {
                r.pop_front();
            }
        }
    } else if !uitgang.leeg() || overloop.is_some() {
        crate::metrics::lagged("federatie_niet_verstuurd", uitgang.neem_blijvend().len() as u64 + overloop.is_some() as u64);
    }
    if let Some(m) = &mumble {
        m.spiegel_weg(&naam);
    }
    if let Some((_, h)) = tunnel_poort {
        h.abort();
    }
    if !aangeboden.is_empty() {
        let a = app.clone();
        let _ = tokio::task::spawn_blocking(move || aangeboden.iter().for_each(|p| crate::video::pad_weg(&a, p))).await;
    }
    app.hub.unregister(id);
    status(rol, &naam, |s| {
        s.verbonden = false;
        s.cot_in = cot_in;
        s.cot_uit = uit;
    });
    tracing::info!("federation: connection to {naam} lost: {reden} ({cot_in} in, {uit} out, {} positions merged, {} still queued)", uitgang.vervangen, nog);
}

// ---------------- centrale kant: veldservers accepteren ----------------

async fn centraal_ws(State(app): State<Arc<App>>, Auth(u): Auth, ws: WebSocketUpgrade) -> Response {
    if !app.cfg.federatie.accepteren {
        return err(StatusCode::FORBIDDEN, "federatie staat uit op deze server");
    }
    if !u.is_admin() {
        return err(StatusCode::FORBIDDEN, "alleen met een API-token of beheerdersaccount");
    }
    ws.max_message_size(8 << 20).on_upgrade(move |sock| centraal(app, sock, u.username))
}

async fn centraal(app: Arc<App>, sock: WebSocket, wie: String) {
    let (mut w, mut r) = sock.split();
    // eerste bericht: Hallo met de naam van de veldserver
    let (naam, namen, cert_nodig) = match tokio::time::timeout(Duration::from_secs(15), r.next()).await {
        Ok(Some(Ok(AxMsg::Text(t)))) => match serde_json::from_str::<Bericht>(&t) {
            Ok(Bericht::Hallo { naam, versie, namen, cert_nodig }) => {
                tracing::info!("federation: field server {naam} (skirmtak {versie}, {wie}) checked in, names {namen:?}");
                (schoon(&naam), namen, cert_nodig)
            }
            _ => return,
        },
        _ => return,
    };
    let welkom = serde_json::to_string(&Bericht::Welkom { naam: app.cfg.hostname.clone() }).unwrap();
    if w.send(AxMsg::Text(welkom.into())).await.is_err() {
        return;
    }
    let namen: Vec<String> = namen.into_iter().filter(|n| !n.trim().is_empty()).take(16).collect();
    if cert_nodig && !namen.is_empty() {
        match app.ca.issue_server_for(&namen) {
            Ok((cert_pem, key_pem)) => {
                tracing::info!("federation: server certificate for {naam} ({namen:?})");
                let b = serde_json::to_string(&Bericht::ServerCert { namen: namen.clone(), cert_pem, key_pem }).unwrap();
                if w.send(AxMsg::Text(b.into())).await.is_err() {
                    return;
                }
            }
            Err(e) => tracing::warn!("federation: server certificate for {naam}: {e:#}"),
        }
    }
    let (tx_in, rx_in) = mpsc::channel::<Frame>(1024);
    let (tx_uit, mut rx_uit) = mpsc::channel::<Frame>(4096);
    let lezer = tokio::spawn(async move {
        while let Some(Ok(m)) = r.next().await {
            let f = match m {
                AxMsg::Text(t) => Frame::Tekst(t.to_string()),
                AxMsg::Binary(b) => Frame::Binair(b.to_vec()),
                AxMsg::Ping(_) | AxMsg::Pong(_) => Frame::Ping,
                AxMsg::Close(_) => break,
            };
            if tx_in.send(f).await.is_err() {
                break;
            }
        }
    });
    let schrijver = tokio::spawn(async move {
        while let Some(f) = rx_uit.recv().await {
            let m = match f {
                Frame::Tekst(t) => AxMsg::Text(t.into()),
                Frame::Binair(b) => AxMsg::Binary(b.into()),
                Frame::Ping => AxMsg::Ping(Vec::new().into()),
            };
            if w.send(m).await.is_err() {
                break;
            }
        }
        let _ = w.close().await;
    });
    // accounts: bij verbinden en daarna elke minuut als er iets veranderd is
    let (a2, tx2) = (app.clone(), tx_uit.clone());
    let accounts = tokio::spawn(async move {
        let mut vorige = String::new();
        loop {
            let a3 = a2.clone();
            if let Ok(Ok(b)) = tokio::task::spawn_blocking(move || accounts_bericht(&a3)).await {
                if b != vorige {
                    if tx2.send(Frame::Tekst(b.clone())).await.is_err() {
                        return;
                    }
                    vorige = b;
                }
            }
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
    koppel(app, naam, "veld", rx_in, tx_uit, None).await;
    accounts.abort();
    lezer.abort();
    schrijver.abort();
}

fn accounts_bericht(app: &App) -> anyhow::Result<String> {
    let gebruikers = app
        .db
        .users_met_hash()
        .into_iter()
        .map(|(username, hash, role, groups, active)| SyncGebruiker { username, hash, role, groups, active })
        .collect();
    let certs = app.db.certs(None);
    Ok(serde_json::to_string(&Bericht::Accounts { gebruikers, certs, ca_pem: app.ca.ca_pem.clone() })?)
}

/// Veldkant: accounts en certificaten van de centrale server overnemen. Accounts die centraal verdwenen zijn, gaan
/// hier ook weg (eigen accounts van de veldserver blijven staan). `true` = de CA is nieuw (herstart nodig).
fn accounts_overnemen(app: &App, gebruikers: &[SyncGebruiker], certs: &[skirmtak_api::CertRow], ca_pem: &str) -> anyhow::Result<bool> {
    use rusqlite::OptionalExtension;
    let p = app.ca.centraal_ca_path();
    let nieuw_ca = std::fs::read_to_string(&p).map(|o| o != ca_pem).unwrap_or(true);
    if nieuw_ca {
        std::fs::write(&p, ca_pem)?;
    }
    let mut namen = vec![];
    for g in gebruikers {
        if let Err(e) = app.db.sync_user(&g.username, &g.hash, &g.role, &g.groups, g.active) {
            tracing::warn!("federation: account {}: {e:#}", g.username);
            continue;
        }
        namen.push(g.username.clone());
    }
    let vorige: Vec<String> = app
        .db
        .met(|c| c.query_row("SELECT v FROM team_meta WHERE k = 'fed_gebruikers'", [], |r| r.get::<_, String>(0)).optional())
        .ok()
        .flatten()
        .and_then(|v| serde_json::from_str(&v).ok())
        .unwrap_or_default();
    for weg in vorige.iter().filter(|u| !namen.contains(u)) {
        tracing::info!("federation: account {weg} was deleted on the central server");
        let _ = app.db.delete_user(weg);
    }
    let lijst = serde_json::to_string(&namen)?;
    app.db.met(|c| c.execute("INSERT INTO team_meta (k, v) VALUES ('fed_gebruikers', ?1) ON CONFLICT(k) DO UPDATE SET v = ?1", [&lijst]))?;
    for c in certs {
        app.db.sync_cert(c)?;
    }
    tracing::info!("federation: {} accounts and {} certificates from the central server", namen.len(), certs.len());
    Ok(nieuw_ca)
}

/// Namen waarop de veldserver bereikbaar is (servercertificaat).
fn eigen_namen(app: &App) -> Vec<String> {
    let mut n = vec![app.cfg.hostname.clone()];
    n.extend(app.cfg.extra_names.iter().cloned());
    n
}

fn cert_nodig(app: &App) -> bool {
    let (c, k) = app.ca.fed_server_paths();
    let namen_ok = std::fs::read_to_string(c.with_extension("names")).map(|n| n == eigen_namen(app).join("\n")).unwrap_or(false);
    !(c.exists() && k.exists() && namen_ok && app.ca.centraal_ca_path().exists())
}

/// `true` = nieuw certificaat opgeslagen (herstart nodig).
fn servercert_opslaan(app: &App, namen: &[String], cert_pem: &str, key_pem: &str) -> anyhow::Result<bool> {
    if namen != eigen_namen(app).as_slice() {
        anyhow::bail!("certificate is for other names ({namen:?})");
    }
    let (c, k) = app.ca.fed_server_paths();
    // eerst de sleutel (alleen voor de eigenaar leesbaar)
    {
        use std::io::Write;
        #[cfg(unix)]
        use std::os::unix::fs::OpenOptionsExt;
        let mut o = std::fs::OpenOptions::new();
        o.write(true).create(true).truncate(true);
        #[cfg(unix)]
        o.mode(0o600);
        o.open(&k)?.write_all(key_pem.as_bytes())?;
    }
    std::fs::write(&c, cert_pem)?;
    std::fs::write(c.with_extension("names"), namen.join("\n"))?;
    tracing::info!("federation: saved server certificate from the central CA for {namen:?}");
    Ok(true)
}

fn herstarten(app: &Arc<App>, waarom: &str) {
    tracing::warn!("federation: {waarom}; restarting server in 2 s (reloading TLS)");
    let a = app.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        a.restart.notify_one();
    });
}

fn schoon(n: &str) -> String {
    let s: String = n.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')).take(32).collect();
    if s.is_empty() { "veld".into() } else { s.to_lowercase() }
}

// ---------------- veldkant: verbinden met de centrale server ----------------

pub fn spawn(app: Arc<App>) {
    let f = &app.cfg.federatie;
    if f.upstream.trim().is_empty() {
        return;
    }
    let w = Arc::new(Wachtrij { verbonden: AtomicBool::new(false), rij: Mutex::new(VecDeque::new()), max: f.wachtrij.max(100) });
    spawn_opsparen(app.clone(), w.clone());
    let naam = if f.naam.trim().is_empty() { schoon(&app.cfg.hostname) } else { schoon(&f.naam) };
    let w2 = w.clone();
    tokio::spawn(async move {
        let mut wacht = 2u64;
        loop {
            let begin = Instant::now();
            if let Err(e) = veld(&app, &naam, w.clone()).await {
                tracing::warn!("federation: {}: {e:#}", app.cfg.federatie.upstream);
                status("centraal", "centraal", |s| {
                    s.verbonden = false;
                    s.fout = Some(format!("{e:#}"));
                });
            }
            status("centraal", "centraal", |s| s.wachtrij = w.rij.lock().unwrap().len());
            if begin.elapsed() > Duration::from_secs(60) {
                wacht = 2;
            }
            tokio::time::sleep(Duration::from_secs(wacht)).await;
            wacht = (wacht * 2).min(30);
        }
    });
    // wachtrij-teller voor de webapp
    tokio::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_secs(3)).await;
            let n = w2.rij.lock().unwrap().len();
            status("centraal", "centraal", |s| s.wachtrij = n);
        }
    });
}

trait Io: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send {}
impl<T: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin + Send> Io for T {}

#[allow(deprecated)]
async fn open(url: &str) -> anyhow::Result<Box<dyn Io>> {
    let (tls, rest) = if let Some(r) = url.strip_prefix("wss://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("ws://") {
        (false, r)
    } else {
        anyhow::bail!("upstream moet met wss:// of ws:// beginnen");
    };
    let hostpoort = rest.split('/').next().unwrap_or(rest);
    let (host, poort) = match hostpoort.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => (h.to_string(), p.parse::<u16>()?),
        _ => (hostpoort.to_string(), if tls { 443 } else { 80 }),
    };
    let tcp = tokio::time::timeout(Duration::from_secs(15), tokio::net::TcpStream::connect((host.as_str(), poort))).await??;
    tcp.set_nodelay(true)?;
    if !tls {
        return Ok(Box::new(tcp));
    }
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let cfg = rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let naam = rustls::pki_types::ServerName::try_from(host)?;
    let s = tokio_rustls::TlsConnector::from(Arc::new(cfg)).connect(naam, tcp).await?;
    Ok(Box::new(s))
}

async fn veld(app: &Arc<App>, naam: &str, w: Arc<Wachtrij>) -> anyhow::Result<()> {
    use tokio_tungstenite::tungstenite::client::IntoClientRequest;
    use tokio_tungstenite::tungstenite::Message as TMsg;
    let f = &app.cfg.federatie;
    let url = f.upstream.trim();
    let io = open(url).await?;
    let mut req = url.into_client_request()?;
    req.headers_mut().insert("Authorization", format!("Bearer {}", f.token.trim()).parse()?);
    let cfg = tokio_tungstenite::tungstenite::protocol::WebSocketConfig::default().max_message_size(Some(8 << 20));
    let (ws, _) = tokio::time::timeout(Duration::from_secs(20), tokio_tungstenite::client_async_with_config(req, io, Some(cfg))).await??;
    let (mut wr, mut rd) = ws.split();
    let namen = eigen_namen(app);
    let nodig = app.cfg.federatie.accounts && cert_nodig(app);
    let hallo = Bericht::Hallo { naam: naam.to_string(), versie: env!("CARGO_PKG_VERSION").into(), namen, cert_nodig: nodig };
    wr.send(TMsg::Text(serde_json::to_string(&hallo)?.into())).await?;
    let centraal = match tokio::time::timeout(Duration::from_secs(15), rd.next()).await? {
        Some(Ok(TMsg::Text(t))) => match serde_json::from_str::<Bericht>(&t)? {
            Bericht::Welkom { naam } => naam,
            _ => anyhow::bail!("onverwacht antwoord"),
        },
        Some(Ok(m)) => anyhow::bail!("unexpected response: {m:?}"),
        Some(Err(e)) => return Err(e.into()),
        None => anyhow::bail!("verbinding gesloten"),
    };
    tracing::info!("federation: linked to {centraal} as {naam}");
    let (tx_in, rx_in) = mpsc::channel::<Frame>(1024);
    let (tx_uit, mut rx_uit) = mpsc::channel::<Frame>(4096);
    let lezer = tokio::spawn(async move {
        while let Some(Ok(m)) = rd.next().await {
            let f = match m {
                TMsg::Text(t) => Frame::Tekst(t.to_string()),
                TMsg::Binary(b) => Frame::Binair(b.to_vec()),
                TMsg::Ping(_) | TMsg::Pong(_) => Frame::Ping,
                TMsg::Close(_) => break,
                TMsg::Frame(_) => continue,
            };
            if tx_in.send(f).await.is_err() {
                break;
            }
        }
    });
    let schrijver = tokio::spawn(async move {
        while let Some(f) = rx_uit.recv().await {
            let m = match f {
                Frame::Tekst(t) => TMsg::Text(t.into()),
                Frame::Binair(b) => TMsg::Binary(b.into()),
                Frame::Ping => TMsg::Ping(Vec::new().into()),
            };
            if wr.send(m).await.is_err() {
                break;
            }
        }
        let _ = wr.close().await;
    });
    koppel(app.clone(), centraal, "centraal", rx_in, tx_uit, Some(w)).await;
    lezer.abort();
    schrijver.abort();
    anyhow::bail!("verbinding verbroken")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn berichten() {
        let b = Bericht::Cot { xml: "<event/>".into(), groepen: vec!["Blauw".into()], afzender: Some("viper".into()) };
        let s = serde_json::to_string(&b).unwrap();
        assert!(s.contains(r#""t":"cot""#));
        assert!(matches!(serde_json::from_str::<Bericht>(r#"{"t":"iets_nieuws","x":1}"#).unwrap(), Bericht::Onbekend));
        assert_eq!(schoon("Flipper One!"), "flipperone");
        let f = stem_frame(7, "viper", &[1, 2, 3]);
        assert_eq!(lees_stem(&f), Some((7, "viper".to_string(), &[1u8, 2, 3][..])));
        assert_eq!(lees_stem(&[2, 0]), None);
        let mut g = Gezien { set: HashSet::new(), rij: VecDeque::new() };
        assert!(g.nieuw("a") && !g.nieuw("a") && g.nieuw("b"));
    }

    fn test_app(naam: &str) -> Arc<App> {
        let dir = std::env::temp_dir().join(format!("skirmtak-fed-{naam}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut cfg = skirmtak_api::Config::default();
        cfg.data_dir = dir.clone();
        cfg.mumble.enabled = false;
        crate::make_app(cfg, dir.join("skirmtak.toml"), crate::db::Db::memory(), false).unwrap()
    }

    fn cot(uid: &str, lat: f64, chat: Option<&str>) -> String {
        match chat {
            None => format!(r#"<event version="2.0" uid="{uid}" type="a-f-G-U-C" how="m-g" time="2026-01-01T00:00:00Z" start="2026-01-01T00:00:00Z" stale="2099-01-01T00:00:00Z"><point lat="{lat}" lon="5" hae="0" ce="0" le="0"/><detail><contact callsign="{uid}"/><__group name="Blauw" role="Team Member"/></detail></event>"#),
            Some(t) => format!(r#"<event version="2.0" uid="GeoChat.{uid}.All.{t}" type="b-t-f" how="h-g-i-g-o" time="2026-01-01T00:00:00Z" start="2026-01-01T00:00:00Z" stale="2099-01-01T00:00:00Z"><point lat="0" lon="0" hae="0" ce="0" le="0"/><detail><__chat chatroom="All Chat Rooms" id="All Chat Rooms" senderCallsign="{uid}"/><remarks>{t}</remarks></detail></event>"#),
        }
    }

    fn publiceer(app: &App, xml: String) {
        let event = Event::parse(&xml).unwrap();
        app.hub.publish(Envelope { from: None, sender: None, groups: vec!["*".into()], event, xml: xml.into() });
    }

    /// Trage WAN: de uitgaande rij zit vol. De koppeling blijft inkomend werken, voegt posities samen en
    /// verliest geen chat; na herstel komt de laatste positie en elke chat aan.
    #[tokio::test]
    async fn trage_wan_houdt_de_lus_niet_op() {
        let app = test_app("wan");
        let (tx_in, rx_in) = mpsc::channel::<Frame>(16);
        let (tx_uit, mut rx_uit) = mpsc::channel::<Frame>(4);
        let k = tokio::spawn(koppel(app.clone(), "veld1".into(), "veld", rx_in, tx_uit, None));
        let wacht = || tokio::time::sleep(Duration::from_millis(20));
        wacht().await;
        for i in 0..200 {
            publiceer(&app, cot("A", 52.0 + i as f64 * 1e-4, None));
            if i % 20 == 0 {
                publiceer(&app, cot("A", 0.0, Some(&format!("chat{i}"))));
            }
            tokio::task::yield_now().await;
        }
        // inkomend blijft werken terwijl er niets uit kan
        let b = serde_json::to_string(&Bericht::Cot { xml: cot("Z", 53.0, None), groepen: vec!["*".into()], afzender: None }).unwrap();
        tx_in.send(Frame::Tekst(b)).await.unwrap();
        tokio::time::timeout(Duration::from_secs(3), async {
            while !app.hub.snapshot(&["*".into()]).iter().any(|c| c.uid == "Z") { wacht().await }
        }).await.expect("inkomend bericht verwerkt ondanks volle uitgaande rij");
        // WAN herstelt: alles leeglezen
        let mut chats = vec![];
        let (mut posities, mut laatste_a) = (0, String::new());
        while let Ok(Some(f)) = tokio::time::timeout(Duration::from_millis(300), rx_uit.recv()).await {
            let Frame::Tekst(t) = f else { continue };
            if let Ok(Bericht::Cot { xml, .. }) = serde_json::from_str::<Bericht>(&t) {
                let e = Event::parse(&xml).unwrap();
                if e.chat.is_some() { chats.push(e.remarks) } else if e.uid == "A" { posities += 1; laatste_a = xml }
            }
        }
        assert_eq!(chats, (0..200).step_by(20).map(|i| format!("chat{i}")).collect::<Vec<_>>(), "alle chats, op volgorde");
        assert!(laatste_a.contains(&format!(r#"lat="{}""#, 52.0 + 199.0 * 1e-4)), "laatste positie van A komt aan");
        assert!(posities < 200, "posities samengevoegd ({posities})");
        k.abort();
    }
}
