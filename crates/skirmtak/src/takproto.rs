//! TAK Protocol versie 1 (protobuf) op de CoT-streams: zelf geschreven naar de openbare protocolbeschrijving
//! van TAK (`protocol.txt` en de `.proto`-berichten).
//!
//! Onderhandeling (spec "Streaming Connection Protocol Negotiation"):
//! 1. server → `t-x-takp-v` met `<TakControl><TakProtocolSupport version="1"/></TakControl>` (XML);
//! 2. client → `t-x-takp-q` met `<TakRequest version="1"/>` (XML), daarna zwijgt de client;
//! 3. server → `t-x-takp-r` met `<TakResponse status="true"/>` (XML) en vanaf dan alleen nog protobuf;
//!    de client ook.
//!
//! Framing per bericht: `0xbf`, lengte als varint, `TakMessage`. Binnen skirmtak blijft alles XML: we zetten
//! bij de grens om. Uitgaand gaat de hele `<detail>` in `xmlDetail` (de spec staat dat toe); binnenkomende
//! getypte velden (contact, group, track, …) worden weer XML-elementen.

use chrono::{DateTime, SecondsFormat, Utc};
use prost::Message;

pub const MAGIC: u8 = 0xbf;

#[derive(Clone, PartialEq, prost::Message)]
pub struct TakMessage {
    #[prost(message, optional, tag = "1")]
    pub tak_control: Option<TakControl>,
    #[prost(message, optional, tag = "2")]
    pub cot_event: Option<CotEvent>,
    #[prost(uint64, tag = "3")]
    pub submission_time: u64,
    #[prost(uint64, tag = "4")]
    pub creation_time: u64,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct TakControl {
    #[prost(uint32, tag = "1")]
    pub min_proto_version: u32,
    #[prost(uint32, tag = "2")]
    pub max_proto_version: u32,
    #[prost(string, tag = "3")]
    pub contact_uid: String,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct CotEvent {
    #[prost(string, tag = "1")]
    pub r#type: String,
    #[prost(string, tag = "2")]
    pub access: String,
    #[prost(string, tag = "3")]
    pub qos: String,
    #[prost(string, tag = "4")]
    pub opex: String,
    #[prost(string, tag = "5")]
    pub uid: String,
    #[prost(uint64, tag = "6")]
    pub send_time: u64,
    #[prost(uint64, tag = "7")]
    pub start_time: u64,
    #[prost(uint64, tag = "8")]
    pub stale_time: u64,
    #[prost(string, tag = "9")]
    pub how: String,
    #[prost(double, tag = "10")]
    pub lat: f64,
    #[prost(double, tag = "11")]
    pub lon: f64,
    #[prost(double, tag = "12")]
    pub hae: f64,
    #[prost(double, tag = "13")]
    pub ce: f64,
    #[prost(double, tag = "14")]
    pub le: f64,
    #[prost(message, optional, tag = "15")]
    pub detail: Option<Detail>,
    #[prost(string, tag = "16")]
    pub caveat: String,
    #[prost(string, tag = "17")]
    pub releaseable_to: String,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Detail {
    #[prost(string, tag = "1")]
    pub xml_detail: String,
    #[prost(message, optional, tag = "2")]
    pub contact: Option<Contact>,
    #[prost(message, optional, tag = "3")]
    pub group: Option<Group>,
    #[prost(message, optional, tag = "4")]
    pub precision_location: Option<PrecisionLocation>,
    #[prost(message, optional, tag = "5")]
    pub status: Option<Status>,
    #[prost(message, optional, tag = "6")]
    pub takv: Option<Takv>,
    #[prost(message, optional, tag = "7")]
    pub track: Option<Track>,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Contact {
    #[prost(string, tag = "1")]
    pub endpoint: String,
    #[prost(string, tag = "2")]
    pub callsign: String,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Group {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(string, tag = "2")]
    pub role: String,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct PrecisionLocation {
    #[prost(string, tag = "1")]
    pub geopointsrc: String,
    #[prost(string, tag = "2")]
    pub altsrc: String,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Status {
    #[prost(uint32, tag = "1")]
    pub battery: u32,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Takv {
    #[prost(string, tag = "1")]
    pub device: String,
    #[prost(string, tag = "2")]
    pub platform: String,
    #[prost(string, tag = "3")]
    pub os: String,
    #[prost(string, tag = "4")]
    pub version: String,
}

#[derive(Clone, PartialEq, prost::Message)]
pub struct Track {
    #[prost(double, tag = "1")]
    pub speed: f64,
    #[prost(double, tag = "2")]
    pub course: f64,
}

// ---------------- onderhandeling (XML) ----------------

fn ctl(uid: &str, ty: &str, inner: &str) -> String {
    let (nu, stale) = (crate::cot::ts(0), crate::cot::ts(60));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><event version="2.0" uid="{uid}" type="{ty}" time="{nu}" start="{nu}" stale="{stale}" how="m-g"><point lat="0.0" lon="0.0" hae="0.0" ce="999999" le="999999"/><detail><TakControl>{inner}</TakControl></detail></event>"#
    )
}

/// Server → client: wij kunnen versie 1.
pub fn aankondiging() -> String {
    ctl("protouid", "t-x-takp-v", r#"<TakProtocolSupport version="1"/>"#)
}

/// Server → client: antwoord op het verzoek.
pub fn antwoord(uid: &str, ok: bool) -> String {
    ctl(&crate::cot::esc(uid), "t-x-takp-r", &format!(r#"<TakResponse status="{ok}"/>"#))
}

/// Gevraagde versie uit een `t-x-takp-q`.
pub fn verzoek(xml: &str) -> Option<u32> {
    let doc = roxmltree::Document::parse(xml).ok()?;
    doc.descendants().find(|n| n.has_tag_name("TakRequest"))?.attribute("version")?.trim().parse().ok()
}

// ---------------- omzetten ----------------

fn ms(t: &str) -> u64 {
    DateTime::parse_from_rfc3339(t).map(|d| d.timestamp_millis().max(0) as u64).unwrap_or(0)
}

fn iso(ms: u64) -> String {
    DateTime::<Utc>::from_timestamp_millis(ms as i64).unwrap_or_default().to_rfc3339_opts(SecondsFormat::Millis, true)
}

fn varint(mut v: usize, out: &mut Vec<u8>) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// CoT-XML → één protobuf-frame (`0xbf`, varint-lengte, TakMessage).
pub fn naar_proto(xml: &str) -> Option<Vec<u8>> {
    // XML-declaratie mag ervoor staan; roxmltree kan daar prima mee overweg
    let doc = roxmltree::Document::parse(xml.trim()).ok()?;
    let ev = doc.root_element();
    if !ev.has_tag_name("event") {
        return None;
    }
    let a = |n: &str| ev.attribute(n).unwrap_or("").to_string();
    let point = ev.children().find(|n| n.has_tag_name("point"));
    let pf = |n: &str, d: f64| point.and_then(|p| p.attribute(n)).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(d);
    let xml_detail = ev
        .children()
        .find(|n| n.has_tag_name("detail"))
        .map(|d| {
            let r = d.range();
            let s = &doc.input_text()[r];
            // alles tussen <detail ...> en </detail>
            match (s.find('>'), s.rfind("</")) {
                (Some(b), Some(e)) if !s[..=b].ends_with("/>") && e > b => s[b + 1..e].trim().to_string(),
                _ => String::new(),
            }
        })
        .unwrap_or_default();
    let cot = CotEvent {
        r#type: a("type"),
        access: a("access"),
        qos: a("qos"),
        opex: a("opex"),
        caveat: a("caveat"),
        releaseable_to: a("releaseableTo"),
        uid: a("uid"),
        send_time: ms(&a("time")),
        start_time: ms(&a("start")),
        stale_time: ms(&a("stale")),
        how: a("how"),
        lat: pf("lat", 0.0),
        lon: pf("lon", 0.0),
        hae: pf("hae", 999999.0),
        ce: pf("ce", 999999.0),
        le: pf("le", 999999.0),
        detail: (!xml_detail.is_empty()).then(|| Detail { xml_detail, ..Default::default() }),
    };
    let body = TakMessage { cot_event: Some(cot), ..Default::default() }.encode_to_vec();
    let mut out = Vec::with_capacity(body.len() + 6);
    out.push(MAGIC);
    varint(body.len(), &mut out);
    out.extend_from_slice(&body);
    Some(out)
}

fn attr(out: &mut String, k: &str, v: &str) {
    if !v.is_empty() {
        out.push_str(&format!(r#" {k}="{}""#, crate::cot::esc(v)));
    }
}

/// TakMessage → CoT-XML (zonder declaratie). `None` als er geen CotEvent in zit (alleen TakControl).
pub fn naar_xml(msg: &[u8]) -> Option<String> {
    let m = TakMessage::decode(msg).ok()?;
    let e = m.cot_event?;
    if e.uid.is_empty() || e.r#type.is_empty() {
        return None;
    }
    let mut s = String::from(r#"<event version="2.0""#);
    for (k, v) in [("uid", &e.uid), ("type", &e.r#type), ("how", &e.how), ("access", &e.access), ("qos", &e.qos), ("opex", &e.opex), ("caveat", &e.caveat), ("releaseableTo", &e.releaseable_to)] {
        attr(&mut s, k, v);
    }
    for (k, v) in [("time", e.send_time), ("start", e.start_time), ("stale", e.stale_time)] {
        attr(&mut s, k, &iso(v));
    }
    s.push_str(&format!(r#"><point lat="{}" lon="{}" hae="{}" ce="{}" le="{}"/><detail>"#, e.lat, e.lon, e.hae, e.ce, e.le));
    if let Some(d) = e.detail {
        // eerst de getypte velden, maar niet als hetzelfde element al in xmlDetail staat (spec: xmlDetail wint)
        let staat = |naam: &str| d.xml_detail.contains(&format!("<{naam} ")) || d.xml_detail.contains(&format!("<{naam}>")) || d.xml_detail.contains(&format!("<{naam}/"));
        if let Some(c) = d.contact.filter(|_| !staat("contact")) {
            s.push_str("<contact");
            attr(&mut s, "endpoint", &c.endpoint);
            attr(&mut s, "callsign", &c.callsign);
            s.push_str("/>");
        }
        if let Some(g) = d.group.filter(|_| !staat("__group")) {
            s.push_str("<__group");
            attr(&mut s, "name", &g.name);
            attr(&mut s, "role", &g.role);
            s.push_str("/>");
        }
        if let Some(p) = d.precision_location.filter(|_| !staat("precisionlocation")) {
            s.push_str("<precisionlocation");
            attr(&mut s, "geopointsrc", &p.geopointsrc);
            attr(&mut s, "altsrc", &p.altsrc);
            s.push_str("/>");
        }
        if let Some(st) = d.status.filter(|_| !staat("status")) {
            s.push_str(&format!(r#"<status battery="{}"/>"#, st.battery));
        }
        if let Some(t) = d.takv.filter(|_| !staat("takv")) {
            s.push_str("<takv");
            attr(&mut s, "device", &t.device);
            attr(&mut s, "platform", &t.platform);
            attr(&mut s, "os", &t.os);
            attr(&mut s, "version", &t.version);
            s.push_str("/>");
        }
        if let Some(t) = d.track.filter(|_| !staat("track")) {
            s.push_str(&format!(r#"<track speed="{}" course="{}"/>"#, t.speed, t.course));
        }
        s.push_str(&d.xml_detail);
    }
    s.push_str("</detail></event>");
    Some(s)
}

/// Knipt een protobuf-stream in TakMessages.
#[derive(Default)]
pub struct Lezer {
    buf: Vec<u8>,
}

#[derive(Debug, PartialEq)]
pub enum Fout {
    /// geen 0xbf waar een bericht hoort te beginnen
    Magic,
    TeGroot,
}

impl Lezer {
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    /// Volgend bericht (zonder header), `Ok(None)` = meer data nodig.
    pub fn volgende(&mut self, max: usize) -> Result<Option<Vec<u8>>, Fout> {
        let Some(&m) = self.buf.first() else { return Ok(None) };
        if m != MAGIC {
            return Err(Fout::Magic);
        }
        let (mut len, mut shift, mut i) = (0usize, 0u32, 1usize);
        loop {
            let Some(&b) = self.buf.get(i) else { return Ok(None) };
            len |= ((b & 0x7f) as usize) << shift;
            i += 1;
            if b & 0x80 == 0 {
                break;
            }
            shift += 7;
            if shift > 28 {
                return Err(Fout::TeGroot);
            }
        }
        if len > max {
            return Err(Fout::TeGroot);
        }
        if self.buf.len() < i + len {
            return Ok(None);
        }
        let msg = self.buf[i..i + len].to_vec();
        self.buf.drain(..i + len);
        Ok(Some(msg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SA: &str = r#"<?xml version="1.0" encoding="UTF-8"?><event version="2.0" uid="ANDROID-hotel" type="a-f-G-U-C" how="m-g" time="2026-12-21T10:00:00.000Z" start="2026-12-21T10:00:00.000Z" stale="2026-12-21T10:05:00.000Z"><point lat="52.12" lon="5.21" hae="3.5" ce="9.9" le="9999999.0"/><detail><contact callsign="HOTEL" endpoint="*:-1:stcp"/><__group name="Blue" role="Medic"/><remarks>hoi &amp; doei</remarks></detail></event>"#;

    #[test]
    fn heen_en_terug() {
        let f = naar_proto(SA).unwrap();
        assert_eq!(f[0], MAGIC);
        let mut l = Lezer::default();
        l.push(&f[..5]);
        assert_eq!(l.volgende(1 << 20), Ok(None), "half bericht");
        l.push(&f[5..]);
        l.push(&naar_proto(SA).unwrap());
        let m = l.volgende(1 << 20).unwrap().unwrap();
        assert!(l.volgende(1 << 20).unwrap().is_some(), "tweede bericht");
        let x = naar_xml(&m).unwrap();
        let e = crate::cot::Event::parse(&x).unwrap();
        assert_eq!(e.uid, "ANDROID-hotel");
        assert_eq!(e.callsign.as_deref(), Some("HOTEL"));
        assert_eq!(e.group, Some(("Blue".into(), "Medic".into())));
        assert_eq!(e.remarks, "hoi & doei");
        assert_eq!((e.lat, e.lon), (52.12, 5.21));
        assert_eq!(e.stale, "2026-12-21T10:05:00.000Z");
    }

    #[test]
    fn getypte_velden_van_atak() {
        let m = TakMessage {
            cot_event: Some(CotEvent {
                r#type: "a-f-G-U-C".into(),
                uid: "ANDROID-golf".into(),
                how: "m-g".into(),
                send_time: 1_798_000_000_000,
                start_time: 1_798_000_000_000,
                stale_time: 1_798_000_300_000,
                lat: 52.0,
                lon: 5.0,
                detail: Some(Detail {
                    xml_detail: r#"<uid Droid="GOLF"/>"#.into(),
                    contact: Some(Contact { endpoint: "*:-1:stcp".into(), callsign: "GOLF".into() }),
                    group: Some(Group { name: "Red".into(), role: "Team Lead".into() }),
                    status: Some(Status { battery: 77 }),
                    track: Some(Track { speed: 1.5, course: 90.0 }),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        };
        let x = naar_xml(&m.encode_to_vec()).unwrap();
        assert!(roxmltree::Document::parse(&x).is_ok(), "{x}");
        let e = crate::cot::Event::parse(&x).unwrap();
        assert_eq!(e.callsign.as_deref(), Some("GOLF"));
        assert_eq!(e.group, Some(("Red".into(), "Team Lead".into())));
        assert_eq!(e.course, Some(90.0));
        assert!(x.contains(r#"<status battery="77"/>"#) && x.contains(r#"<uid Droid="GOLF"/>"#));
        // alleen TakControl: geen event
        assert!(naar_xml(&TakMessage { tak_control: Some(TakControl { min_proto_version: 1, max_proto_version: 1, ..Default::default() }), ..Default::default() }.encode_to_vec()).is_none());
    }

    #[test]
    fn onderhandeling() {
        assert!(aankondiging().contains(r#"type="t-x-takp-v""#));
        let q = r#"<event version="2.0" uid="abc" type="t-x-takp-q" time="x" start="x" stale="x" how="m-g"><point lat="0" lon="0" hae="0" ce="0" le="0"/><detail><TakControl><TakRequest version="1"/></TakControl></detail></event>"#;
        assert_eq!(verzoek(q), Some(1));
        assert!(antwoord("abc", true).contains(r#"<TakResponse status="true"/>"#));
        let mut l = Lezer::default();
        l.push(b"<event");
        assert_eq!(l.volgende(100), Err(Fout::Magic));
    }
}
