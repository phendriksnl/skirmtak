//! UDP-spraak: dezelfde poort als de TCP-listener, pakketten versleuteld met OCB2-AES128 (`crypt.rs`).
//!
//! - Na het inloggen krijgt de client `CryptSetup` (sleutel + nonces, willekeurig per sessie).
//! - Een client wordt herkend aan zijn bronadres. Onbekend adres: proberen te ontsleutelen met de sleutels van
//!   sessies zonder (recent) UDP-adres, eerst die met hetzelfde IP als de TCP-verbinding (zoals murmur); lukt
//!   dat, dan hoort het adres voortaan bij die sessie.
//! - Formaat: legacy (kopbyte type<<5 | doel, Mumble-varints), hetzelfde als in de TCP-tunnel. De server meldt
//!   zich als 1.4, dus ook Mumble 1.5 gebruikt dat formaat.
//! - Naar een client gaat spraak via UDP zolang die recent een geldig UDP-pakket stuurde en niet zelf op de
//!   tunnel overstapte (spraak door de tunnel of het TCP-signaal van Mumla); anders door de tunnel.
//! - Onversleutelde ping van 12 bytes (serverlijst in de client): antwoord met versie, gebruikers en bandbreedte.

use super::crypt::CryptState;
use super::proto::*;
use super::{Mumble, Sessie, MAX_GEBRUIKERS};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Zonder geldig UDP-pakket in deze tijd valt een client terug op de tunnel (clients pingen elke 5 s).
const UDP_STIL: Duration = Duration::from_secs(20);
/// Zoals murmur: pas na 5 s zonder goed pakket om een nieuwe nonce vragen, en hooguit eens per 5 s.
const RESYNC: Duration = Duration::from_secs(5);
/// Grootste UDP-pakket dat Mumble stuurt (Protocol::MAX_UDP_PACKET_SIZE).
const MAX_UDP: usize = 1024;

#[derive(Default)]
pub(super) struct UdpStaat {
    /// `None`: geen UDP voor deze sessie (bot, virtuele spreker, of UDP staat uit).
    pub(super) crypt: Option<CryptState>,
    /// IP-adres van de TCP-verbinding.
    peer: Option<IpAddr>,
    adres: Option<SocketAddr>,
    laatst: Option<Instant>,
    actief: bool,
    /// De client stuurde spraak door de tunnel: pas weer UDP als hij spraak over UDP stuurt.
    tunnel: bool,
    resync: Option<Instant>,
}

/// IPv4-adres achter een IPv6-socket (`::ffff:a.b.c.d`) gelijk behandelen aan gewoon IPv4.
fn kaal(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
        v4 => v4,
    }
}

impl UdpStaat {
    pub(super) fn nieuw(peer: IpAddr, aan: bool) -> UdpStaat {
        UdpStaat { crypt: aan.then(CryptState::nieuw), peer: Some(kaal(peer)), ..Default::default() }
    }

    /// De client gebruikt de TCP-tunnel: niet meer via UDP naar hem sturen.
    pub(super) fn tunnelt(&mut self) {
        self.actief = false;
        self.tunnel = true;
    }

    fn recent(&self) -> bool {
        self.adres.is_some() && self.laatst.is_some_and(|t| t.elapsed() < UDP_STIL)
    }

    /// Spraak naar deze client via UDP sturen?
    pub(super) fn actief(&self) -> bool {
        self.actief && self.recent()
    }

    fn ontvangen(&mut self, van: SocketAddr, spraak: bool) {
        self.adres = Some(van);
        self.laatst = Some(Instant::now());
        if spraak {
            self.tunnel = false;
        }
        if !self.tunnel {
            self.actief = true;
        }
    }
}

fn is_spraak(plain: &[u8]) -> bool {
    plain.first().is_some_and(|h| h >> 5 != VOICE_PING)
}

impl Mumble {
    /// UDP-socket openen en de ontvanglus starten. Mislukt de bind: waarschuwen, dan alleen de TCP-tunnel.
    pub(super) async fn start_udp(self: &Arc<Self>, addr: SocketAddr) -> Option<SocketAddr> {
        let sock = match tokio::net::UdpSocket::bind(addr).await {
            Ok(s) => Arc::new(s),
            Err(e) => {
                tracing::warn!("Mumble: UDP on {addr} failed ({e}); voice only tunneled over TCP");
                return None;
            }
        };
        let lokaal = sock.local_addr().ok()?;
        if self.udp.set(sock.clone()).is_err() {
            return None;
        }
        tokio::spawn(self.clone().udp_lus(sock));
        Some(lokaal)
    }

    async fn udp_lus(self: Arc<Self>, sock: Arc<tokio::net::UdpSocket>) {
        let mut buf = vec![0u8; MAX_UDP + 64];
        loop {
            match sock.recv_from(&mut buf).await {
                Ok((n, van)) => self.udp_pakket(&sock, &buf[..n], van),
                Err(e) => {
                    tracing::debug!("Mumble: UDP: {e}");
                    tokio::task::yield_now().await;
                }
            }
        }
    }

    fn udp_pakket(&self, sock: &tokio::net::UdpSocket, p: &[u8], van: SocketAddr) {
        if p.len() == 12 {
            let n = self.state.lock().unwrap().sessies.values().filter(|s| s.tx.is_some()).count() as u32;
            if let Some(a) = serverlijst_ping(p, 0x0001_0400, n, MAX_GEBRUIKERS, self.cfg.max_bandwidth) {
                let _ = sock.try_send_to(&a, van);
                return;
            }
        }
        if let Some((id, plain)) = self.udp_ontsleutel(p, van) {
            self.spraak(id, &plain, true);
        }
    }

    /// Versleuteld pakket → (sessie, onversleuteld legacy-pakket).
    fn udp_ontsleutel(&self, p: &[u8], van: SocketAddr) -> Option<(u32, Vec<u8>)> {
        if p.len() < 5 || p.len() > MAX_UDP {
            return None;
        }
        let mut st = self.state.lock().unwrap();
        let bekend = st.sessies.iter().find(|(_, s)| s.udp.adres == Some(van)).map(|(i, _)| *i);
        if let Some(s) = bekend.and_then(|id| st.sessies.get_mut(&id)) {
            if let Some(c) = s.udp.crypt.as_mut() {
                if let Some(plain) = c.decrypt(p) {
                    s.udp.ontvangen(van, is_spraak(&plain));
                    return Some((bekend?, plain));
                }
                // lange tijd niets goeds: de nonces lopen uiteen, vraag de client om de zijne (lege CryptSetup)
                if c.laatst_goed.elapsed() > RESYNC && s.udp.resync.is_none_or(|t| t.elapsed() > RESYNC) {
                    s.udp.resync = Some(Instant::now());
                    if let Some(tx) = &s.tx {
                        tracing::debug!("Mumble: UDP decrypt for {} failing, requesting nonce resync", s.naam);
                        let _ = tx.try_send(Arc::from(msg(t::CRYPT_SETUP, &CryptSetup::default())));
                    }
                }
            }
        }
        // onbekend adres (of een nieuw NAT-poortje): sessies zonder recent UDP-adres proberen, zelfde IP eerst
        let ip = kaal(van.ip());
        let mut kandidaten: Vec<(bool, u32)> = st
            .sessies
            .iter()
            .filter(|(i, s)| Some(**i) != bekend && s.udp.crypt.is_some() && !s.udp.recent())
            .map(|(i, s)| (s.udp.peer != Some(ip), *i))
            .collect();
        kandidaten.sort_unstable();
        for (_, id) in kandidaten {
            let Some(s) = st.sessies.get_mut(&id) else { continue };
            let Some(plain) = s.udp.crypt.as_mut().and_then(|c| c.decrypt(p)) else { continue };
            s.udp.ontvangen(van, is_spraak(&plain));
            tracing::info!("Mumble: {} uses UDP voice from {van}", s.naam);
            if let Some(oud) = bekend.and_then(|o| st.sessies.get_mut(&o)) {
                oud.udp.adres = None;
                oud.udp.actief = false;
            }
            return Some((id, plain));
        }
        None
    }

    /// `CryptSetup` van de client: zonder `client_nonce` wil hij onze nonce (resync), met wil hij de zijne zetten.
    pub(super) fn crypt_setup(&self, id: u32, c: CryptSetup) {
        let mut st = self.state.lock().unwrap();
        let Some(s) = st.sessies.get_mut(&id) else { return };
        let Some(cr) = s.udp.crypt.as_mut() else { return }; // UDP uit: negeren
        match c.client_nonce {
            Some(n) => {
                if cr.zet_decrypt_iv(&n) {
                    tracing::debug!("Mumble: {} crypt resync", s.naam);
                } else {
                    tracing::warn!("Mumble: {} sent an invalid client nonce ({} bytes)", s.naam, n.len());
                }
            }
            None => {
                let a = CryptSetup { key: None, client_nonce: None, server_nonce: Some(cr.encrypt_iv.to_vec()) };
                if let Some(tx) = &s.tx {
                    let _ = tx.try_send(Arc::from(msg(t::CRYPT_SETUP, &a)));
                }
            }
        }
    }

    /// Versleuteld via UDP naar deze sessie (als we een adres en sleutel hebben).
    pub(super) fn udp_stuur(&self, s: &mut Sessie, pakket: &[u8]) -> bool {
        let (Some(sock), Some(adres), Some(c)) = (self.udp.get(), s.udp.adres, s.udp.crypt.as_mut()) else { return false };
        let v = c.encrypt(pakket);
        sock.try_send_to(&v, adres).is_ok()
    }

    /// Spraakpakket naar één sessie: via UDP als die actief is, anders door de tunnel (`tunnel`: het ingepakte
    /// bericht, één keer gemaakt voor alle luisteraars). Bots en virtuele sprekers krijgen niets.
    pub(super) fn stuur_spraak(&self, s: &mut Sessie, pakket: &[u8], tunnel: &mut Option<Arc<[u8]>>) -> bool {
        if s.udp.actief() && self.udp_stuur(s, pakket) {
            return true;
        }
        let Some(tx) = &s.tx else { return false };
        let f = tunnel.get_or_insert_with(|| Arc::from(frame(t::UDP_TUNNEL, pakket))).clone();
        tx.try_send(f).is_ok()
    }
}
