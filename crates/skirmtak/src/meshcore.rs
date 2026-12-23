//! MeshCore Open TAK, proef: alleen teamposities via een apart TLS-account.
//! Houd gateway en deelnemers gescheiden, ook bij replay en verbreken.
use crate::blok::Blokkades;
use crate::cot::{self, Frame, Splitter};
use crate::hub::{Hub, ALL, ANON};
use chrono::{DateTime, SecondsFormat, Utc};
use skirmtak_api::{MeshCoreGateway, MeshCorePosition, MeshCoreStatus, User};
use std::collections::{BTreeMap, HashSet};
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

const CAPACITY: usize = 256;
const MAX_XML: usize = 16 * 1024;

pub struct Gateway {
    cfg: MeshCoreGateway,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    connection: Option<u64>,
    positions: BTreeMap<String, MeshCorePosition>,
    accepted: u64,
    rejected: u64,
    duplicates: u64,
}

pub fn gateways(config: &[MeshCoreGateway]) -> anyhow::Result<Vec<Gateway>> {
    let mut users = HashSet::new();
    let mut groups = HashSet::new();
    let slug = |s: &str| (1..=48).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    let mut result = vec![];
    for cfg in config {
        anyhow::ensure!(
            slug(&cfg.username) && slug(&cfg.event) && slug(&cfg.group) && cfg.group != ANON && cfg.group != ALL,
            "MeshCore: gebruik een account, evenement en eigen groep van 1–48 letters, cijfers, - of _"
        );
        anyhow::ensure!(
            users.insert(cfg.username.to_ascii_lowercase()) && groups.insert(cfg.group.to_ascii_lowercase()),
            "MeshCore: gebruik elk account en elke groep maar één keer"
        );
        result.push(Gateway { cfg: cfg.clone(), state: Mutex::default() });
    }
    Ok(result)
}

impl Gateway {
    pub fn matches(&self, user: &str) -> bool {
        self.cfg.username.eq_ignore_ascii_case(user)
    }

    pub fn accepts(&self, u: &User) -> bool {
        self.matches(&u.username) && u.active && u.role == "user" && u.groups == std::slice::from_ref(&self.cfg.group)
    }

    pub fn status(&self, hub: &Hub, u: &User) -> Option<MeshCoreStatus> {
        if !u.is_admin() || !(u.is_server_admin() || u.groups.contains(&self.cfg.group)) {
            return None;
        }
        let mut st = self.state.lock().unwrap();
        let now = Utc::now().timestamp();
        st.positions.retain(|_, p| p.stale > now);
        Some(MeshCoreStatus {
            gateway: self.cfg.clone(),
            connected: st.connection.is_some_and(|id| hub.client(id).is_some()),
            accepted: st.accepted,
            rejected: st.rejected,
            duplicates: st.duplicates,
            positions: st.positions.values().cloned().collect(),
        })
    }

    pub fn replay(&self, hub: &Hub, id: u64) {
        if !hub.client(id).is_some_and(|c| c.groups.contains(&self.cfg.group)) {
            return;
        }
        let now = Utc::now().timestamp();
        let st = self.state.lock().unwrap();
        for p in st.positions.values().filter(|p| p.stale > now) {
            hub.meshcore_position(&self.cfg.group, position_xml(p).into(), Some(id));
        }
    }

    fn connect(&self, hub: &Hub, peer: SocketAddr, u: User) -> Option<(u64, tokio::sync::mpsc::Receiver<std::sync::Arc<str>>)> {
        let mut st = self.state.lock().unwrap();
        if !self.accepts(&u) || st.connection.is_some_and(|id| hub.client(id).is_some()) {
            return None;
        }
        let pair = hub.register(peer, "meshcore", Some(u.username), u.groups);
        st.connection = Some(pair.0);
        Some(pair)
    }

    pub async fn receive<S: AsyncRead + AsyncWrite + Unpin>(&self, app: &crate::App, mut socket: S, peer: SocketAddr, account: User) {
        let Some((id, mut rx)) = self.connect(&app.hub, peer, account) else { return };
        let mut split = Splitter::default();
        let mut buf = [0; 8192];
        let limit = app.cfg.cot.max_message.min(MAX_XML);
        'read: loop {
            let n = tokio::select! {
                _ = rx.recv() => break, // beheerder verbreekt verbinding of trekt certificaat in
                result = tokio::time::timeout(Duration::from_secs(120), socket.read(&mut buf)) => match result {
                    Ok(Ok(n)) if n > 0 => n,
                    _ => break,
                }
            };
            split.push(&buf[..n]);
            while let Some(frame) = split.next_frame() {
                let Frame::Event(xml) = frame else { break 'read };
                if xml.len() > limit || app.hub.client(id).is_none() {
                    break 'read;
                }
                if let Some(ping) = cot::Event::parse(&xml).filter(|e| e.is_ping()) {
                    let pong = cot::pong(&ping.uid);
                    if !matches!(tokio::time::timeout(Duration::from_secs(5), socket.write_all(pong.as_bytes())).await, Ok(Ok(()))) {
                        break 'read;
                    }
                } else {
                    self.ingest(&app.hub, id, &app.blok, &xml, Utc::now());
                }
            }
            if split.buffered() > limit {
                break;
            }
        }
        app.hub.unregister(id);
    }

    fn ingest(&self, hub: &Hub, id: u64, blocked: &Blokkades, xml: &str, now: DateTime<Utc>) {
        let mut st = self.state.lock().unwrap();
        if st.connection != Some(id) || hub.client(id).is_none() {
            return;
        }
        st.positions.retain(|_, p| p.stale > now.timestamp());
        // De eigen positie van de gatewaytelefoon (elke 30 s) is geen teamlid: stil negeren.
        if cot::Event::parse(xml).is_some_and(|e| e.is_sa() && !e.uid.starts_with("VOX-")) {
            return;
        }
        let Some(p) = position(xml, &self.cfg, blocked, now) else {
            st.rejected += 1;
            return;
        };
        if let Some(previous) = st.positions.get(&p.uid) {
            if p.time <= previous.time {
                st.duplicates += 1;
                return;
            }
        } else if st.positions.len() >= CAPACITY {
            st.rejected += 1;
            return;
        }
        hub.meshcore_position(&self.cfg.group, position_xml(&p).into(), None);
        st.accepted += 1;
        st.positions.insert(p.uid.clone(), p);
    }
}

fn position(xml: &str, cfg: &MeshCoreGateway, blocked: &Blokkades, now: DateTime<Utc>) -> Option<MeshCorePosition> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    let root = doc.root_element();
    if !root.has_tag_name("event") || root.attribute("type")? != "a-f-G-U-C" {
        return None;
    }
    let raw = root.attribute("uid")?;
    let key = raw.strip_prefix("VOX-")?;
    if key.len() != 8 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let uid = format!("MC.{}.{}.{}", cfg.event, cfg.group, key.to_ascii_lowercase());
    if blocked.is(raw) || blocked.is(&uid) {
        return None;
    }
    let time = DateTime::parse_from_rfc3339(root.attribute("time")?).ok()?.timestamp();
    let stale = DateTime::parse_from_rfc3339(root.attribute("stale")?).ok()?.timestamp().min(time + 900);
    let received = now.timestamp();
    if stale <= received || stale <= time || time > received + 30 {
        return None;
    }
    let mut point = None;
    let mut detail = None;
    for n in root.children().filter(|n| n.is_element()) {
        match n.tag_name().name() {
            "point" if point.is_none() => point = Some(n),
            "detail" if detail.is_none() => detail = Some(n),
            _ => return None,
        }
    }
    let point = point?;
    let lat = point.attribute("lat")?.parse().ok()?;
    let lon = point.attribute("lon")?.parse().ok()?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) || point.children().any(|n| n.is_element()) {
        return None;
    }
    let mut callsign = None;
    let mut battery = None;
    let mut group = false;
    for n in detail?.children().filter(|n| n.is_element()) {
        if n.children().any(|child| child.is_element()) {
            return None;
        }
        match n.tag_name().name() {
            "contact" if callsign.is_none() => callsign = Some(n.attribute("callsign")?.trim()),
            "__group" if !group => group = true,
            "status" => battery = n.attribute("battery").and_then(|b| b.parse().ok()).filter(|b| *b <= 100),
            "track" | "remarks" | "takv" => {}
            _ => return None,
        }
    }
    let callsign = callsign?;
    if !group || callsign.is_empty() || callsign.len() > 64 || callsign.chars().any(char::is_control) {
        return None;
    }
    Some(MeshCorePosition { uid, callsign: callsign.into(), lat, lon, battery, time, received, stale })
}

/// Bouw de CoT opnieuw op: geen vrije tekst, bestemmingen of onbekende XML van de gateway.
fn position_xml(p: &MeshCorePosition) -> String {
    let ts = |s| DateTime::<Utc>::from_timestamp(s, 0).unwrap().to_rfc3339_opts(SecondsFormat::Secs, true);
    let (time, stale) = (ts(p.time), ts(p.stale));
    let (uid, name, lat, lon) = (&p.uid, cot::esc(&p.callsign), p.lat, p.lon);
    format!(
        r#"<event version="2.0" uid="{uid}" type="a-f-G-U-C" how="m-g" time="{time}" start="{time}" stale="{stale}"><point lat="{lat}" lon="{lon}" hae="0" ce="9999999" le="9999999"/><detail><contact callsign="MC · {name}"/><__group name="Cyan" role="Team Member"/><remarks>MeshCore</remarks></detail></event>"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn config() -> MeshCoreGateway {
        MeshCoreGateway { username: "mc-blauw".into(), group: "Blauw".into(), event: "veld1".into() }
    }

    fn account() -> User {
        User { username: "mc-blauw".into(), groups: vec!["Blauw".into()], active: true, role: "user".into(), created: String::new() }
    }

    fn sample() -> String {
        cot::event("VOX-0102abcd", "a-f-G-U-C", "m-g", 52.3, 5.2, 900,
            r#"<contact callsign="A &amp; B"/><__group name="Red" role="HQ"/><status battery="63"/><remarks>privé</remarks>"#)
    }

    #[test]
    fn gateway_requires_scoped_user_and_unique_team() {
        assert!(gateways(&[]).unwrap().is_empty());
        for group in [ALL, ANON, "", "a.b"] {
            assert!(gateways(&[MeshCoreGateway { group: group.into(), ..config() }]).is_err());
        }
        assert!(gateways(&[config(), MeshCoreGateway { username: "ander".into(), ..config() }]).is_err());
        let gw = gateways(&[config()]).unwrap().pop().unwrap();
        assert!(gw.accepts(&account()));
        for user in [
            User { role: "admin".into(), ..account() },
            User { active: false, ..account() },
            User { groups: vec!["Blauw".into(), ALL.into()], ..account() },
            User { groups: vec!["Rood".into()], ..account() },
        ] {
            assert!(!gw.accepts(&user));
        }
    }

    #[test]
    fn normalize_and_reject_invalid_or_directed_messages() {
        let input = sample();
        let now = Utc::now();
        let parse = |s: &str| position(s, &config(), &Blokkades::default(), now);
        let p = parse(&input).unwrap();
        assert_eq!(p.uid, "MC.veld1.Blauw.0102abcd");
        assert_eq!(p.battery, Some(63));
        let output = position_xml(&p);
        assert!(!output.contains("privé") && !output.contains("HQ"));
        assert_eq!(cot::Event::parse(&output).unwrap().callsign.as_deref(), Some("MC · A & B"));
        for xml in [
            input.replace("0102abcd", "not-a-key"),
            input.replace("52.3000000", "NaN"),
            input.replace("52.3000000", "91"),
            input.replace("lat=", "other="),
            input.replace("5.2000000", "-181"),
            input.replace("a-f-G-U-C", "b-t-f"),
            input.replace("<detail>", "<detail><emergency/>"),
            input.replace("<detail>", "<detail><__chat/>"),
            input.replace("<detail>", "<detail><unknown/>"),
            cot::with_dest(&input, "Rood"),
        ] {
            assert!(parse(&xml).is_none(), "{xml}");
        }
        assert!(position(&input, &config(), &Default::default(), now + chrono::Duration::minutes(16)).is_none());
        assert!(position(&input, &config(), &Default::default(), now - chrono::Duration::minutes(2)).is_none());
    }

    #[tokio::test]
    async fn isolation_expiry_and_reconnect() {
        let hub = Hub::new(Db::memory(), None, true);
        let gw = gateways(&[config()]).unwrap().pop().unwrap();
        let peer = "127.0.0.1:1234".parse().unwrap();
        let (id, mut rx) = gw.connect(&hub, peer, account()).unwrap();
        assert!(gw.connect(&hub, peer, account()).is_none());
        let mut other = Vec::new();
        for (transport, group) in [("tls", "Rood"), ("tcp", "Blauw"), ("tls", ALL), ("federatie", "Blauw")] {
            other.push(hub.register(peer, transport, None, vec![group.into()]).1);
        }
        let (blue, mut receiver) = hub.register(peer, "tls", None, vec!["Blauw".into()]);
        let mut feed = hub.subscribe();
        let input = sample();
        let blocked = Blokkades::default();
        gw.ingest(&hub, id, &blocked, &input, Utc::now());
        assert!(receiver.try_recv().unwrap().contains("MC.veld1.Blauw.0102abcd"));
        assert!(other.iter_mut().all(|r| r.try_recv().is_err()));
        assert!(feed.try_recv().is_err() && hub.latest_all().is_empty());
        assert!(hub.client(id).unwrap().uid.is_none());
        assert!(gw.status(&hub, &account()).is_none());
        let admin = User { role: "admin".into(), ..account() };
        assert!(gw.status(&hub, &User { groups: vec!["Rood".into()], ..admin.clone() }).is_none());
        assert!(gw.status(&hub, &admin).unwrap().connected);
        let own = cot::event("ANDROID-gw", "a-f-G-U-C", "m-g", 52.0, 5.0, 60, r#"<contact callsign="gw"/><__group name="Cyan" role="Team Member"/>"#);
        gw.ingest(&hub, id, &blocked, &own, Utc::now());
        let s = gw.status(&hub, &admin).unwrap();
        assert_eq!((s.accepted, s.rejected, s.positions.len()), (1, 0, 1));
        assert!(receiver.try_recv().is_err());
        hub.send_to(id, "geen retour".into());
        assert!(rx.try_recv().is_err());
        hub.unregister(id);
        assert!(!gw.status(&hub, &admin).unwrap().connected);
        let (new, _rx) = gw.connect(&hub, peer, account()).unwrap();
        gw.ingest(&hub, new, &blocked, &input, Utc::now());
        assert_eq!(gw.status(&hub, &admin).unwrap().duplicates, 1);
        gw.state.lock().unwrap().positions.values_mut().next().unwrap().stale = Utc::now().timestamp() - 1;
        gw.replay(&hub, blue);
        assert!(receiver.try_recv().is_err());
        assert!(gw.status(&hub, &admin).unwrap().positions.is_empty());
    }
}
