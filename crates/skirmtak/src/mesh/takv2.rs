//! TAKPacketV2 (Meshtastic poort 78, firmware ≥ 2.8, Meshtastic-app ≥ 2.8 met de lokale TAK-server).
//!
//! Op de draad: `[vlaggen][payload]`. Vlaggen `0xFF` = ruwe protobuf; `0x00`/`0x01` = zstd met het woordenboek
//! voor niet-vliegtuigen/vliegtuigen, zonder het zstd-magicnummer (github.com/meshtastic/TAKPacket-SDK,
//! WIRE_FORMAT.md). `0xFE`/`0xFD` (fragmenten) slaan we over.
//!
//! De woordenboeken (GPL-3.0, 512 kB + 4 kB) zitten niet in de binary: skirmtak haalt ze de eerste keer op en
//! bewaart ze in `<data>/meshtastic/`. Zonder woordenboek lezen we alleen ongecomprimeerde pakketten.
//! Zelf sturen we altijd ongecomprimeerd (`0xFF`); dat moet elke ontvanger kunnen lezen en een positie of
//! chat past ruim in één pakket.

use crate::cot::{self, esc, Event};
use prost::Message;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Grootste payload die de Meshtastic-apps versturen.
pub const MAX_WIRE: usize = 225;

#[derive(Clone, PartialEq, Message)]
pub struct TakPacketV2 {
    #[prost(int32, tag = "1")]
    pub cot_type_id: i32,
    #[prost(int32, tag = "2")]
    pub how: i32,
    #[prost(string, tag = "3")]
    pub callsign: String,
    #[prost(int32, tag = "4")]
    pub team: i32,
    #[prost(int32, tag = "5")]
    pub role: i32,
    #[prost(sfixed32, tag = "6")]
    pub latitude_i: i32,
    #[prost(sfixed32, tag = "7")]
    pub longitude_i: i32,
    /// meter (HAE)
    #[prost(sint32, tag = "8")]
    pub altitude: i32,
    /// cm/s
    #[prost(uint32, tag = "9")]
    pub speed: u32,
    /// graden × 100
    #[prost(uint32, tag = "10")]
    pub course: u32,
    #[prost(uint32, tag = "11")]
    pub battery: u32,
    #[prost(string, tag = "14")]
    pub uid: String,
    #[prost(string, tag = "15")]
    pub device_callsign: String,
    #[prost(uint32, tag = "16")]
    pub stale_seconds: u32,
    #[prost(string, tag = "17")]
    pub tak_version: String,
    #[prost(string, tag = "18")]
    pub tak_device: String,
    #[prost(string, tag = "19")]
    pub tak_platform: String,
    #[prost(string, tag = "20")]
    pub tak_os: String,
    #[prost(string, tag = "23")]
    pub cot_type_str: String,
    #[prost(string, tag = "24")]
    pub remarks: String,
    #[prost(message, optional, tag = "31")]
    pub chat: Option<GeoChatV2>,
    #[prost(bytes = "vec", optional, tag = "33")]
    pub raw_detail: Option<Vec<u8>>,
    #[prost(message, optional, tag = "35")]
    pub marker: Option<MarkerV2>,
    #[prost(message, optional, tag = "39")]
    pub emergency: Option<EmergencyV2>,
}

#[derive(Clone, PartialEq, Message)]
pub struct GeoChatV2 {
    #[prost(string, tag = "1")]
    pub message: String,
    /// uid van de ontvanger (leeg = iedereen)
    #[prost(string, optional, tag = "2")]
    pub to: Option<String>,
    /// in de praktijk: callsign van de afzender
    #[prost(string, optional, tag = "3")]
    pub to_callsign: Option<String>,
    #[prost(string, tag = "4")]
    pub receipt_for_uid: String,
    /// 0 = bericht, 1 = afgeleverd, 2 = gelezen
    #[prost(int32, tag = "5")]
    pub receipt_type: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct MarkerV2 {
    #[prost(int32, tag = "1")]
    pub kind: i32,
    #[prost(int32, tag = "2")]
    pub color: i32,
    #[prost(fixed32, tag = "3")]
    pub color_argb: u32,
    #[prost(bool, tag = "4")]
    pub readiness: bool,
    #[prost(string, tag = "5")]
    pub parent_uid: String,
    #[prost(string, tag = "6")]
    pub parent_type: String,
    #[prost(string, tag = "7")]
    pub parent_callsign: String,
    #[prost(string, tag = "8")]
    pub iconset: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct EmergencyV2 {
    /// 1 = 911, 2 = Ring The Bell, 3 = In Contact, 4 = Geo-fence, 5 = eigen, 6 = opheffen
    #[prost(int32, tag = "1")]
    pub r#type: i32,
    #[prost(string, tag = "2")]
    pub authoring_uid: String,
    #[prost(string, tag = "3")]
    pub cancel_reference_uid: String,
}

const HOWS: [&str; 8] = ["", "h-e", "m-g", "h-g-i-g-o", "m-r", "m-f", "m-p", "m-s"];
const NOOD: [&str; 7] = ["", "911 Alert", "Ring The Bell", "In Contact", "Geo-fence Breached", "Custom", ""];

include!("cottypes.rs");

pub fn cot_type(p: &TakPacketV2) -> String {
    let t = COT_TYPES.get(p.cot_type_id as usize).copied().unwrap_or_default();
    if t.is_empty() {
        p.cot_type_str.clone()
    } else {
        t.to_string()
    }
}

fn type_id(t: &str) -> (i32, String) {
    match COT_TYPES.iter().position(|x| !x.is_empty() && *x == t) {
        Some(i) => (i as i32, String::new()),
        None => (0, t.to_string()),
    }
}

// ---------------- woordenboeken en uitpakken ----------------

pub struct Woordenboeken {
    /// dictionary-id per vlag (0 = niet-vliegtuig, 1 = vliegtuig)
    ids: [Option<u32>; 2],
    decoder: Mutex<ruzstd::decoding::FrameDecoder>,
}

const BESTANDEN: [&str; 2] = ["dict_non_aircraft.zstd", "dict_aircraft.zstd"];

impl Woordenboeken {
    pub fn leeg() -> Woordenboeken {
        Woordenboeken { ids: [None, None], decoder: Mutex::new(ruzstd::decoding::FrameDecoder::new()) }
    }

    /// Laden uit `map`; ontbrekende eerst downloaden van `url` (leeg = niet downloaden).
    pub fn laden(map: &Path, url: &str) -> Woordenboeken {
        let mut w = Woordenboeken::leeg();
        let _ = std::fs::create_dir_all(map);
        let mut fd = ruzstd::decoding::FrameDecoder::new();
        for (i, naam) in BESTANDEN.iter().enumerate() {
            let pad: PathBuf = map.join(naam);
            if !pad.exists() && !url.is_empty() {
                match download(&format!("{}/{naam}", url.trim_end_matches('/'))) {
                    Ok(b) => {
                        let _ = std::fs::write(&pad, b);
                        tracing::info!("Meshtastic: downloaded TAK dictionary {naam}");
                    }
                    Err(e) => tracing::warn!("Meshtastic: failed to download TAK dictionary {naam}: {e} (place it in {})", map.display()),
                }
            }
            let Ok(b) = std::fs::read(&pad) else { continue };
            match ruzstd::decoding::Dictionary::decode_dict(&b) {
                Ok(d) => {
                    w.ids[i] = Some(d.id);
                    let _ = fd.add_dict(d);
                }
                Err(e) => tracing::warn!("Meshtastic: {} is not a zstd dictionary: {e:?}", pad.display()),
            }
        }
        w.decoder = Mutex::new(fd);
        w
    }

    pub fn compleet(&self) -> bool {
        self.ids.iter().all(Option::is_some)
    }

    /// Payload van poort 78 → TAKPacketV2.
    pub fn uitpakken(&self, b: &[u8]) -> anyhow::Result<TakPacketV2> {
        let (&vlag, body) = b.split_first().ok_or_else(|| anyhow::anyhow!("empty packet"))?;
        let ruw = match vlag {
            0xFF => body.to_vec(),
            0xFE | 0xFD => anyhow::bail!("fragment (not supported yet)"),
            v => {
                let i = (v & 0x3f) as usize;
                let id = self.ids.get(i).copied().flatten().ok_or_else(|| anyhow::anyhow!("dictionary {i} missing"))?;
                let mut src = Vec::with_capacity(body.len() + 4);
                src.extend_from_slice(&[0x28, 0xB5, 0x2F, 0xFD]);
                src.extend_from_slice(body);
                let mut r: &[u8] = &src;
                let mut fd = self.decoder.lock().unwrap();
                fd.init(&mut r).map_err(|e| anyhow::anyhow!("zstd header: {e:?}"))?;
                fd.force_dict(id).map_err(|e| anyhow::anyhow!("dictionary: {e:?}"))?;
                fd.decode_blocks(&mut r, ruzstd::decoding::BlockDecodingStrategy::UptoBytes(4097)).map_err(|e| anyhow::anyhow!("zstd: {e:?}"))?;
                let out = fd.collect().unwrap_or_default();
                anyhow::ensure!(out.len() <= 4096, "te groot uitgepakt");
                out
            }
        };
        Ok(TakPacketV2::decode(&ruw[..])?)
    }
}

fn download(url: &str) -> anyhow::Result<Vec<u8>> {
    use std::io::Read;
    let r = ureq::get(url).timeout(std::time::Duration::from_secs(20)).call()?;
    let mut v = vec![];
    r.into_reader().take(2 << 20).read_to_end(&mut v)?;
    anyhow::ensure!(v.len() > 1000, "te klein ({} bytes)", v.len());
    Ok(v)
}

// ---------------- TAKPacketV2 → CoT ----------------

/// Wat er binnenkwam, voor de gateway.
#[derive(Debug, PartialEq)]
pub enum Soort {
    Positie,
    Chat,
    Nood,
    Marker,
    Anders,
}

/// CoT-XML van een TAKPacketV2. `fallback_uid` voor pakketten zonder uid (trackers), `team`/`rol` als standaard.
pub fn naar_cot(p: &TakPacketV2, fallback_uid: &str, team: &str, rol: &str, via: &str) -> Option<(String, Soort)> {
    let typ = cot_type(p);
    let how = HOWS.get(p.how as usize).copied().filter(|h| !h.is_empty()).unwrap_or("m-g");
    let uid = if p.uid.is_empty() { fallback_uid.to_string() } else { p.uid.clone() };
    let (la, lo) = (p.latitude_i as f64 * 1e-7, p.longitude_i as f64 * 1e-7);
    let stale = if p.stale_seconds > 0 { p.stale_seconds as i64 } else { 300 };
    let hae = |xml: String| xml.replacen(r#"hae="0""#, &format!(r#"hae="{}""#, p.altitude), 1);
    if let Some(c) = &p.chat {
        if c.receipt_type != 0 || c.message.trim().is_empty() {
            return None; // leesbevestigingen niet doorgeven
        }
        // uid = GeoChat.<afzender>.<kamer>.<bericht-id>
        let rest = uid.strip_prefix("GeoChat.").unwrap_or(&uid);
        let (afzender, rest) = rest.split_once('.').unwrap_or((rest, ""));
        let (kamer, id) = rest.rsplit_once('.').unwrap_or(("All Chat Rooms", rest));
        let afzender = if afzender.is_empty() || afzender == uid { fallback_uid } else { afzender };
        let cs = c.to_callsign.clone().filter(|s| !s.is_empty()).or_else(|| (!p.callsign.is_empty()).then(|| p.callsign.clone())).unwrap_or_else(|| afzender.to_string());
        let id = if id.is_empty() { uuid::Uuid::new_v4().to_string() } else { id.to_string() };
        let xml = match c.to.as_deref().filter(|t| !t.is_empty() && *t != "All Chat Rooms") {
            Some(naar) => cot::chat_met_id(afzender, &cs, naar, naar, &c.message, &id).replacen("</detail>", &format!(r#"<marti><dest uid="{}"/></marti></detail>"#, esc(naar)), 1),
            None => {
                let k = if kamer.is_empty() { "All Chat Rooms" } else { kamer };
                cot::chat_met_id(afzender, &cs, k, k, &c.message, &id)
            }
        };
        return Some((xml, Soort::Chat));
    }
    if let Some(n) = &p.emergency {
        let cs = p.callsign.trim_end_matches("-Alert").to_string();
        let t = if typ.is_empty() { "b-a-o-tbl".to_string() } else { typ };
        let e = if n.r#type == 6 {
            format!(r#"<emergency cancel="true">{}</emergency>"#, esc(&cs))
        } else {
            format!(r#"<emergency type="{}">{}</emergency>"#, NOOD.get(n.r#type as usize).copied().unwrap_or("911 Alert"), esc(&cs))
        };
        let link = if n.authoring_uid.is_empty() { String::new() } else { format!(r#"<link uid="{}" type="a-f-G-U-C" relation="p-p"/>"#, esc(&n.authoring_uid)) };
        let d = format!(r#"{link}<contact callsign="{}"/>{e}<remarks>{} (via {via})</remarks>"#, esc(&p.callsign), esc(&p.remarks));
        return Some((hae(cot::event(&uid, &t, how, la, lo, stale, &d)), Soort::Nood));
    }
    if let Some(m) = &p.marker {
        let t = if typ.is_empty() { "b-m-p-s-m".to_string() } else { typ };
        let kleur = if m.color_argb != 0 { format!(r#"<color argb="{}"/>"#, m.color_argb as i32) } else { String::new() };
        let ouder = if m.parent_uid.is_empty() {
            String::new()
        } else {
            format!(r#"<link uid="{}" production_time="{}" type="{}" parent_callsign="{}" relation="p-p"/>"#, esc(&m.parent_uid), cot::ts(0), esc(&m.parent_type), esc(&m.parent_callsign))
        };
        let icoon = if m.iconset.is_empty() { String::new() } else { format!(r#"<usericon iconsetpath="{}"/>"#, esc(&m.iconset)) };
        let d = format!(r#"<contact callsign="{}"/>{ouder}{kleur}{icoon}<remarks>{}</remarks><archive/>"#, esc(&p.callsign), esc(&p.remarks));
        return Some((hae(cot::event(&uid, &t, how, la, lo, stale, &d)), Soort::Marker));
    }
    if let Some(raw) = &p.raw_detail {
        if !typ.is_empty() {
            let d = String::from_utf8_lossy(raw);
            if roxmltree::Document::parse(&format!("<detail>{d}</detail>")).is_ok() {
                return Some((hae(cot::event(&uid, &typ, how, la, lo, stale, &d)), Soort::Anders));
            }
        }
        return None;
    }
    // geen payload: positie (alleen a-*-*)
    let typ = if typ.is_empty() { "a-f-G-U-C".to_string() } else { typ };
    if !typ.starts_with("a-") || (la == 0.0 && lo == 0.0) {
        return None; // tekeningen, routes enz.: (nog) niet
    }
    let cs = if p.callsign.is_empty() { uid.clone() } else { p.callsign.clone() };
    let team = super::proto::team_name(p.team).unwrap_or(team);
    let rol = super::proto::role_name(p.role).unwrap_or(rol);
    let platform = if p.tak_platform.is_empty() { "TAK".to_string() } else { p.tak_platform.clone() };
    let status = if p.battery > 0 { format!(r#"<status battery="{}"/>"#, p.battery) } else { String::new() };
    let d = format!(
        r#"<contact callsign="{cs}"/><__group name="{team}" role="{rol}"/><uid Droid="{droid}"/><takv platform="{pf}" device="{dev}" os="{os}" version="{ver}"/><track course="{course:.1}" speed="{speed:.2}"/>{status}<remarks>via {via}</remarks>"#,
        cs = esc(&cs),
        team = esc(team),
        rol = esc(rol),
        droid = esc(if p.device_callsign.is_empty() { &cs } else { &p.device_callsign }),
        pf = esc(&format!("{platform} via Meshtastic")),
        dev = esc(&p.tak_device),
        os = esc(&p.tak_os),
        ver = esc(&p.tak_version),
        course = p.course as f64 / 100.0,
        speed = p.speed as f64 / 100.0,
        via = esc(via),
    );
    Some((hae(cot::event(&uid, &typ, how, la, lo, stale, &d)), Soort::Positie))
}

// ---------------- CoT → TAKPacketV2 ----------------

fn verpakken(p: &TakPacketV2) -> Option<Vec<u8>> {
    let mut v = vec![0xFF];
    v.extend(p.encode_to_vec());
    (v.len() <= MAX_WIRE).then_some(v)
}

/// Positie van een TAK-speler.
pub fn positie(e: &Event) -> Option<Vec<u8>> {
    let (id, s) = type_id(&e.cot_type);
    let (team, rol) = e.group.clone().unwrap_or_default();
    let p = TakPacketV2 {
        cot_type_id: id,
        cot_type_str: s,
        how: HOWS.iter().position(|h| !h.is_empty() && *h == e.how).unwrap_or(2) as i32,
        callsign: e.callsign.clone().unwrap_or_default(),
        team: super::proto::team_num(&team),
        role: super::proto::role_num(&rol),
        latitude_i: (e.lat * 1e7) as i32,
        longitude_i: (e.lon * 1e7) as i32,
        altitude: e.hae.clamp(-10_000.0, 100_000.0) as i32,
        speed: (e.speed.unwrap_or(0.0).max(0.0) * 100.0) as u32,
        course: (e.course.unwrap_or(0.0).max(0.0) * 100.0) as u32,
        uid: e.uid.clone(),
        device_callsign: e.uid.clone(),
        stale_seconds: 300,
        tak_platform: e.takv.as_ref().map(|t| t.platform.clone()).unwrap_or_default(),
        ..Default::default()
    };
    verpakken(&p)
}

/// Chat (iedereen of één uid). De uid van het bericht blijft gelijk, zodat dubbele ontvangst wegvalt.
pub fn chat(e: &Event, tekst: &str, naar: Option<&str>) -> Option<Vec<u8>> {
    let c = e.chat.as_ref()?;
    let cs = if c.sender.is_empty() { e.callsign.clone().unwrap_or_default() } else { c.sender.clone() };
    let mut t = tekst.to_string();
    loop {
        let p = TakPacketV2 {
            cot_type_id: 25, // b-t-f
            how: 3,
            uid: e.uid.clone(),
            stale_seconds: 60,
            chat: Some(GeoChatV2 { message: t.clone(), to: naar.map(str::to_string), to_callsign: Some(cs.clone()), ..Default::default() }),
            ..Default::default()
        };
        if let Some(v) = verpakken(&p) {
            return Some(v);
        }
        // te lang: inkorten
        let n = t.chars().count();
        if n < 10 {
            return None;
        }
        t = t.chars().take(n - n / 5).collect::<String>() + "…";
    }
}

/// Noodmelding of opheffen.
pub fn nood(e: &Event) -> Option<Vec<u8>> {
    let (kind, cancel) = e.emergency.clone()?;
    let t = if cancel {
        6
    } else {
        match kind.as_str() {
            "Ring The Bell" => 2,
            "In Contact" => 3,
            "Geo-fence Breached" => 4,
            "911 Alert" | "911" | "Alert" => 1,
            _ => 5,
        }
    };
    let (id, s) = type_id(&e.cot_type);
    let p = TakPacketV2 {
        cot_type_id: id,
        cot_type_str: s,
        how: 1,
        callsign: e.callsign.clone().unwrap_or_default(),
        latitude_i: (e.lat * 1e7) as i32,
        longitude_i: (e.lon * 1e7) as i32,
        uid: e.uid.clone(),
        stale_seconds: 300,
        remarks: e.remarks.chars().take(80).collect(),
        emergency: Some(EmergencyV2 { r#type: t, authoring_uid: e.links.first().cloned().unwrap_or_default(), cancel_reference_uid: String::new() }),
        ..Default::default()
    };
    verpakken(&p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positie_en_chat_heen_en_terug() {
        let xml = r#"<event version="2.0" uid="ANDROID-viper" type="a-f-G-U-C" how="m-g" time="2026-12-20T10:00:00Z" start="2026-12-20T10:00:00Z" stale="2026-12-20T10:06:00Z"><point lat="52.53" lon="5.52" hae="3" ce="5" le="9"/><detail><contact callsign="viper"/><__group name="Blue" role="Medic"/><track course="90" speed="1.5"/></detail></event>"#;
        let e = Event::parse(xml).unwrap();
        let b = positie(&e).unwrap();
        assert_eq!(b[0], 0xFF);
        let p = Woordenboeken::leeg().uitpakken(&b).unwrap();
        let (x, s) = naar_cot(&p, "MESH-!1", "Cyan", "Team Member", "LoRa").unwrap();
        assert_eq!(s, Soort::Positie);
        let t = Event::parse(&x).unwrap();
        assert_eq!(t.uid, "ANDROID-viper");
        assert_eq!(t.callsign.as_deref(), Some("viper"));
        assert_eq!(t.group, Some(("Blue".into(), "Medic".into())));
        assert!((t.lat - 52.53).abs() < 1e-6 && (t.course.unwrap() - 90.0).abs() < 0.1);

        let c = Event::parse(&cot::chat_met_id("ANDROID-viper", "viper", "All Chat Rooms", "All Chat Rooms", "contact bij de bunker", "abc123")).unwrap();
        let b = chat(&c, "contact bij de bunker", None).unwrap();
        let p = Woordenboeken::leeg().uitpakken(&b).unwrap();
        let (x, s) = naar_cot(&p, "MESH-!1", "Cyan", "Team Member", "LoRa").unwrap();
        assert_eq!(s, Soort::Chat);
        let t = Event::parse(&x).unwrap();
        assert_eq!(t.uid, c.uid, "zelfde bericht-uid na de omweg via LoRa");
        assert_eq!(t.remarks, "contact bij de bunker");
        assert_eq!(t.chat.unwrap().sender, "viper");
    }

    /// Dezelfde velden als TAKPacket-SDK/testdata/protobuf (pli_basic, geochat_dm, emergency_911).
    #[test]
    fn sdk_voorbeelden() {
        let w = Woordenboeken::leeg();
        let p = TakPacketV2 { cot_type_id: 1, how: 2, callsign: "testnode".into(), latitude_i: 331284000, longitude_i: -1072528000, altitude: 43, uid: "testnode".into(), device_callsign: "testnode".into(), stale_seconds: 45, ..Default::default() };
        let mut b = vec![0xFF];
        b.extend(p.encode_to_vec());
        let q = w.uitpakken(&b).unwrap();
        let (x, _) = naar_cot(&q, "x", "Cyan", "Team Member", "LoRa").unwrap();
        let e = Event::parse(&x).unwrap();
        assert_eq!((e.uid.as_str(), e.cot_type.as_str(), e.how.as_str()), ("testnode", "a-f-G-U-C", "m-g"));
        assert!((e.lat - 33.1284).abs() < 1e-6 && (e.lon + 107.2528).abs() < 1e-6 && e.hae == 43.0);

        let dm = TakPacketV2 {
            cot_type_id: 25,
            how: 3,
            uid: "GeoChat.ANDROID-0000000000000003.ANDROID-0000000000000004.e5f6a7b8".into(),
            stale_seconds: 60,
            chat: Some(GeoChatV2 { message: "cover by fire".into(), to: Some("ANDROID-0000000000000004".into()), to_callsign: Some("ETHEL".into()), ..Default::default() }),
            ..Default::default()
        };
        let (x, s) = naar_cot(&dm, "x", "Cyan", "Team Member", "LoRa").unwrap();
        assert_eq!(s, Soort::Chat);
        let e = Event::parse(&x).unwrap();
        assert_eq!(e.uid, "GeoChat.ANDROID-0000000000000003.ANDROID-0000000000000004.e5f6a7b8");
        assert_eq!(e.chat.as_ref().unwrap().sender, "ETHEL");
        assert_eq!(e.links, vec!["ANDROID-0000000000000003".to_string()]);
        assert!(e.dests.contains(&cot::Dest::Uid("ANDROID-0000000000000004".into())));

        let nood = TakPacketV2 {
            cot_type_id: 30,
            how: 1,
            callsign: "TESTNODE-04-Alert".into(),
            latitude_i: 331316000,
            longitude_i: -1072496000,
            uid: "emergency-01".into(),
            stale_seconds: 300,
            emergency: Some(EmergencyV2 { r#type: 1, authoring_uid: "ANDROID-0000000000000004".into(), ..Default::default() }),
            ..Default::default()
        };
        let (x, s) = naar_cot(&nood, "x", "Cyan", "Team Member", "LoRa").unwrap();
        assert_eq!(s, Soort::Nood);
        let e = Event::parse(&x).unwrap();
        assert_eq!(e.cot_type, "b-a-o-tbl");
        assert_eq!(e.emergency, Some(("911 Alert".into(), false)));
    }

    /// Echte gecomprimeerde frames van de SDK, als de woordenboeken en testbestanden er zijn
    /// (`SKIRMTAK_TAKV2_TEST=<map met dict_*.zstd en golden/*.bin>`).
    #[test]
    fn sdk_golden_gecomprimeerd() {
        let Ok(map) = std::env::var("SKIRMTAK_TAKV2_TEST") else { return };
        let map = Path::new(&map);
        let w = Woordenboeken::laden(map, "");
        assert!(w.compleet());
        for (naam, soort) in [("pli_basic", Soort::Positie), ("pli_full", Soort::Positie), ("geochat_simple", Soort::Chat), ("geochat_dm", Soort::Chat), ("emergency_911", Soort::Nood), ("emergency_cancel", Soort::Nood), ("marker_spot", Soort::Marker)] {
            let b = std::fs::read(map.join(format!("golden/{naam}.bin"))).unwrap();
            let p = w.uitpakken(&b).unwrap_or_else(|e| panic!("{naam}: {e}"));
            let verwacht = TakPacketV2::decode(&std::fs::read(map.join(format!("golden/{naam}.pb"))).unwrap()[..]).unwrap();
            assert_eq!(p, verwacht, "{naam}");
            let (x, s) = naar_cot(&p, "x", "Cyan", "Team Member", "LoRa").unwrap_or_else(|| panic!("{naam}: no CoT"));
            assert_eq!(s, soort, "{naam}");
            assert!(Event::parse(&x).is_some(), "{naam}: {x}");
        }
        let b = std::fs::read(map.join("golden/aircraft_adsb.bin")).unwrap();
        assert!(w.uitpakken(&b).is_ok(), "vliegtuigwoordenboek");
    }
}
