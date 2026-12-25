//! Cursor-on-Target (CoT): XML inlezen, berichten maken en een TCP-stroom in losse berichten knippen.
//! Het originele XML wordt ongewijzigd doorgestuurd; we lezen alleen wat nodig is voor routering en opslag.

use chrono::{Duration, SecondsFormat, Utc};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Event {
    pub uid: String,
    pub cot_type: String,
    pub how: String,
    pub time: String,
    pub stale: String,
    pub lat: f64,
    pub lon: f64,
    pub hae: f64,
    pub callsign: Option<String>,
    /// `<__group name role>`: teamkleur en rol.
    pub group: Option<(String, String)>,
    /// `<marti><dest callsign|uid|mission>`.
    pub dests: Vec<Dest>,
    pub takv: Option<Takv>,
    pub has_contact: bool,
    pub endpoint: Option<String>,
    pub chat: Option<Chat>,
    pub remarks: String,
    /// `<emergency type cancel>`.
    pub emergency: Option<(String, bool)>,
    /// uid's uit `<link uid>` (bijv. wat een `t-x-d-d` verwijdert).
    pub links: Vec<String>,
    /// `<track course speed>` (graden, m/s).
    pub course: Option<f64>,
    pub speed: Option<f64>,
    /// Punten (lat, lon) uit `<link point="lat,lon">` (lijnen en routes).
    pub punten: Vec<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Dest {
    Callsign(String),
    Uid(String),
    Mission(String),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Takv {
    pub device: String,
    pub os: String,
    pub platform: String,
    pub version: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Chat {
    pub chatroom: String,
    pub id: String,
    pub sender: String,
}

fn attr(n: roxmltree::Node, a: &str) -> String {
    n.attribute(a).unwrap_or_default().to_string()
}

fn num(n: roxmltree::Node, a: &str) -> f64 {
    n.attribute(a).and_then(|v| v.trim().parse().ok()).unwrap_or(0.0)
}

impl Event {
    /// Leest een `<event>`; `None` bij ongeldig XML of een ander root-element.
    pub fn parse(xml: &str) -> Option<Event> {
        let xml = &xml[xml.find("<event")?..];
        let doc = roxmltree::Document::parse(xml).ok()?;
        let ev = doc.root_element();
        if ev.tag_name().name() != "event" {
            return None;
        }
        let mut e = Event {
            uid: ev.attribute("uid")?.to_string(),
            cot_type: attr(ev, "type"),
            how: attr(ev, "how"),
            time: ev.attribute("time").or(ev.attribute("start")).unwrap_or_default().to_string(),
            stale: attr(ev, "stale"),
            ..Default::default()
        };
        for n in ev.descendants().filter(|n| n.is_element()) {
            match n.tag_name().name() {
                "point" => {
                    e.lat = num(n, "lat");
                    e.lon = num(n, "lon");
                    e.hae = num(n, "hae");
                }
                "contact" => {
                    e.has_contact = true;
                    if let Some(c) = n.attribute("callsign") {
                        e.callsign = Some(c.to_string());
                    }
                    e.endpoint = n.attribute("endpoint").map(str::to_string);
                }
                "__group" => e.group = Some((attr(n, "name"), attr(n, "role"))),
                "takv" => {
                    e.takv = Some(Takv {
                        device: attr(n, "device"),
                        os: attr(n, "os"),
                        platform: attr(n, "platform"),
                        version: attr(n, "version"),
                    })
                }
                "dest" => {
                    if let Some(m) = n.attribute("mission") {
                        e.dests.push(Dest::Mission(m.into()));
                    } else if let Some(c) = n.attribute("callsign").filter(|c| !c.is_empty()) {
                        e.dests.push(Dest::Callsign(c.into()));
                    } else if let Some(u) = n.attribute("uid").filter(|u| !u.is_empty()) {
                        e.dests.push(Dest::Uid(u.into()));
                    }
                }
                "__chat" => {
                    e.chat = Some(Chat {
                        chatroom: attr(n, "chatroom"),
                        id: attr(n, "id"),
                        sender: attr(n, "senderCallsign"),
                    })
                }
                "track" => {
                    e.course = n.attribute("course").and_then(|v| v.parse().ok());
                    e.speed = n.attribute("speed").and_then(|v| v.parse().ok());
                }
                "link" => {
                    if let Some(u) = n.attribute("uid") {
                        e.links.push(u.to_string());
                    }
                    if let Some(pt) = n.attribute("point") {
                        let mut d = pt.split(',').map(|x| x.trim().parse::<f64>());
                        if let (Some(Ok(la)), Some(Ok(lo))) = (d.next(), d.next()) {
                            e.punten.push([la, lo]);
                        }
                    }
                }
                "remarks" => e.remarks = n.text().unwrap_or_default().to_string(),
                "emergency" => {
                    let cancel = n.attribute("cancel") == Some("true");
                    let t = n.attribute("type").map(str::to_string).unwrap_or_else(|| "Emergency".into());
                    e.emergency = Some((t, cancel));
                }
                _ => {}
            }
        }
        Some(e)
    }

    /// Eigen positie van een telefoon (SA) — daaraan herkennen we wie er verbonden is.
    pub fn is_sa(&self) -> bool {
        self.has_contact && self.cot_type.starts_with("a-") && self.group.is_some()
    }

    pub fn is_ping(&self) -> bool {
        self.cot_type == "t-x-c-t"
    }
}

/// Een `<auth><cot username password uid/></auth>`-blok (ATAK-login zonder certificaat).
#[derive(Debug, Clone, PartialEq)]
pub struct Auth {
    pub username: String,
    pub password: String,
    pub uid: String,
}

impl Auth {
    pub fn parse(xml: &str) -> Option<Auth> {
        let doc = roxmltree::Document::parse(xml).ok()?;
        let cot = doc.descendants().find(|n| n.has_tag_name("cot"))?;
        Some(Auth { username: attr(cot, "username"), password: attr(cot, "password"), uid: attr(cot, "uid") })
    }
}

/// Eén bericht uit de stroom.
#[derive(Debug, Clone, PartialEq)]
pub enum Frame {
    Event(String),
    Auth(String),
}

/// Knipt een TCP-stroom in losse `<event>`/`<auth>`-berichten. ATAK stuurt geen lengte mee,
/// dus zoeken we het sluit-element. XML-declaraties en rommel tussen berichten worden overgeslagen.
#[derive(Default)]
pub struct Splitter {
    buf: Vec<u8>,
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

impl Splitter {
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    pub fn buffered(&self) -> usize {
        self.buf.len()
    }

    /// Wat nog in de buffer zit (bij overschakelen op protobuf).
    pub fn rest(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.buf)
    }

    /// Volgende complete frame, of `None` als er meer data nodig is.
    pub fn next_frame(&mut self) -> Option<Frame> {
        loop {
            let start = find(&self.buf, b"<")?;
            if start > 0 {
                self.buf.drain(..start);
            }
            let b = &self.buf;
            if b.starts_with(b"<?") {
                let end = find(b, b"?>")?;
                self.buf.drain(..end + 2);
                continue;
            }
            let (close, auth): (&[u8], bool) = if b.starts_with(b"<event") {
                (b"</event>", false)
            } else if b.starts_with(b"<auth") {
                (b"</auth>", true)
            } else {
                if b.len() < 6 {
                    return None; // misschien nog een half "<event"
                }
                // onbekend element: één byte overslaan en verder zoeken
                self.buf.drain(..1);
                continue;
            };
            // zelf-sluitend <event .../> komt in de praktijk niet voor; sluit-tag zoeken
            let end = find(b, close)? + close.len();
            let raw: Vec<u8> = self.buf.drain(..end).collect();
            let text = String::from_utf8_lossy(&raw).into_owned();
            return Some(if auth { Frame::Auth(text) } else { Frame::Event(text) });
        }
    }
}

// ---------- berichten maken ----------

pub fn ts(plus_s: i64) -> String {
    (Utc::now() + Duration::seconds(plus_s)).to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// XML-tekst veilig maken.
pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

#[allow(clippy::too_many_arguments)]
pub fn event(uid: &str, cot_type: &str, how: &str, lat: f64, lon: f64, stale_s: i64, detail: &str) -> String {
    let (t, stale) = (ts(0), ts(stale_s));
    format!(
        r#"<event version="2.0" uid="{uid}" type="{cot_type}" how="{how}" time="{t}" start="{t}" stale="{stale}"><point lat="{lat:.7}" lon="{lon:.7}" hae="0" ce="9999999" le="9999999"/><detail>{detail}</detail></event>"#,
        uid = esc(uid),
        cot_type = esc(cot_type)
    )
}

/// `<marti><dest callsign/></marti>` toevoegen, zodat het bericht alleen naar die telefoon gaat.
pub fn with_dest(xml: &str, callsign: &str) -> String {
    let dest = format!(r#"<marti><dest callsign="{}"/></marti>"#, esc(callsign));
    match xml.rfind("</detail>") {
        Some(i) => format!("{}{dest}{}", &xml[..i], &xml[i..]),
        None => xml.replacen("</event>", &format!("<detail>{dest}</detail></event>"), 1),
    }
}

/// Antwoord op een TAK-ping (`t-x-c-t`).
pub fn pong(uid: &str) -> String {
    event(&format!("{uid}-pong"), "t-x-c-t-r", "h-g-i-g-o", 0.0, 0.0, 10, "")
}

/// GeoChat van de server (callsign `afzender`) naar "All Chat Rooms" of één callsign/uid.
pub fn chat(sender_uid: &str, sender: &str, room: &str, room_id: &str, text: &str) -> String {
    chat_met_id(sender_uid, sender, room, room_id, text, &uuid::Uuid::new_v4().to_string())
}

/// GeoChat met een vaste bericht-id (zelfde bericht via twee wegen = zelfde uid, dus geen dubbele chat in ATAK).
pub fn chat_met_id(sender_uid: &str, sender: &str, room: &str, room_id: &str, text: &str, id: &str) -> String {
    let d = format!(
        r#"<__chat parent="RootContactGroup" groupOwner="false" messageId="{mid}" chatroom="{k}" id="{ki}" senderCallsign="{cs}"><chatgrp uid0="{uid}" uid1="{ki}" id="{ki}"/></__chat><link uid="{uid}" type="a-f-G-U-C" relation="p-p"/><remarks source="BAO.F.ATAK.{uid}" to="{ki}" time="{t}">{tekst}</remarks>"#,
        k = esc(room),
        ki = esc(room_id),
        cs = esc(sender),
        uid = esc(sender_uid),
        t = ts(0),
        tekst = esc(text),
        mid = esc(id)
    );
    event(&format!("GeoChat.{sender_uid}.{room_id}.{id}"), "b-t-f", "h-g-i-g-o", 0.0, 0.0, 86400, &d)
}

/// Bestand aanbieden aan telefoons (`b-f-t-r`): ATAK vraagt of het gedownload moet worden en haalt het
/// met het clientcertificaat op van `url` (Marti, /Marti/sync/content?hash=…).
pub fn fileshare(sender_uid: &str, sender: &str, filename: &str, url: &str, sha256: &str, size: usize) -> String {
    let id = uuid::Uuid::new_v4();
    let name = filename.trim_end_matches(".zip");
    let d = format!(
        r#"<fileshare filename="{f}" senderUrl="{u}" sizeInBytes="{size}" sha256="{h}" senderUid="{su}" senderCallsign="{sc}" name="{n}"/><ackrequest uid="{id}" ackrequested="false" tag="{n}"/>"#,
        f = esc(filename),
        u = esc(url),
        h = esc(sha256),
        su = esc(sender_uid),
        sc = esc(sender),
        n = esc(name)
    );
    event(&id.to_string(), "b-f-t-r", "h-e", 0.0, 0.0, 3600, &d)
}

/// Bericht verwijderen bij alle telefoons (marker, tekening, verlopen speler).
pub fn delete(sender_uid: &str, uid: &str) -> String {
    let d = format!(r#"<link uid="{}" relation="none" type="none"/><__forcedelete/>"#, esc(uid));
    event(&format!("{sender_uid}-del-{}", Utc::now().timestamp_millis()), "t-x-d-d", "h-g-i-g-o", 0.0, 0.0, 20, &d)
}

/// Puntmarker (bijv. via de REST-API).
pub fn marker(uid: &str, cot_type: &str, name: &str, lat: f64, lon: f64, remarks: &str, stale_s: i64) -> String {
    let d = format!(r#"<contact callsign="{}"/><remarks>{}</remarks><archive/>"#, esc(name), esc(remarks));
    event(uid, cot_type, "h-g-i-g-o", lat, lon, stale_s, &d)
}

/// Lijn over meerdere punten (ATAK-tekening `u-d-f`) in een ARGB-kleur, bijv. een aanvals- of flankroute.
/// Het event staat op het eerste punt; de lijn zelf zit in de `<link point>`-elementen.
pub fn lijn(uid: &str, naam: &str, punten: &[[f64; 2]], argb: u32, remarks: &str, stale_s: i64) -> String {
    let [la, lo] = punten.first().copied().unwrap_or([0.0, 0.0]);
    let mut d = String::new();
    for [a, b] in punten {
        d += &format!(r#"<link point="{a:.7},{b:.7}"/>"#);
    }
    d += &format!(
        r#"<strokeColor value="{}"/><strokeWeight value="4.0"/><strokeStyle value="solid"/><labels_on value="true"/><contact callsign="{}"/><remarks>{}</remarks><archive/>"#,
        argb as i32,
        esc(naam),
        esc(remarks)
    );
    event(uid, "u-d-f", "h-e", la, lo, stale_s, &d)
}

/// Noodmelding/omroep (`b-a-o-*`); `cancel` haalt hem weg.
pub fn emergency(uid: &str, callsign: &str, kind: &str, lat: f64, lon: f64, text: &str, cancel: bool) -> String {
    let (t, e) = if cancel {
        ("b-a-o-can", format!(r#"<emergency cancel="true">{}</emergency>"#, esc(callsign)))
    } else {
        let t = match kind {
            "911" | "Alert" => "b-a-o-tbl",
            "In Contact" => "b-a-o-opn",
            "Geo-fence Breached" => "b-a-g",
            _ => "b-a-o-pan", // Ring The Bell
        };
        (t, format!(r#"<emergency type="{}">{}</emergency>"#, esc(kind), esc(callsign)))
    };
    let d = format!(r#"<contact callsign="{}-Alert"/>{e}<remarks>{}</remarks>"#, esc(callsign), esc(text));
    event(&format!("{uid}-9-1-1"), t, "h-e", lat, lon, 3600, &d)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SA: &str = r#"<?xml version="1.0" encoding="UTF-8"?><event version="2.0" uid="ANDROID-abc" type="a-f-G-U-C" how="m-g" time="2026-12-20T10:00:00Z" start="2026-12-20T10:00:00Z" stale="2026-12-20T10:06:00Z"><point lat="52.53" lon="5.52" hae="3" ce="5" le="9"/><detail><takv device="Pixel" platform="ATAK-CIV" os="34" version="5.6"/><contact endpoint="*:-1:stcp" callsign="viper"/><__group name="Cyan" role="Team Member"/></detail></event>"#;

    #[test]
    fn lijn_heen_en_terug() {
        let x = lijn("r1", "Flank links", &[[52.1, 5.1], [52.2, 5.2], [52.3, 5.3]], 0xFFE53935, "aanval", 600);
        let e = Event::parse(&x).unwrap();
        assert_eq!(e.cot_type, "u-d-f");
        assert_eq!(e.punten.len(), 3);
        assert!((e.punten[2][1] - 5.3).abs() < 1e-9);
        assert_eq!(e.callsign.as_deref(), Some("Flank links"));
        assert!(x.contains(r#"<strokeColor value="-1754827"/>"#));
    }

    #[test]
    fn sa_lezen() {
        let e = Event::parse(SA).unwrap();
        assert_eq!(e.uid, "ANDROID-abc");
        assert_eq!(e.callsign.as_deref(), Some("viper"));
        assert_eq!(e.group, Some(("Cyan".into(), "Team Member".into())));
        assert_eq!(e.takv.as_ref().unwrap().platform, "ATAK-CIV");
        assert!(e.is_sa());
        assert!((e.lat - 52.53).abs() < 1e-9);
    }

    #[test]
    fn chat_met_dest() {
        let x = r#"<event version="2.0" uid="GeoChat.a.b.c" type="b-t-f" how="h-g-i-g-o" time="t" start="t" stale="t"><point lat="0" lon="0" hae="0" ce="0" le="0"/><detail><__chat chatroom="romeo" id="ANDROID-r" senderCallsign="viper"/><marti><dest callsign="romeo"/><dest uid="ANDROID-x"/></marti><remarks>hoi &amp; doei</remarks></detail></event>"#;
        let e = Event::parse(x).unwrap();
        assert_eq!(e.dests, vec![Dest::Callsign("romeo".into()), Dest::Uid("ANDROID-x".into())]);
        assert_eq!(e.remarks, "hoi & doei");
        assert_eq!(e.chat.unwrap().chatroom, "romeo");
    }

    #[test]
    fn splitter_knipt() {
        let mut s = Splitter::default();
        let auth = r#"<auth><cot username="romeo" password="geheim" uid="ANDROID-r"/></auth>"#;
        let data = format!("{auth}\n{SA}{}", &SA[..100]);
        s.push(&data.as_bytes()[..30]);
        assert_eq!(s.next_frame(), None);
        s.push(&data.as_bytes()[30..]);
        match s.next_frame() {
            Some(Frame::Auth(a)) => assert_eq!(Auth::parse(&a).unwrap().username, "romeo"),
            f => panic!("{f:?}"),
        }
        match s.next_frame() {
            Some(Frame::Event(e)) => assert_eq!(Event::parse(&e).unwrap().uid, "ANDROID-abc"),
            f => panic!("{f:?}"),
        }
        assert_eq!(s.next_frame(), None);
        s.push(SA[100..].as_bytes());
        assert!(matches!(s.next_frame(), Some(Frame::Event(_))));
    }

    #[test]
    fn gemaakte_berichten_terug_te_lezen() {
        let c = Event::parse(&chat("SKIRMTAK", "HQ", "All Chat Rooms", "All Chat Rooms", "stop <nu>")).unwrap();
        assert_eq!(c.remarks, "stop <nu>");
        assert_eq!(c.chat.unwrap().sender, "HQ");
        let n = Event::parse(&emergency("x", "HQ", "Ring The Bell", 1.0, 2.0, "cease fire", false)).unwrap();
        assert_eq!(n.emergency, Some(("Ring The Bell".into(), false)));
        assert_eq!(Event::parse(&pong("ANDROID-1")).unwrap().cot_type, "t-x-c-t-r");
    }
}
