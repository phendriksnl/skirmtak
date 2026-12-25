//! Ingebouwde Mumble-server: spraak voor de spelers (Mumla op Android, Mumble op iOS/desktop, of de
//! Mumble-plugin naast ATAK). Inloggen met het skirmtak-account.
//!
//! - Kanalen: de vaste kanalen (bijv. "Algemeen"), "Commandopost" (beheer en `*`), één per groep (alleen voor
//!   leden en `*`), en onder "PMR446" één per PMR-kanaal. In een PMR-kanaal zit een bot die de live ontvangen
//!   portofoonaudio uitzendt (Opus); een beheerder kan per lokaal kanaal spraak toestaan.
//! - "Meeluisteren" (Mumble 1.4+): vanuit je teamkanaal ook een PMR-kanaal volgen.
//! - Spraak gaat versleuteld over UDP (zelfde poort als TCP, OCB2-AES128, zie `crypt.rs` en `udp.rs`) als de
//!   client dat kan; anders getunneld over de TLS-verbinding (`UDPTunnel`). Met `udp = false` sturen we geen
//!   `CryptSetup`, dan gebruiken Mumble en Mumla vanzelf alleen TCP (werkt door elke NAT/4G-verbinding).

pub mod crypt;
pub mod proto;
mod udp;

use crate::db::Db;
use crate::pmr::Audio;
use skirmtak_api::i18n::{vertaal, vertaalf};
use skirmtak_api::{MumbleGebruiker, MumbleKanaal, MumbleStatus};
use prost::Message;
use proto::*;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::sync::{broadcast, mpsc};

const MAX_BERICHT: usize = 1 << 20;
const OPUS_FRAME: usize = 160; // 20 ms bij 8 kHz
const MAX_GEBRUIKERS: u32 = 200;

#[derive(Debug, Clone, PartialEq)]
enum Toegang {
    Iedereen,
    Groep(String),
    Beheer,
    Pmr(u8),
}

#[derive(Debug, Clone)]
struct Kanaal {
    id: u32,
    parent: Option<u32>,
    naam: String,
    beschrijving: String,
    toegang: Toegang,
    positie: i32,
    /// PMR-kanaal waarin praten = uitzenden op de portofoon.
    zend: bool,
    alleen_luisteren: bool,
    /// Federatie: kanaal van een veldserver (node, kanaal-id daar; `u32::MAX` = "Veld <node>" zelf).
    spiegel: Option<(String, u32)>,
}

/// Spraak voor de federatie: in welk kanaal, wie, en de Opus-body zoals de client hem stuurde.
#[derive(Clone, Debug)]
pub struct Stem {
    pub kanaal: u32,
    pub spreker: String,
    pub body: Arc<[u8]>,
}

/// Kanaal zoals de federatie het doorgeeft.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct KanaalInfo {
    pub id: u32,
    pub parent: Option<u32>,
    pub naam: String,
    /// `iedereen`, `beheer`, `groep:<naam>` of `pmr` (alleen luisteren).
    pub toegang: String,
}

/// Spraak uit het zendkanaal, voor de PMR-zender (Opus, zoals de client hem stuurde).
pub struct ZendPakket {
    pub sessie: u32,
    pub naam: String,
    pub opus: Vec<u8>,
    pub einde: bool,
}

struct Sessie {
    naam: String,
    groepen: Vec<String>,
    beheer: bool,
    /// Rol kijker: alleen luisteren (openbare en PMR-kanalen).
    kijker: bool,
    kanaal: u32,
    self_mute: bool,
    self_deaf: bool,
    luistert: BTreeSet<u32>,
    /// `None` = bot (PMR).
    tx: Option<mpsc::Sender<Arc<[u8]>>>,
    praat: Option<Instant>,
    /// Federatie: virtuele spreker van een andere server (naam van die server).
    virtueel: Option<String>,
    /// Spraakpakketten: ontvangen, doorgestuurd (naar ≥1 luisteraar), en waarom de rest niet (voor het logboek).
    spraak_in: u32,
    spraak_door: u32,
    spraak_weg: std::collections::BTreeMap<&'static str, u32>,
    /// UDP-spraak van deze client (leeg voor bots en virtuele sprekers).
    udp: udp::UdpStaat,
}

#[derive(Default)]
struct State {
    kanalen: Vec<Kanaal>,
    sessies: HashMap<u32, Sessie>,
    volgende: u32,
    /// PMR-kanaalnummer → (Mumble-kanaal, bot-sessie)
    pmr: HashMap<u8, (u32, u32)>,
}

pub struct Mumble {
    pub cfg: skirmtak_api::Mumble,
    db: Db,
    state: Mutex<State>,
    zend: Option<std::sync::mpsc::Sender<ZendPakket>>,
    zend_rx: Mutex<Option<std::sync::mpsc::Receiver<ZendPakket>>>,
    stemmen: broadcast::Sender<Stem>,
    /// Teksten voor de clients (kanalen, meldingen) in het Engels (`language` van de server).
    en: bool,
    /// UDP-socket voor spraak (alleen als `udp` aan staat en de bind lukte).
    udp: std::sync::OnceLock<Arc<tokio::net::UdpSocket>>,
}

fn mag_in(s: &Sessie, k: &Kanaal) -> bool {
    match &k.toegang {
        Toegang::Iedereen | Toegang::Pmr(_) => true,
        Toegang::Groep(g) => s.groepen.iter().any(|x| x == g || x == "*"),
        Toegang::Beheer => s.beheer || s.groepen.iter().any(|x| x == "*"),
    }
}

fn rechten(s: &Sessie, k: &Kanaal) -> u32 {
    use perm::*;
    if !mag_in(s, k) {
        TRAVERSE
    } else if s.kijker || k.alleen_luisteren {
        TRAVERSE | ENTER | TEXT_MESSAGE | LISTEN
    } else {
        TRAVERSE | ENTER | SPEAK | WHISPER | TEXT_MESSAGE | LISTEN
    }
}

fn pmr_mhz(ch: u8) -> f64 {
    446.00625 + (ch as f64 - 1.0) * 0.0125
}

impl Mumble {
    /// `pmr_kanalen`: de PMR-kanalen die de ontvanger aanbiedt (leeg = geen PMR in Mumble).
    pub fn new(cfg: skirmtak_api::Mumble, db: Db, pmr_kanalen: &[u8], en: bool) -> Arc<Mumble> {
        Self::met_zender(cfg, db, pmr_kanalen, None, en)
    }

    /// Zoals `new`, en in PMR-kanaal `zend` gaat wat je zegt de portofoon in (zie `zend_ontvanger`).
    /// Ingebouwde standaardteksten (kanaal "Algemeen", het welkomstbericht) volgen `en`; zelf ingestelde niet.
    pub fn met_zender(mut cfg: skirmtak_api::Mumble, db: Db, pmr_kanalen: &[u8], zend: Option<u8>, en: bool) -> Arc<Mumble> {
        let standaard = skirmtak_api::Mumble::default();
        if cfg.welcome == standaard.welcome {
            cfg.welcome = vertaal(en, "Welkom bij SkirmTAK. Kies je teamkanaal; onder PMR446 hoor je de portofoons live mee.").to_string();
        }
        for k in cfg.kanalen.iter_mut().filter(|k| *k == "Algemeen") {
            *k = vertaal(en, "Algemeen").to_string();
        }
        let mut st = State { volgende: 1, ..Default::default() };
        let mut id = 0;
        let mut nieuw = |st: &mut State, parent: Option<u32>, naam: &str, beschrijving: String, toegang: Toegang, positie: i32| {
            let z = matches!(toegang, Toegang::Pmr(c) if Some(c) == zend);
            let alleen_luisteren = matches!(toegang, Toegang::Pmr(_)) && !z && !cfg.pmr_spreken;
            st.kanalen.push(Kanaal { id, parent, naam: naam.to_string(), beschrijving, toegang, positie, zend: z, alleen_luisteren, spiegel: None });
            id += 1;
            id - 1
        };
        nieuw(&mut st, None, "SkirmTAK", String::new(), Toegang::Iedereen, 0);
        for (i, k) in cfg.kanalen.iter().enumerate() {
            nieuw(&mut st, Some(0), k, String::new(), Toegang::Iedereen, i as i32);
        }
        if cfg.commandopost {
            nieuw(&mut st, Some(0), vertaal(en, "Commandopost"), vertaal(en, "Alleen beheerders en groep *").into(), Toegang::Beheer, 50);
        }
        if cfg.groep_kanalen {
            let groepen: BTreeSet<String> =
                db.users().into_iter().flat_map(|u| u.groups).filter(|g| g != "*" && g != "__ANON__" && !g.is_empty()).collect();
            for g in groepen {
                nieuw(&mut st, Some(0), &format!("Team {g}"), vertaalf(en, "Alleen groep {} (en *)", &[&g]), Toegang::Groep(g.clone()), 100);
            }
        }
        if cfg.pmr_kanalen && !pmr_kanalen.is_empty() {
            let ouder = nieuw(&mut st, Some(0), "PMR446", vertaal(en, "Live portofoonverkeer van de PMR-ontvanger").into(), Toegang::Iedereen, 200);
            for &ch in pmr_kanalen {
                let k = nieuw(
                    &mut st,
                    Some(ouder),
                    &format!("PMR {ch}"),
                    if Some(ch) == zend {
                        vertaalf(en, "PMR446 kanaal {} ({} MHz), live van de portofoon. Praten (push-to-talk) = uitzenden op de portofoon.", &[&ch, &format!("{:.5}", pmr_mhz(ch))])
                    } else {
                        vertaalf(en, "PMR446 kanaal {} ({} MHz), live van de SDR.", &[&ch, &format!("{:.5}", pmr_mhz(ch))])
                    },
                    Toegang::Pmr(ch),
                    ch as i32,
                );
                let sessie = st.volgende;
                st.volgende += 1;
                st.sessies.insert(
                    sessie,
                    Sessie {
                        naam: format!("📻 PMR {ch}"),
                        groepen: vec![],
                        beheer: false,
                        kijker: false,
                        kanaal: k,
                        self_mute: false,
                        self_deaf: true,
                        luistert: BTreeSet::new(),
                        tx: None,
                        praat: None,
                        virtueel: None,
                        spraak_in: 0,
                        spraak_door: 0,
                        spraak_weg: Default::default(),
                        udp: Default::default(),
                    },
                );
                st.pmr.insert(ch, (k, sessie));
            }
        }
        let (ztx, zrx) = match zend.filter(|c| st.pmr.contains_key(c)) {
            Some(_) => {
                let (a, b) = std::sync::mpsc::channel();
                (Some(a), Some(b))
            }
            None => (None, None),
        };
        let (stemmen, _) = broadcast::channel(512);
        Arc::new(Mumble { cfg, db, state: Mutex::new(st), zend: ztx, zend_rx: Mutex::new(zrx), stemmen, en, udp: Default::default() })
    }

    /// Spraak uit het zendkanaal (één keer op te halen, door de PMR-zender).
    pub fn zend_ontvanger(&self) -> Option<std::sync::mpsc::Receiver<ZendPakket>> {
        self.zend_rx.lock().unwrap().take()
    }

    pub fn status(&self) -> MumbleStatus {
        let st = self.state.lock().unwrap();
        let kanalen = st
            .kanalen
            .iter()
            .map(|k| {
                let mut gebruikers: Vec<MumbleGebruiker> = st
                    .sessies
                    .values()
                    .filter(|s| s.kanaal == k.id)
                    .map(|s| MumbleGebruiker {
                        naam: s.naam.clone(),
                        praat: s.praat.is_some_and(|t| t.elapsed() < Duration::from_millis(600)),
                        mute: s.self_mute,
                        deaf: s.self_deaf && s.tx.is_some(),
                        bot: s.tx.is_none(),
                    })
                    .collect();
                gebruikers.sort_by(|a, b| a.naam.cmp(&b.naam));
                MumbleKanaal {
                    id: k.id,
                    parent: k.parent,
                    naam: k.naam.clone(),
                    pmr: if let Toegang::Pmr(c) = k.toegang { (k.spiegel.is_none()).then_some(c) } else { None },
                    pmr_spreken: (matches!(k.toegang, Toegang::Pmr(_)) && k.spiegel.is_none()).then_some(!k.alleen_luisteren),
                    pmr_zender: k.zend,
                    gebruikers,
                }
            })
            .collect();
        MumbleStatus { enabled: true, listen: self.cfg.listen.clone(), kanalen, ..Default::default() }
    }

    /// Tijdelijke instelling per lokaal PMR-kanaal, inclusief de eventuele zender.
    pub fn set_pmr_spreken(&self, kanaal: u32, aan: bool) -> bool {
        let mut st = self.state.lock().unwrap();
        let Some(k) = st.kanalen.iter_mut().find(|k| k.id == kanaal && k.spiegel.is_none() && matches!(k.toegang, Toegang::Pmr(_))) else {
            return false;
        };
        if k.alleen_luisteren != aan {
            return true;
        }
        k.alleen_luisteren = !aan;
        let k = k.clone();
        for (&id, s) in &st.sessies {
            let Some(tx) = &s.tx else { continue };
            let p = PermissionQuery { channel_id: Some(kanaal), permissions: Some(rechten(s, &k)), flush: None };
            let _ = tx.try_send(Arc::from(msg(t::PERMISSION_QUERY, &p)));
            if s.kanaal == kanaal {
                let us = UserState { session: Some(id), suppress: Some(!aan || s.kijker), ..Default::default() };
                Self::naar_iedereen(&st, &Arc::from(msg(t::USER_STATE, &us)));
            }
        }
        true
    }

    /// Admin-actie: verplaats een verbonden speler naar een ander spraakkanaal.
    pub fn admin_move(&self, naam: &str, channel_id: u32) -> bool {
        let mut st = self.state.lock().unwrap();
        if !st.kanalen.iter().any(|k| k.id == channel_id) {
            return false;
        }
        let Some((&sid, _)) = st.sessies.iter().find(|(_, s)| s.tx.is_some() && s.naam.eq_ignore_ascii_case(naam)) else {
            return false;
        };
        if let Some(s) = st.sessies.get_mut(&sid) {
            s.kanaal = channel_id;
        }
        if let Some(us) = Self::user_state(&st, sid, self.en) {
            let m: Arc<[u8]> = Arc::from(msg(t::USER_STATE, &us));
            Self::naar_iedereen(&st, &m);
        }
        true
    }

    /// Admin-actie: zet mute/deafen van een verbonden speler.
    pub fn admin_mute(&self, naam: &str, mute: bool, deaf: bool) -> bool {
        let mut st = self.state.lock().unwrap();
        let Some((&sid, _)) = st.sessies.iter().find(|(_, s)| s.tx.is_some() && s.naam.eq_ignore_ascii_case(naam)) else {
            return false;
        };
        if let Some(s) = st.sessies.get_mut(&sid) {
            s.self_deaf = deaf;
            s.self_mute = mute || deaf;
        }
        if let Some(us) = Self::user_state(&st, sid, self.en) {
            let m: Arc<[u8]> = Arc::from(msg(t::USER_STATE, &us));
            Self::naar_iedereen(&st, &m);
        }
        true
    }

    /// Admin-actie: kick een verbonden speler uit spraak.
    pub fn admin_kick(&self, naam: &str) -> bool {
        let mut st = self.state.lock().unwrap();
        let Some((&sid, _)) = st.sessies.iter().find(|(_, s)| s.tx.is_some() && s.naam.eq_ignore_ascii_case(naam)) else {
            return false;
        };
        let removed = st.sessies.remove(&sid);
        if removed.is_some() {
            let rm = UserRemove { session: sid, actor: None, reason: Some("door beheerder verwijderd".into()) };
            let m: Arc<[u8]> = Arc::from(msg(t::USER_REMOVE, &rm));
            Self::naar_iedereen(&st, &m);
            true
        } else {
            false
        }
    }

    fn channel_state(k: &Kanaal) -> ChannelState {
        ChannelState {
            channel_id: Some(k.id),
            parent: k.parent,
            name: Some(k.naam.clone()),
            description: (!k.beschrijving.is_empty()).then(|| k.beschrijving.clone()),
            temporary: Some(false),
            position: Some(k.positie),
            is_enter_restricted: Some(matches!(k.toegang, Toegang::Groep(_) | Toegang::Beheer)),
            can_enter: None,
        }
    }

    fn user_state(st: &State, id: u32, en: bool) -> Option<UserState> {
        let s = st.sessies.get(&id)?;
        let pmr = st.kanalen.iter().find(|k| k.id == s.kanaal).is_some_and(|k| k.alleen_luisteren);
        Some(UserState {
            session: Some(id),
            name: Some(s.naam.clone()),
            channel_id: Some(s.kanaal),
            self_mute: Some(s.self_mute),
            self_deaf: Some(s.self_deaf),
            // in een PMR-kanaal praten alleen de bots; kijkers praten nergens
            suppress: Some((pmr || s.kijker) && s.tx.is_some()),
            comment: match (&s.virtueel, s.tx.is_none()) {
                (Some(n), _) => Some(vertaalf(en, "Via de federatie, van {}", &[n])),
                (None, true) => Some(vertaal(en, "Live PMR446 van de SDR-ontvanger van SkirmTAK").to_string()),
                _ => None,
            },
            listening_channel_add: s.luistert.iter().copied().collect(),
            ..Default::default()
        })
    }

    fn naar_iedereen(st: &State, data: &Arc<[u8]>) {
        for s in st.sessies.values() {
            if let Some(tx) = &s.tx {
                let _ = tx.try_send(data.clone());
            }
        }
    }

    // ---------------- verbindingen ----------------

    pub async fn serve(self: Arc<Self>, addr: String, tls: Arc<rustls::ServerConfig>) -> anyhow::Result<()> {
        let l = tokio::net::TcpListener::bind(&addr).await?;
        // UDP op hetzelfde adres en dezelfde poort; lukt dat niet, dan alleen de TCP-tunnel
        let udp = self.cfg.udp && self.start_udp(l.local_addr()?).await.is_some();
        tracing::info!("Mumble on {addr} ({})", if udp { "TCP + UDP voice" } else { "TCP, voice tunneled" });
        let acceptor = tokio_rustls::TlsAcceptor::from(tls);
        loop {
            let (s, peer) = l.accept().await?;
            let _ = s.set_nodelay(true);
            let me = self.clone();
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                match tokio::time::timeout(Duration::from_secs(15), acceptor.accept(s)).await {
                    Ok(Ok(tls)) => {
                        if let Err(e) = me.verbinding(tls, peer).await {
                            tracing::debug!("Mumble {peer}: {e:#}");
                        }
                    }
                    Ok(Err(e)) => tracing::debug!("Mumble {peer}: TLS: {e}"),
                    Err(_) => tracing::debug!("Mumble {peer}: TLS handshake timed out"),
                }
            });
        }
    }

    async fn verbinding<S>(self: &Arc<Self>, stream: S, peer: std::net::SocketAddr) -> anyhow::Result<()>
    where
        S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Send + 'static,
    {
        let (mut r, mut w) = tokio::io::split(stream);
        let (tx, mut rx) = mpsc::channel::<Arc<[u8]>>(1024);
        let schrijver = tokio::spawn(async move {
            while let Some(b) = rx.recv().await {
                if w.write_all(&b).await.is_err() {
                    break;
                }
            }
            let _ = w.shutdown().await;
        });
        let stuur = |b: Vec<u8>| {
            let _ = tx.try_send(Arc::from(b));
        };
        stuur(msg(
            t::VERSION,
            &Version {
                version_v1: Some(0x0001_0400),
                version_v2: Some((1u64 << 48) | (4u64 << 32)),
                release: Some(format!("SkirmTAK {}", env!("CARGO_PKG_VERSION"))),
                os: Some("Linux".into()),
                os_version: None,
            },
        ));
        // inloggen
        let auth = loop {
            let (typ, body) = tokio::time::timeout(Duration::from_secs(20), lees(&mut r)).await??;
            if typ == t::AUTHENTICATE {
                break Authenticate::decode(&body[..])?;
            }
        };
        let naam = auth.username.clone().unwrap_or_default().trim().to_string();
        let pw = auth.password.clone().unwrap_or_default();
        // wachtwoord (naam zoals getypt of in kleine letters; iOS zet vaak een hoofdletter vooraan) of koppelcode
        let user = self
            .db
            .verify(&naam, &pw)
            .or_else(|| self.db.verify(&naam.to_lowercase(), &pw))
            .or_else(|| self.db.koppelcode_user(&pw).filter(|u| u.username.eq_ignore_ascii_case(&naam)))
            .filter(|u| u.active);
        let Some(user) = user else {
            tracing::warn!("Mumble {peer}: login as {naam:?} rejected");
            stuur(msg(
                t::REJECT,
                &Reject { r#type: Some(3), reason: Some(vertaal(self.en, "Onbekende gebruiker of fout wachtwoord. Gebruik je SkirmTAK-callsign en -wachtwoord.").into()) },
            ));
            drop(tx);
            let _ = schrijver.await;
            return Ok(());
        };
        let id = self.aanmelden(&user, tx.clone(), peer.ip());
        tracing::info!("Mumble: {} connected from {peer} (session {id})", user.username);
        let r2 = self.lus(id, &mut r, &tx).await;
        self.afmelden(id);
        tracing::info!("Mumble: {} disconnected", user.username);
        drop(tx);
        schrijver.abort();
        r2
    }

    fn aanmelden(&self, user: &skirmtak_api::User, tx: mpsc::Sender<Arc<[u8]>>, peer: std::net::IpAddr) -> u32 {
        let mut st = self.state.lock().unwrap();
        // dezelfde gebruiker opnieuw: oude sessie eruit
        let oud: Vec<u32> = st.sessies.iter().filter(|(_, s)| s.tx.is_some() && s.naam == user.username).map(|(i, _)| *i).collect();
        for o in oud {
            st.sessies.remove(&o);
            let m: Arc<[u8]> = Arc::from(msg(t::USER_REMOVE, &UserRemove { session: o, actor: None, reason: Some(vertaal(self.en, "opnieuw verbonden").into()) }));
            Self::naar_iedereen(&st, &m);
        }
        // kanalen voor nieuwe groepen
        if self.cfg.groep_kanalen && !user.is_viewer() {
            for g in user.groups.iter().filter(|g| *g != "*" && *g != "__ANON__") {
                if !st.kanalen.iter().any(|k| k.toegang == Toegang::Groep(g.clone())) {
                    let id = st.kanalen.iter().map(|k| k.id).max().unwrap_or(0) + 1;
                    let k = Kanaal { id, parent: Some(0), naam: format!("Team {g}"), beschrijving: vertaalf(self.en, "Alleen groep {} (en *)", &[g]), toegang: Toegang::Groep(g.clone()), positie: 100, zend: false, alleen_luisteren: false, spiegel: None };
                    let m: Arc<[u8]> = Arc::from(msg(t::CHANNEL_STATE, &Self::channel_state(&k)));
                    Self::naar_iedereen(&st, &m);
                    st.kanalen.push(k);
                }
            }
        }
        let id = st.volgende;
        st.volgende += 1;
        let start = st.kanalen.iter().find(|k| k.parent == Some(0) && k.toegang == Toegang::Iedereen).map(|k| k.id).unwrap_or(0);
        let udp = udp::UdpStaat::nieuw(peer, self.udp.get().is_some());
        let mut uit: Vec<u8> = vec![];
        // CryptSetup alleen met UDP: zonder dit bericht kiezen Mumble en Mumla zelf voor de TCP-tunnel
        if let Some(c) = &udp.crypt {
            uit.extend(msg(
                t::CRYPT_SETUP,
                &CryptSetup { key: Some(c.sleutel().to_vec()), client_nonce: Some(c.decrypt_iv.to_vec()), server_nonce: Some(c.encrypt_iv.to_vec()) },
            ));
        }
        uit.extend(msg(t::CODEC_VERSION, &CodecVersion { alpha: -2147483637, beta: 0, prefer_alpha: true, opus: Some(true) }));
        for k in &st.kanalen {
            uit.extend(msg(t::CHANNEL_STATE, &Self::channel_state(k)));
        }
        for s in st.sessies.keys() {
            if let Some(u) = Self::user_state(&st, *s, self.en) {
                uit.extend(msg(t::USER_STATE, &u));
            }
        }
        let _ = tx.try_send(Arc::from(uit));
        st.sessies.insert(
            id,
            Sessie {
                naam: user.username.clone(),
                groepen: if user.is_viewer() { vec![] } else { user.groups.clone() },
                beheer: user.is_admin(),
                kijker: user.is_viewer(),
                kanaal: start,
                self_mute: false,
                self_deaf: false,
                luistert: BTreeSet::new(),
                tx: Some(tx.clone()),
                praat: None,
                virtueel: None,
                spraak_in: 0,
                spraak_door: 0,
                spraak_weg: Default::default(),
                udp,
            },
        );
        if let Some(u) = Self::user_state(&st, id, self.en) {
            let m: Arc<[u8]> = Arc::from(msg(t::USER_STATE, &u));
            Self::naar_iedereen(&st, &m);
        }
        let s = &st.sessies[&id];
        let root = rechten(s, &st.kanalen[0]);
        let mut uit = msg(
            t::SERVER_SYNC,
            &ServerSync { session: Some(id), max_bandwidth: Some(self.cfg.max_bandwidth), welcome_text: Some(self.cfg.welcome.clone()), permissions: Some(root as u64) },
        );
        uit.extend(msg(
            t::SERVER_CONFIG,
            &ServerConfig {
                max_bandwidth: Some(self.cfg.max_bandwidth),
                welcome_text: None,
                allow_html: Some(true),
                message_length: Some(5000),
                image_message_length: Some(0),
                max_users: Some(MAX_GEBRUIKERS),
            },
        ));
        let _ = tx.try_send(Arc::from(uit));
        id
    }

    fn afmelden(&self, id: u32) {
        let mut st = self.state.lock().unwrap();
        if let Some(s) = st.sessies.remove(&id) {
            tracing::info!("Mumble: {} voice: {} packets received, {} forwarded, dropped: {:?}", s.naam, s.spraak_in, s.spraak_door, s.spraak_weg);
            let m: Arc<[u8]> = Arc::from(msg(t::USER_REMOVE, &UserRemove { session: id, actor: None, reason: None }));
            Self::naar_iedereen(&st, &m);
        }
    }

    async fn lus<R: AsyncRead + Unpin>(&self, id: u32, r: &mut R, tx: &mpsc::Sender<Arc<[u8]>>) -> anyhow::Result<()> {
        loop {
            // Mumble pingt elke 5 s; na 60 s stilte is de verbinding dood
            let (typ, body) = tokio::time::timeout(Duration::from_secs(60), lees(r)).await??;
            if !self.state.lock().unwrap().sessies.contains_key(&id) {
                return Ok(()); // vervangen door een nieuwe verbinding
            }
            match typ {
                t::PING => {
                    let p = Ping::decode(&body[..]).unwrap_or_default();
                    let _ = tx.try_send(Arc::from(msg(t::PING, &Ping { timestamp: p.timestamp, tcp_packets: None })));
                }
                t::UDP_TUNNEL => self.spraak(id, &body, false),
                t::CRYPT_SETUP => self.crypt_setup(id, CryptSetup::decode(&body[..])?),
                t::USER_STATE => self.user_state_van_client(id, UserState::decode(&body[..])?),
                t::TEXT_MESSAGE => self.tekst(id, TextMessage::decode(&body[..])?),
                t::PERMISSION_QUERY => {
                    let q = PermissionQuery::decode(&body[..])?;
                    let st = self.state.lock().unwrap();
                    let k = q.channel_id.unwrap_or(0);
                    if let (Some(s), Some(kan)) = (st.sessies.get(&id), st.kanalen.iter().find(|c| c.id == k)) {
                        let p = PermissionQuery { channel_id: Some(k), permissions: Some(rechten(s, kan)), flush: None };
                        let _ = tx.try_send(Arc::from(msg(t::PERMISSION_QUERY, &p)));
                    }
                }
                t::CHANNEL_STATE => {
                    let p = PermissionDenied { r#type: Some(0), reason: Some(vertaal(self.en, "Kanalen worden door de server beheerd.").into()), ..Default::default() };
                    let _ = tx.try_send(Arc::from(msg(t::PERMISSION_DENIED, &p)));
                }
                _ => {}
            }
        }
    }

    /// Spraakpakket van client `id` (legacy-formaat, onversleuteld): getunneld over TCP of (`via_udp`) over UDP.
    /// Beide wegen gaan door dezelfde routering.
    fn spraak(&self, id: u32, p: &[u8], via_udp: bool) {
        // Mumla/Humla enableForceTCP(): protobuf UDPTunnel { packet: [0; 3] }.
        // Dit signaal is geen CELT-spraakpakket: de client wil alles over TCP, dus ook wij sturen niet meer via UDP.
        if !via_udp && p == [0x0a, 0x03, 0, 0, 0] {
            tracing::debug!("Mumble: session {id} requested TCP tunneling");
            if let Some(s) = self.state.lock().unwrap().sessies.get_mut(&id) {
                s.udp.tunnelt();
            }
            return;
        }
        let Some((codec, doel, rest)) = parse_voice(p) else { return };
        let mut st = self.state.lock().unwrap();
        if codec == VOICE_PING {
            // terug langs de weg waarlangs hij kwam: zo merkt de client of UDP werkt
            if let Some(s) = st.sessies.get_mut(&id) {
                if via_udp {
                    self.udp_stuur(s, p);
                } else if let Some(tx) = &s.tx {
                    let _ = tx.try_send(Arc::from(frame(t::UDP_TUNNEL, p)));
                }
            }
            return;
        }
        if !via_udp {
            // spraak door de tunnel: de client vindt UDP niet betrouwbaar (zoals murmur: aiUdpFlag = 0)
            if let Some(s) = st.sessies.get_mut(&id) {
                s.udp.tunnelt();
            }
        }
        let weg = |st: &mut State, r: &'static str| {
            if let Some(s) = st.sessies.get_mut(&id) {
                s.spraak_in += 1;
                let n = s.spraak_weg.entry(r).or_insert(0);
                *n += 1;
                if *n == 1 {
                    tracing::info!("Mumble: voice from {} not forwarded: {r}", s.naam);
                }
            }
        };
        if codec != VOICE_OPUS {
            weg(&mut st, if codec == 0 { "codec 0 (CELT of protobuf-spraak van Mumble 1.5)" } else { "codec niet opus" });
            return;
        }
        let Some(me) = st.sessies.get(&id) else { return };
        let kanaal = me.kanaal;
        let kan = st.kanalen.iter().find(|k| k.id == kanaal);
        let pmr = kan.is_some_and(|k| k.alleen_luisteren);
        let zend = kan.is_some_and(|k| k.zend);
        if me.self_mute || me.kijker || pmr {
            let r = if me.self_mute { "zelf gedempt" } else if me.kijker { "kijker" } else { "PMR-kanaal (alleen luisteren)" };
            weg(&mut st, r);
            return;
        }
        if zend && doel == 0 {
            if let (Some(z), Some((opus, einde))) = (&self.zend, opus_data(rest)) {
                let _ = z.send(ZendPakket { sessie: id, naam: me.naam.clone(), opus: opus.to_vec(), einde });
            }
        }
        let uit = voice_out(codec, 0, id, rest);
        if doel == 31 {
            // loopback (testen in de client)
            if let Some(s) = st.sessies.get_mut(&id) {
                self.stuur_spraak(s, &uit, &mut None);
            }
            return;
        }
        if doel != 0 {
            weg(&mut st, "fluisteren (doel ≠ 0)");
            return; // fluisteren naar doelen: (nog) niet
        }
        let n = self.naar_kanaal(&mut st, kanaal, Some(id), &uit);
        if let Some(me) = st.sessies.get(&id) {
            let _ = self.stemmen.send(Stem { kanaal, spreker: me.naam.clone(), body: Arc::from(rest) });
        }
        if n == 0 {
            weg(&mut st, "geen beschikbare luisteraar of wachtrij vol");
        } else if let Some(me) = st.sessies.get_mut(&id) {
            me.praat = Some(Instant::now());
            me.spraak_in += 1;
            me.spraak_door += 1;
            if me.spraak_door == 1 {
                tracing::info!("Mumble: {} talking to {n} listener(s)", me.naam);
            }
        }
    }

    /// Spraakpakket (legacy, onversleuteld) naar iedereen in `kanaal` of die meeluistert, behalve `behalve` en
    /// wie zichzelf doof heeft gezet. Per luisteraar via UDP of door de tunnel (zie `stuur_spraak`).
    fn naar_kanaal(&self, st: &mut State, kanaal: u32, behalve: Option<u32>, pakket: &[u8]) -> usize {
        let mut tunnel = None;
        let mut n = 0;
        for (sid, s) in st.sessies.iter_mut() {
            if Some(*sid) == behalve || s.self_deaf {
                continue;
            }
            if (s.kanaal == kanaal || s.luistert.contains(&kanaal)) && self.stuur_spraak(s, pakket, &mut tunnel) {
                n += 1;
            }
        }
        n
    }

    fn weiger(st: &State, id: u32, kanaal: u32, perm: u32, reden: &str) {
        if let Some(t) = st.sessies.get(&id).and_then(|s| s.tx.as_ref()) {
            let p = PermissionDenied { permission: Some(perm), channel_id: Some(kanaal), session: Some(id), reason: Some(reden.into()), r#type: Some(1) };
            let _ = t.try_send(Arc::from(msg(t::PERMISSION_DENIED, &p)));
        }
    }

    fn user_state_van_client(&self, id: u32, u: UserState) {
        let mut st = self.state.lock().unwrap();
        if u.session.is_some_and(|s| s != id) {
            Self::weiger(&st, id, 0, perm::ENTER, vertaal(self.en, "Je kunt alleen jezelf verplaatsen."));
            return;
        }
        let mut gewijzigd = false;
        if let Some(k) = u.channel_id {
            let mag = match (st.sessies.get(&id), st.kanalen.iter().find(|c| c.id == k)) {
                (Some(s), Some(kan)) => mag_in(s, kan),
                _ => false,
            };
            if mag {
                let kn = st.kanalen.iter().find(|c| c.id == k).map(|c| c.naam.clone()).unwrap_or_default();
                if let Some(s) = st.sessies.get_mut(&id) {
                    tracing::info!("Mumble: {} → channel {kn}", s.naam);
                    s.kanaal = k;
                    gewijzigd = true;
                }
            } else {
                Self::weiger(&st, id, k, perm::ENTER, vertaal(self.en, "Dit kanaal is alleen voor die groep."));
            }
        }
        let toegestaan: HashSet<u32> = {
            let s = &st.sessies[&id];
            st.kanalen.iter().filter(|k| mag_in(s, k)).map(|k| k.id).collect()
        };
        if let Some(s) = st.sessies.get_mut(&id) {
            if let Some(m) = u.self_mute {
                s.self_mute = m;
                gewijzigd = true;
            }
            if let Some(d) = u.self_deaf {
                s.self_deaf = d;
                if d {
                    s.self_mute = true;
                }
                gewijzigd = true;
            }
            for k in u.listening_channel_add {
                if toegestaan.contains(&k) {
                    s.luistert.insert(k);
                    gewijzigd = true;
                }
            }
            for k in u.listening_channel_remove {
                s.luistert.remove(&k);
                gewijzigd = true;
            }
        }
        if gewijzigd {
            if let Some(mut us) = Self::user_state(&st, id, self.en) {
                us.actor = Some(id);
                let m: Arc<[u8]> = Arc::from(msg(t::USER_STATE, &us));
                Self::naar_iedereen(&st, &m);
            }
        }
    }

    fn tekst(&self, id: u32, m: TextMessage) {
        let st = self.state.lock().unwrap();
        let mut ontvangers: HashSet<u32> = m.session.iter().copied().collect();
        let mut kanalen: HashSet<u32> = m.channel_id.iter().copied().collect();
        // tree_id: kanaal en alle subkanalen
        let mut stapel: Vec<u32> = m.tree_id.clone();
        while let Some(k) = stapel.pop() {
            if kanalen.insert(k) || m.tree_id.contains(&k) {
                stapel.extend(st.kanalen.iter().filter(|c| c.parent == Some(k)).map(|c| c.id));
            }
        }
        for (sid, s) in &st.sessies {
            if kanalen.contains(&s.kanaal) {
                ontvangers.insert(*sid);
            }
        }
        ontvangers.remove(&id);
        let uit: Arc<[u8]> = Arc::from(msg(
            t::TEXT_MESSAGE,
            &TextMessage { actor: Some(id), session: m.session.clone(), channel_id: m.channel_id.clone(), tree_id: m.tree_id.clone(), message: m.message.clone() },
        ));
        for r in ontvangers {
            if let Some(t) = st.sessies.get(&r).and_then(|s| s.tx.as_ref()) {
                let _ = t.try_send(uit.clone());
            }
        }
    }

    // ---------------- federatie ----------------

    /// Spraak in alle kanalen (echte sprekers en PMR-bots; geen virtuele sprekers, dus geen lussen).
    pub fn stemmen(&self) -> broadcast::Receiver<Stem> {
        self.stemmen.subscribe()
    }

    /// Eigen kanalen (zonder spiegels van andere servers).
    pub fn kanalen_info(&self) -> Vec<KanaalInfo> {
        let st = self.state.lock().unwrap();
        st.kanalen
            .iter()
            .filter(|k| k.spiegel.is_none())
            .map(|k| KanaalInfo {
                id: k.id,
                parent: k.parent,
                naam: k.naam.clone(),
                toegang: match &k.toegang {
                    Toegang::Iedereen => "iedereen".into(),
                    Toegang::Beheer => "beheer".into(),
                    Toegang::Groep(g) => format!("groep:{g}"),
                    Toegang::Pmr(_) => "pmr".into(),
                },
            })
            .collect()
    }

    /// Kanalen van een veldserver spiegelen onder "Veld <node>". Geeft kanaal daar → kanaal hier.
    pub fn spiegel(&self, node: &str, lijst: &[KanaalInfo]) -> HashMap<u32, u32> {
        let mut st = self.state.lock().unwrap();
        let mut map = HashMap::new();
        let mut volgende = st.kanalen.iter().map(|k| k.id).max().unwrap_or(0) + 1;
        let mut nieuw: Vec<Kanaal> = vec![];
        let mut zoek_of_maak = |st: &mut State, rid: u32, parent: u32, naam: String, toegang: Toegang, positie: i32| -> u32 {
            if let Some(k) = st.kanalen.iter_mut().find(|k| k.spiegel.as_ref() == Some(&(node.to_string(), rid))) {
                if k.naam != naam || k.parent != Some(parent) {
                    k.naam = naam;
                    k.parent = Some(parent);
                    nieuw.push(k.clone());
                }
                return k.id;
            }
            let alleen_luisteren = matches!(toegang, Toegang::Pmr(_));
            let k = Kanaal { id: volgende, parent: Some(parent), naam, beschrijving: vertaalf(self.en, "Via de federatie, van veldserver {}", &[&node]), toegang, positie, zend: false, alleen_luisteren, spiegel: Some((node.to_string(), rid)) };
            volgende += 1;
            nieuw.push(k.clone());
            st.kanalen.push(k);
            volgende - 1
        };
        let wortel = zoek_of_maak(&mut st, u32::MAX, 0, vertaalf(self.en, "Veld {}", &[&node]), Toegang::Iedereen, 300);
        // ouders voor kinderen: in volgorde van de lijst (de veldserver stuurt ouders eerst)
        for k in lijst {
            let ouder = match k.parent {
                None => {
                    map.insert(k.id, wortel); // "SkirmTAK" van het veld = "Veld <node>"
                    continue;
                }
                Some(p) => map.get(&p).copied().unwrap_or(wortel),
            };
            let toegang = match k.toegang.as_str() {
                "beheer" => Toegang::Beheer,
                "pmr" => Toegang::Pmr(0),
                t => match t.strip_prefix("groep:") {
                    Some(g) => Toegang::Groep(g.to_string()),
                    None => Toegang::Iedereen,
                },
            };
            let id = zoek_of_maak(&mut st, k.id, ouder, k.naam.clone(), toegang, k.id as i32);
            map.insert(k.id, id);
        }
        // spiegels die er niet meer zijn
        let houden: HashSet<u32> = map.values().copied().chain([wortel]).collect();
        let weg: Vec<u32> = st.kanalen.iter().filter(|k| k.spiegel.as_ref().is_some_and(|s| s.0 == node) && !houden.contains(&k.id)).map(|k| k.id).collect();
        Self::kanalen_weg(&mut st, &weg, self.en);
        for k in &nieuw {
            let m: Arc<[u8]> = Arc::from(msg(t::CHANNEL_STATE, &Self::channel_state(k)));
            Self::naar_iedereen(&st, &m);
        }
        map
    }

    /// Spiegel en virtuele sprekers van een veldserver weghalen (verbinding weg).
    pub fn spiegel_weg(&self, node: &str) {
        let mut st = self.state.lock().unwrap();
        let virt: Vec<u32> = st.sessies.iter().filter(|(_, s)| s.virtueel.as_deref() == Some(node)).map(|(i, _)| *i).collect();
        for v in virt {
            st.sessies.remove(&v);
            let m: Arc<[u8]> = Arc::from(msg(t::USER_REMOVE, &UserRemove { session: v, actor: None, reason: None }));
            Self::naar_iedereen(&st, &m);
        }
        let weg: Vec<u32> = st.kanalen.iter().filter(|k| k.spiegel.as_ref().is_some_and(|s| s.0 == node)).map(|k| k.id).collect();
        Self::kanalen_weg(&mut st, &weg, self.en);
    }

    fn kanalen_weg(st: &mut State, weg: &[u32], en: bool) {
        if weg.is_empty() {
            return;
        }
        // wie erin zit naar de wortel
        let ids: Vec<u32> = st.sessies.iter().filter(|(_, s)| weg.contains(&s.kanaal)).map(|(i, _)| *i).collect();
        for i in ids {
            if let Some(s) = st.sessies.get_mut(&i) {
                s.kanaal = 0;
                s.luistert.retain(|k| !weg.contains(k));
            }
            if let Some(u) = Self::user_state(st, i, en) {
                let m: Arc<[u8]> = Arc::from(msg(t::USER_STATE, &u));
                Self::naar_iedereen(st, &m);
            }
        }
        // kinderen eerst
        let mut volgorde = weg.to_vec();
        volgorde.reverse();
        for id in volgorde {
            st.kanalen.retain(|k| k.id != id);
            let m: Arc<[u8]> = Arc::from(msg(t::CHANNEL_REMOVE, &ChannelRemove { channel_id: id }));
            Self::naar_iedereen(st, &m);
        }
    }

    /// Spraak van een andere server laten horen als virtuele spreker `naam` in `kanaal`.
    pub fn virtueel_spreek(&self, node: &str, naam: &str, kanaal: u32, body: &[u8]) {
        let mut st = self.state.lock().unwrap();
        if !st.kanalen.iter().any(|k| k.id == kanaal) {
            return;
        }
        // stille virtuele sprekers (10 min) opruimen
        let oud: Vec<u32> = st
            .sessies
            .iter()
            .filter(|(_, s)| s.virtueel.as_deref() == Some(node) && s.praat.is_some_and(|t| t.elapsed() > Duration::from_secs(600)))
            .map(|(i, _)| *i)
            .collect();
        for o in oud {
            st.sessies.remove(&o);
            let m: Arc<[u8]> = Arc::from(msg(t::USER_REMOVE, &UserRemove { session: o, actor: None, reason: None }));
            Self::naar_iedereen(&st, &m);
        }
        let bestaand = st.sessies.iter().find(|(_, s)| s.virtueel.as_deref() == Some(node) && s.naam == naam).map(|(i, _)| *i);
        let id = match bestaand {
            Some(i) => {
                if st.sessies[&i].kanaal != kanaal {
                    st.sessies.get_mut(&i).unwrap().kanaal = kanaal;
                    if let Some(u) = Self::user_state(&st, i, self.en) {
                        let m: Arc<[u8]> = Arc::from(msg(t::USER_STATE, &u));
                        Self::naar_iedereen(&st, &m);
                    }
                }
                i
            }
            None => {
                let i = st.volgende;
                st.volgende += 1;
                st.sessies.insert(
                    i,
                    Sessie {
                        naam: naam.to_string(),
                        groepen: vec![],
                        beheer: false,
                        kijker: false,
                        kanaal,
                        self_mute: false,
                        self_deaf: true,
                        luistert: BTreeSet::new(),
                        tx: None,
                        praat: None,
                        virtueel: Some(node.to_string()),
                        spraak_in: 0,
                        spraak_door: 0,
                        spraak_weg: Default::default(),
                        udp: Default::default(),
                    },
                );
                if let Some(u) = Self::user_state(&st, i, self.en) {
                    let m: Arc<[u8]> = Arc::from(msg(t::USER_STATE, &u));
                    Self::naar_iedereen(&st, &m);
                }
                i
            }
        };
        if let Some(s) = st.sessies.get_mut(&id) {
            s.praat = Some(Instant::now());
        }
        let uit = voice_out(VOICE_OPUS, 0, id, body);
        self.naar_kanaal(&mut st, kanaal, Some(id), &uit);
    }

    // ---------------- PMR → Mumble ----------------

    /// Ontvangen PMR-audio (8 kHz) als Opus in de PMR-kanalen uitzenden.
    pub async fn pmr_brug(self: Arc<Self>, mut rx: broadcast::Receiver<Audio>) {
        let mut zenders: HashMap<u8, Zender> = HashMap::new();
        let mut tik = tokio::time::interval(Duration::from_millis(50));
        loop {
            tokio::select! {
                a = rx.recv() => {
                    let (ch, pcm) = match a {
                        Ok(a) => a,
                        Err(broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => return,
                    };
                    let Some((kanaal, bot)) = self.state.lock().unwrap().pmr.get(&ch).copied() else { continue };
                    let z = zenders.entry(ch).or_insert_with(|| Zender::new(self.cfg.pmr_bitrate));
                    z.buf.extend_from_slice(&pcm);
                    z.laatst = Instant::now();
                    while z.buf.len() >= OPUS_FRAME {
                        let f: Vec<i16> = z.buf.drain(..OPUS_FRAME).collect();
                        let data = z.opus.encode(&f);
                        self.bot_spreekt(kanaal, bot, &opus_body(z.seq, &data, false));
                        z.seq += 2;
                        z.actief = true;
                    }
                }
                _ = tik.tick() => {
                    for (ch, z) in zenders.iter_mut() {
                        if z.actief && z.laatst.elapsed() > Duration::from_millis(250) {
                            // einde uitzending: rest + stilte met terminator
                            let mut f = std::mem::take(&mut z.buf);
                            f.resize(OPUS_FRAME, 0);
                            let data = z.opus.encode(&f);
                            // eerst de lock loslaten: bot_spreekt neemt hem zelf (anders deadlock)
                            let doel = self.state.lock().unwrap().pmr.get(ch).copied();
                            if let Some((kanaal, bot)) = doel {
                                self.bot_spreekt(kanaal, bot, &opus_body(z.seq, &data, true));
                            }
                            z.seq += 2;
                            z.actief = false;
                        }
                    }
                }
            }
        }
    }

    fn bot_spreekt(&self, kanaal: u32, bot: u32, body: &[u8]) {
        let mut st = self.state.lock().unwrap();
        if let Some(b) = st.sessies.get_mut(&bot) {
            b.praat = Some(Instant::now());
            let _ = self.stemmen.send(Stem { kanaal, spreker: b.naam.clone(), body: Arc::from(body) });
        }
        let uit = voice_out(VOICE_OPUS, 0, bot, body);
        self.naar_kanaal(&mut st, kanaal, Some(bot), &uit);
    }
}

struct Zender {
    opus: Opus,
    buf: Vec<i16>,
    seq: u64,
    laatst: Instant,
    actief: bool,
}

impl Zender {
    fn new(bitrate: u32) -> Zender {
        Zender { opus: Opus::new(bitrate), buf: Vec::with_capacity(OPUS_FRAME * 4), seq: 0, laatst: Instant::now(), actief: false }
    }
}

/// Opus-encoder (libopus, naar Rust omgezet: geen C-toolchain nodig voor musl/aarch64).
struct Opus(*mut unsafe_libopus::OpusEncoder);
// de encoder wordt maar door één taak tegelijk gebruikt
unsafe impl Send for Opus {}

impl Opus {
    fn new(bitrate: u32) -> Opus {
        use unsafe_libopus::*;
        unsafe {
            let mut fout = 0;
            let p = opus_encoder_create(8000, 1, OPUS_APPLICATION_VOIP, &mut fout);
            assert!(!p.is_null() && fout == 0, "opus_encoder_create: {fout}");
            unsafe_libopus::opus_encoder_ctl!(p, OPUS_SET_BITRATE_REQUEST, bitrate.clamp(6000, 64000) as i32);
            Opus(p)
        }
    }

    fn encode(&mut self, pcm: &[i16]) -> Vec<u8> {
        let mut out = [0u8; 512];
        let n = unsafe { unsafe_libopus::opus_encode(self.0, pcm.as_ptr(), pcm.len() as i32, out.as_mut_ptr(), out.len() as i32) };
        out[..n.max(0) as usize].to_vec()
    }
}

impl Drop for Opus {
    fn drop(&mut self) {
        unsafe { unsafe_libopus::opus_encoder_destroy(self.0) }
    }
}

/// Opus-audio uit een clientpakket (volgnummer, lengte met terminatorbit, data).
fn opus_data(rest: &[u8]) -> Option<(&[u8], bool)> {
    let (_, n) = get_varint(rest)?;
    let (len, n2) = get_varint(&rest[n..])?;
    let l = (len & 0x1fff) as usize;
    let data = rest.get(n + n2..n + n2 + l)?;
    Some((data, len & OPUS_TERMINATOR != 0))
}

async fn lees<R: AsyncRead + Unpin>(r: &mut R) -> anyhow::Result<(u16, Vec<u8>)> {
    let mut kop = [0u8; 6];
    r.read_exact(&mut kop).await?;
    let typ = u16::from_be_bytes([kop[0], kop[1]]);
    let len = u32::from_be_bytes([kop[2], kop[3], kop[4], kop[5]]) as usize;
    anyhow::ensure!(len <= MAX_BERICHT, "bericht te groot ({len})");
    let mut body = vec![0u8; len];
    r.read_exact(&mut body).await?;
    Ok((typ, body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncRead, AsyncWrite};

    struct Client<S> {
        s: S,
    }

    impl<S: AsyncRead + AsyncWrite + Unpin> Client<S> {
        async fn stuur<M: Message>(&mut self, typ: u16, m: &M) {
            self.s.write_all(&msg(typ, m)).await.unwrap();
        }
        async fn lees(&mut self) -> (u16, Vec<u8>) {
            tokio::time::timeout(Duration::from_secs(5), lees(&mut self.s)).await.expect("nothing received").unwrap()
        }
        /// Lezen tot een bericht van type `typ`; geeft ook alles daarvoor terug.
        async fn tot(&mut self, typ: u16) -> (Vec<(u16, Vec<u8>)>, Vec<u8>) {
            let mut eerder = vec![];
            loop {
                let (t, b) = self.lees().await;
                if t == typ {
                    return (eerder, b);
                }
                eerder.push((t, b));
            }
        }
    }

    async fn verbind(m: &Arc<Mumble>, naam: &str, pw: &str) -> Client<tokio::io::DuplexStream> {
        let (a, b) = tokio::io::duplex(1 << 16);
        let m = m.clone();
        tokio::spawn(async move {
            let _ = m.verbinding(b, "127.0.0.1:1".parse().unwrap()).await;
        });
        let mut c = Client { s: a };
        c.stuur(t::VERSION, &Version { version_v1: Some(0x10400), ..Default::default() }).await;
        c.stuur(t::AUTHENTICATE, &Authenticate { username: Some(naam.into()), password: Some(pw.into()), opus: Some(true), ..Default::default() }).await;
        c
    }

    /// Ingebouwde kanaalnamen en het welkomstbericht volgen `language`; zelf ingestelde namen blijven staan.
    #[test]
    fn kanalen_in_beide_talen() {
        let namen = |en: bool, cfg: skirmtak_api::Mumble| {
            let db = Db::memory();
            db.add_user("viper", "geheim123", "user", &["Blauw".into()]).unwrap();
            let m = Mumble::new(cfg, db, &[3], en);
            let st = m.state.lock().unwrap();
            let k: Vec<(String, String)> = st.kanalen.iter().map(|k| (k.naam.clone(), k.beschrijving.clone())).collect();
            (k, m.cfg.welcome.clone())
        };
        let (en, welkom) = namen(true, Default::default());
        for n in ["General", "Command post", "Team Blauw", "PMR446", "PMR 3"] {
            assert!(en.iter().any(|k| k.0 == n), "{n} missing: {en:?}");
        }
        assert!(en.iter().any(|k| k.1 == "Group Blauw only (and *)"), "{en:?}");
        assert!(welkom.starts_with("Welcome to SkirmTAK"));
        let (nl, welkom) = namen(false, Default::default());
        for n in ["Algemeen", "Commandopost", "Team Blauw"] {
            assert!(nl.iter().any(|k| k.0 == n), "{n} ontbreekt: {nl:?}");
        }
        assert!(nl.iter().any(|k| k.1 == "Alleen groep Blauw (en *)"));
        assert!(welkom.starts_with("Welkom bij SkirmTAK"));
        // eigen kanaalnamen en eigen welkomsttekst worden niet vertaald
        let eigen = skirmtak_api::Mumble { kanalen: vec!["Briefing".into(), "Kantine".into()], welcome: "Hoi!".into(), ..Default::default() };
        let (en, welkom) = namen(true, eigen);
        assert!(en.iter().any(|k| k.0 == "Kantine") && en.iter().any(|k| k.0 == "Briefing"));
        assert_eq!(welkom, "Hoi!");
    }

    fn server() -> Arc<Mumble> {
        let db = Db::memory();
        db.add_user("viper", "geheim123", "user", &["Blauw".into()]).unwrap();
        db.add_user("hawk", "geheim123", "user", &["Blauw".into()]).unwrap();
        db.add_user("wolf", "geheim123", "user", &["Rood".into()]).unwrap();
        Mumble::new(skirmtak_api::Mumble::default(), db, &[3, 7], false)
    }

    fn kanaal(m: &Arc<Mumble>, naam: &str) -> u32 {
        m.state.lock().unwrap().kanalen.iter().find(|k| k.naam == naam).unwrap().id
    }

    #[tokio::test]
    async fn inloggen_kanalen_en_spraak() {
        let m = server();
        // fout wachtwoord
        let mut fout = verbind(&m, "viper", "nee").await;
        let (_, rej) = fout.tot(t::REJECT).await;
        assert_eq!(Reject::decode(&rej[..]).unwrap().r#type, Some(3));

        let mut viper = verbind(&m, "Viper", "geheim123").await; // hoofdletters mogen
        let (eerder, sync) = viper.tot(t::SERVER_SYNC).await;
        let viper_id = ServerSync::decode(&sync[..]).unwrap().session.unwrap();
        let namen: Vec<String> = eerder
            .iter()
            .filter(|(t, _)| *t == t::CHANNEL_STATE)
            .filter_map(|(_, b)| ChannelState::decode(&b[..]).ok()?.name)
            .collect();
        for n in ["SkirmTAK", "Algemeen", "Commandopost", "Team Blauw", "Team Rood", "PMR446", "PMR 3", "PMR 7"] {
            assert!(namen.iter().any(|x| x == n), "kanaal {n} ontbreekt: {namen:?}");
        }
        // Controleer de bytes: een roundtrip met prost maskeert ontbrekende nulwaarden.
        let (_, codec) = eerder.iter().find(|(t, _)| *t == t::CODEC_VERSION).unwrap();
        assert!(codec.ends_with(&[0x10, 0, 0x18, 1, 0x20, 1]), "beta=0, prefer_alpha=true en opus=true zijn nodig: {codec:x?}");

        let mut hawk = verbind(&m, "hawk", "geheim123").await;
        let (_, sync) = hawk.tot(t::SERVER_SYNC).await;
        let hawk_id = ServerSync::decode(&sync[..]).unwrap().session.unwrap();

        // beide naar Team Blauw; wolf mag daar niet in
        let blauw = kanaal(&m, "Team Blauw");
        viper.stuur(t::USER_STATE, &UserState { session: Some(viper_id), channel_id: Some(blauw), ..Default::default() }).await;
        hawk.stuur(t::USER_STATE, &UserState { session: Some(hawk_id), channel_id: Some(blauw), ..Default::default() }).await;
        let mut wolf = verbind(&m, "wolf", "geheim123").await;
        let (_, sync) = wolf.tot(t::SERVER_SYNC).await;
        let wolf_id = ServerSync::decode(&sync[..]).unwrap().session.unwrap();
        wolf.stuur(t::USER_STATE, &UserState { session: Some(wolf_id), channel_id: Some(blauw), ..Default::default() }).await;
        wolf.tot(t::PERMISSION_DENIED).await;
        tokio::time::sleep(Duration::from_millis(100)).await;

        // viper praat → hawk hoort het met viper's sessie; wolf (ander kanaal) niet
        let mut p = vec![VOICE_OPUS << 5];
        p.extend(opus_body(10, &[0xde, 0xad], false));
        viper.s.write_all(&frame(t::UDP_TUNNEL, &p)).await.unwrap();
        let (_, v) = hawk.tot(t::UDP_TUNNEL).await;
        let (codec, _, rest) = parse_voice(&v).unwrap();
        assert_eq!(codec, VOICE_OPUS);
        assert_eq!(get_varint(rest).unwrap().0 as u32, viper_id);
        assert!(v.ends_with(&[0xde, 0xad]));

        // ping
        viper.stuur(t::PING, &Ping { timestamp: Some(1234), tcp_packets: None }).await;
        let (_, pong) = viper.tot(t::PING).await;
        assert_eq!(Ping::decode(&pong[..]).unwrap().timestamp, Some(1234));

        // wolf hoorde niets: het eerste spraakpakket dat wolf krijgt moet er niet zijn
        let r = tokio::time::timeout(Duration::from_millis(300), async {
            loop {
                let (t, _) = wolf.lees().await;
                if t == t::UDP_TUNNEL {
                    return true;
                }
            }
        })
        .await;
        assert!(r.is_err(), "wolf hoorde Team Blauw");
    }

    #[tokio::test]
    async fn mumla_tcp_signaal_geen_spraak_en_opus_twee_richtingen() {
        let m = server();
        let mut a = verbind(&m, "viper", "geheim123").await;
        let mut b = verbind(&m, "hawk", "geheim123").await;
        let mut ids = vec![];
        for c in [&mut a, &mut b] {
            let (_, sync) = c.tot(t::SERVER_SYNC).await;
            ids.push(ServerSync::decode(&sync[..]).unwrap().session.unwrap());
            c.s.write_all(&frame(t::UDP_TUNNEL, &[0x0a, 3, 0, 0, 0])).await.unwrap();
            c.stuur(t::PING, &Ping::default()).await;
            c.tot(t::PING).await;
        }
        for id in &ids {
            assert_eq!(m.state.lock().unwrap().sessies[id].spraak_in, 0);
        }
        for (i, id) in ids.into_iter().enumerate() {
            let (zender, luisteraar) = if i == 0 { (&mut a, &mut b) } else { (&mut b, &mut a) };
            let opus = [0x80, 1, 3, 0xf8, 0xff, 0xfe];
            zender.s.write_all(&frame(t::UDP_TUNNEL, &opus)).await.unwrap();
            let (_, audio) = luisteraar.tot(t::UDP_TUNNEL).await;
            assert_eq!(audio, voice_out(VOICE_OPUS, 0, id, &opus[1..]));
        }
    }

    /// Client-kant van UDP: eigen socket en CryptState uit de `CryptSetup` van de server.
    struct UdpClient {
        sock: tokio::net::UdpSocket,
        crypt: crypt::CryptState,
        server: std::net::SocketAddr,
    }

    impl UdpClient {
        async fn nieuw(cs: &CryptSetup, server: std::net::SocketAddr) -> UdpClient {
            let k = |v: &Option<Vec<u8>>| <[u8; 16]>::try_from(v.as_deref().unwrap()).unwrap();
            // client: encrypt_iv = client_nonce, decrypt_iv = server_nonce
            let crypt = crypt::CryptState::met(k(&cs.key), k(&cs.client_nonce), k(&cs.server_nonce));
            UdpClient { sock: tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap(), crypt, server }
        }
        async fn stuur(&mut self, plain: &[u8]) {
            let v = self.crypt.encrypt(plain);
            self.sock.send_to(&v, self.server).await.unwrap();
        }
        async fn lees(&mut self) -> Vec<u8> {
            let mut b = [0u8; 2048];
            let (n, _) = tokio::time::timeout(Duration::from_secs(5), self.sock.recv_from(&mut b)).await.expect("niets via UDP").unwrap();
            self.crypt.decrypt(&b[..n]).expect("UDP-pakket ontsleutelt niet")
        }
    }

    /// Inloggen tot ServerSync; geeft sessie en de CryptSetup (als die kwam).
    async fn sessie_met_crypt(c: &mut Client<tokio::io::DuplexStream>) -> (u32, Option<CryptSetup>) {
        let (eerder, sync) = c.tot(t::SERVER_SYNC).await;
        let cs = eerder.iter().find(|(t, _)| *t == t::CRYPT_SETUP).map(|(_, b)| CryptSetup::decode(&b[..]).unwrap());
        (ServerSync::decode(&sync[..]).unwrap().session.unwrap(), cs)
    }

    #[tokio::test]
    async fn udp_spraak_versleuteld_met_terugval_op_tunnel() {
        // zonder UDP: geen CryptSetup (clients blijven bij de tunnel, zoals vroeger)
        let zonder = server();
        let mut c = verbind(&zonder, "viper", "geheim123").await;
        assert!(sessie_met_crypt(&mut c).await.1.is_none());

        let m = server();
        let poort = m.start_udp("127.0.0.1:0".parse().unwrap()).await.unwrap();
        let mut viper = verbind(&m, "viper", "geheim123").await;
        let (viper_id, cs) = sessie_met_crypt(&mut viper).await;
        let cs = cs.expect("CryptSetup na het inloggen");
        assert_eq!((cs.key.as_ref().unwrap().len(), cs.client_nonce.as_ref().unwrap().len(), cs.server_nonce.as_ref().unwrap().len()), (16, 16, 16));
        let mut viper_udp = UdpClient::nieuw(&cs, poort).await;
        let mut hawk = verbind(&m, "hawk", "geheim123").await;
        let (_, cs_h) = sessie_met_crypt(&mut hawk).await;
        let cs_h = cs_h.unwrap();
        assert_ne!(cs.key, cs_h.key, "sleutel per sessie");
        let mut hawk_udp = UdpClient::nieuw(&cs_h, poort).await;

        // serverlijst-ping (onversleuteld)
        hawk_udp.sock.send_to(&[0, 0, 0, 0, 9, 8, 7, 6, 5, 4, 3, 2], poort).await.unwrap();
        let mut b = [0u8; 64];
        let (n, _) = tokio::time::timeout(Duration::from_secs(5), hawk_udp.sock.recv_from(&mut b)).await.unwrap().unwrap();
        assert_eq!(n, 24);
        assert_eq!(&b[4..12], &[9, 8, 7, 6, 5, 4, 3, 2]);
        assert_eq!(u32::from_be_bytes(b[12..16].try_into().unwrap()), 2);

        // viper praat via UDP (beiden in Algemeen); hawk heeft nog geen UDP → door de tunnel
        let opus = |seq| {
            let mut p = vec![VOICE_OPUS << 5];
            p.extend(opus_body(seq, &[0xca, 0xfe], false));
            p
        };
        viper_udp.stuur(&opus(1)).await;
        let (_, v) = hawk.tot(t::UDP_TUNNEL).await;
        assert_eq!(v, voice_out(VOICE_OPUS, 0, viper_id, &opus(1)[1..]));

        // hawk pingt via UDP en krijgt de ping versleuteld terug: vanaf nu UDP naar hawk
        let mut ping = vec![VOICE_PING << 5];
        put_varint(&mut ping, 777);
        hawk_udp.stuur(&ping).await;
        assert_eq!(hawk_udp.lees().await, ping);
        viper_udp.stuur(&opus(2)).await;
        assert_eq!(hawk_udp.lees().await, voice_out(VOICE_OPUS, 0, viper_id, &opus(2)[1..]));

        // hawk stapt over op de tunnel (spraak door TCP): dan krijgt hij weer alles door de tunnel
        hawk.s.write_all(&frame(t::UDP_TUNNEL, &opus(1))).await.unwrap();
        assert!(viper_udp.lees().await.ends_with(&[0xca, 0xfe])); // viper zelf zit wel op UDP
        viper_udp.stuur(&opus(3)).await;
        let (_, v) = hawk.tot(t::UDP_TUNNEL).await;
        assert_eq!(v, voice_out(VOICE_OPUS, 0, viper_id, &opus(3)[1..]));

        // resync: lege CryptSetup → huidige server_nonce; daarna nog steeds ontsleutelbaar
        hawk.stuur(t::CRYPT_SETUP, &CryptSetup::default()).await;
        let (_, b) = hawk.tot(t::CRYPT_SETUP).await;
        let r = CryptSetup::decode(&b[..]).unwrap();
        assert!(r.key.is_none());
        assert_eq!(r.server_nonce.as_deref(), Some(&hawk_udp.crypt.decrypt_iv[..]));
        // client zet zijn nonce opnieuw (bijv. na het herstarten van zijn teller)
        hawk_udp.crypt.encrypt_iv = [7; 16];
        hawk.stuur(t::CRYPT_SETUP, &CryptSetup { client_nonce: Some(vec![7; 16]), ..Default::default() }).await;
        hawk.stuur(t::PING, &Ping::default()).await;
        hawk.tot(t::PING).await;
        hawk_udp.stuur(&opus(4)).await; // spraak via UDP: hawk weer op UDP
        assert!(viper_udp.lees().await.ends_with(&[0xca, 0xfe]));
        viper_udp.stuur(&opus(5)).await;
        assert_eq!(hawk_udp.lees().await, voice_out(VOICE_OPUS, 0, viper_id, &opus(5)[1..]));

        // herhaald pakket (replay) wordt genegeerd
        let v = viper_udp.crypt.encrypt(&opus(6));
        viper_udp.sock.send_to(&v, poort).await.unwrap();
        viper_udp.sock.send_to(&v, poort).await.unwrap();
        hawk_udp.lees().await;
        let r = tokio::time::timeout(Duration::from_millis(300), hawk_udp.lees()).await;
        assert!(r.is_err(), "herhaald pakket doorgestuurd");

        // Mumla's TCP-signaal (enableForceTCP) zet hawk ook bij ons op de tunnel
        hawk.s.write_all(&frame(t::UDP_TUNNEL, &[0x0a, 3, 0, 0, 0])).await.unwrap();
        hawk.stuur(t::PING, &Ping::default()).await;
        hawk.tot(t::PING).await;
        viper_udp.stuur(&opus(7)).await;
        let (_, v) = hawk.tot(t::UDP_TUNNEL).await;
        assert_eq!(v, voice_out(VOICE_OPUS, 0, viper_id, &opus(7)[1..]));
        let st = m.state.lock().unwrap();
        assert_eq!(st.sessies[&viper_id].spraak_door, 6);
    }

    #[tokio::test]
    async fn pmr_schakelaar_per_kanaal_met_zender() {
        let db = Db::memory();
        db.add_user("viper", "geheim123", "user", &["Blauw".into()]).unwrap();
        let m = Mumble::met_zender(Default::default(), db, &[3, 7], Some(3), false);
        let rx = m.zend_ontvanger().unwrap();
        let mut c = verbind(&m, "viper", "geheim123").await;
        c.tot(t::SERVER_SYNC).await;
        let id = kanaal(&m, "PMR 3");
        assert!(!m.set_pmr_spreken(kanaal(&m, "Algemeen"), false));
        assert!(m.admin_move("viper", id));
        c.tot(t::USER_STATE).await;
        for aan in [false, true, false] {
            assert!(m.set_pmr_spreken(id, aan));
            let (_, b) = c.tot(t::PERMISSION_QUERY).await;
            let p = PermissionQuery::decode(&b[..]).unwrap();
            assert_eq!(p.channel_id, Some(id));
            assert_eq!(p.permissions.unwrap() & perm::SPEAK != 0, aan);
            let (_, b) = c.tot(t::USER_STATE).await;
            assert_eq!(UserState::decode(&b[..]).unwrap().suppress, Some(!aan));
            let status = m.status();
            let k = status.kanalen.iter().find(|k| k.id == id).unwrap();
            assert!(k.pmr_zender);
            assert_eq!(k.pmr_spreken, Some(aan));
            assert_eq!(status.kanalen.iter().find(|k| k.pmr == Some(7)).unwrap().pmr_spreken, Some(false));
            let mut pakket = vec![VOICE_OPUS << 5];
            pakket.extend(opus_body(10, &[1, 2], false));
            c.s.write_all(&frame(t::UDP_TUNNEL, &pakket)).await.unwrap();
            c.stuur(t::PING, &Ping { timestamp: Some(1), tcp_packets: None }).await;
            c.tot(t::PING).await;
            assert_eq!(rx.try_recv().is_ok(), aan);
        }
    }

    #[tokio::test]
    async fn pmr_audio_in_mumble() {
        let m = server();
        let (atx, arx) = broadcast::channel::<Audio>(64);
        tokio::spawn(m.clone().pmr_brug(arx));
        let mut viper = verbind(&m, "viper", "geheim123").await;
        let (_, sync) = viper.tot(t::SERVER_SYNC).await;
        let id = ServerSync::decode(&sync[..]).unwrap().session.unwrap();
        let pmr3 = kanaal(&m, "PMR 3");
        let bot = m.state.lock().unwrap().pmr[&3].1;
        viper.stuur(t::USER_STATE, &UserState { session: Some(id), channel_id: Some(pmr3), ..Default::default() }).await;
        // suppress=true: in PMR-kanalen praat je niet
        loop {
            let (_, b) = viper.tot(t::USER_STATE).await;
            let u = UserState::decode(&b[..]).unwrap();
            if u.session == Some(id) && u.channel_id == Some(pmr3) {
                assert_eq!(u.suppress, Some(true));
                break;
            }
        }
        // 1 kHz-toon van 200 ms op kanaal 3 (en ruis op 7, die viper niet hoort)
        let toon: Vec<i16> = (0..1600).map(|i| ((i as f32 * 2.0 * std::f32::consts::PI * 1000.0 / 8000.0).sin() * 12000.0) as i16).collect();
        atx.send((7, Arc::new(toon.clone()))).unwrap();
        atx.send((3, Arc::new(toon))).unwrap();
        let mut pakketten = 0;
        let mut laatste = false;
        let mut dec_err = 0;
        let mut energie = 0f64;
        let dec = unsafe {
            let mut e = 0;
            unsafe_libopus::opus_decoder_create(48000, 1, &mut e)
        };
        while !laatste {
            let (_, v) = viper.tot(t::UDP_TUNNEL).await;
            let (codec, _, rest) = parse_voice(&v).unwrap();
            assert_eq!(codec, VOICE_OPUS);
            let (sessie, n) = get_varint(rest).unwrap();
            assert_eq!(sessie as u32, bot, "alleen de bot van PMR 3");
            let rest = &rest[n..];
            let (_, n2) = get_varint(rest).unwrap();
            let (len, n3) = get_varint(&rest[n2..]).unwrap();
            laatste = len & OPUS_TERMINATOR != 0;
            let data = &rest[n2 + n3..n2 + n3 + (len & 0x1fff) as usize];
            let mut pcm = vec![0i16; 960];
            let k = unsafe { unsafe_libopus::opus_decode(dec, data.as_ptr(), data.len() as i32, pcm.as_mut_ptr(), 960, 0) };
            if k <= 0 {
                dec_err += 1;
            }
            energie += pcm.iter().map(|s| (*s as f64).powi(2)).sum::<f64>();
            pakketten += 1;
        }
        unsafe { unsafe_libopus::opus_decoder_destroy(dec) };
        assert_eq!(dec_err, 0);
        assert!(pakketten >= 10, "{pakketten} pakketten");
        assert!(energie > 1e9, "geen geluid na decoderen ({energie})");
        let st = m.status();
        assert!(st.kanalen.iter().any(|k| k.pmr == Some(3) && k.gebruikers.iter().any(|g| g.naam == "viper")));
    }
}
