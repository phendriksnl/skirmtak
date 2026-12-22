//! Pure-Rust MAVLink v1/v2 → CoT converter & optionele UDP-listener (nul extra dependencies, `MIT OR Apache-2.0`).
//!
//! Zet `GLOBAL_POSITION_INT` (msgid 33) pakketten van o.a. ELRS/MAVLink, ArduPilot of PX4
//! direct om naar een ATAK/SkirmTAK drone-track (`a-f-A-M-F-Q`) met CRC-16/X.25-controle
//! en automatische vervaltijd (`stale = +15 s`).
//!
//! Inschakelen via omgevingsvariabele `SKIRMTAK_MAVLINK_UDP`, bijv. `127.0.0.1:14550`.

use crate::{cot, hub, App};
use std::sync::Arc;
use tokio::net::UdpSocket;

/// MAVLink `CRC_EXTRA` voor `GLOBAL_POSITION_INT` (msgid 33).
const CRC_EXTRA_GLOBAL_POSITION_INT: u8 = 104;

/// `GLOBAL_POSITION_INT` bericht uit een MAVLink v1/v2 frame.
#[derive(Clone, Debug, PartialEq)]
pub struct MavPositie {
    pub sysid: u8,
    pub compid: u8,
    pub lat: f64,
    pub lon: f64,
    pub alt_m: f64,
    pub heading_deg: Option<f64>,
}

impl MavPositie {
    /// Bouw een ATAK/SkirmTAK-compatibel CoT XML drone-event (`stale` = +15 s).
    pub fn to_cot(&self, callsign_prefix: &str) -> String {
        let uid = format!("MAV-{}-{}", self.sysid, self.compid);
        let callsign = format!("{callsign_prefix}{}", self.sysid);
        let course_xml = match self.heading_deg {
            Some(hdg) => format!(r#"<track course="{hdg:.1}" speed="0.0"/>"#),
            None => String::new(),
        };
        let detail = format!(
            r#"<contact callsign="{cs}"/>{course_xml}<remarks>MAVLink sysid={} compid={} alt={:.1}m</remarks>"#,
            self.sysid,
            self.compid,
            self.alt_m,
            cs = cot::esc(&callsign)
        );
        let (t, stale) = (cot::ts(0), cot::ts(15));
        format!(
            r#"<event version="2.0" uid="{uid}" type="a-f-A-M-F-Q" how="m-g" time="{t}" start="{t}" stale="{stale}"><point lat="{lat:.7}" lon="{lon:.7}" hae="{hae:.1}" ce="10.0" le="10.0"/><detail>{detail}</detail></event>"#,
            uid = cot::esc(&uid),
            lat = self.lat,
            lon = self.lon,
            hae = self.alt_m,
        )
    }
}

/// Bereken MAVLink CRC-16/X.25 (MCRF4XX) over `data` gevolgd door `crc_extra`.
pub fn mavlink_crc(data: &[u8], crc_extra: u8) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data.iter().chain(std::iter::once(&crc_extra)) {
        let mut tmp = b ^ (crc as u8);
        tmp ^= tmp << 4;
        crc = (crc >> 8) ^ ((tmp as u16) << 8) ^ ((tmp as u16) << 3) ^ ((tmp as u16) >> 4);
    }
    crc
}

/// Decodeer en verifieer (CRC-16/X.25) een MAVLink v1 (`0xFE`) of v2 (`0xFD`) `GLOBAL_POSITION_INT` frame.
pub fn parse_global_position_int(buf: &[u8]) -> Option<MavPositie> {
    if buf.is_empty() {
        return None;
    }
    let (sysid, compid, msgid, crc_region, crc_bytes, payload) = match buf[0] {
        // MAVLink v1: [0xFE, len, seq, sysid, compid, msgid, payload..., crc_lo, crc_hi]
        0xFE => {
            if buf.len() < 8 {
                return None;
            }
            let len = buf[1] as usize;
            if buf.len() < 6 + len + 2 {
                return None;
            }
            (buf[3], buf[4], buf[5] as u32, &buf[1..6 + len], &buf[6 + len..8 + len], &buf[6..6 + len])
        }
        // MAVLink v2: [0xFD, len, incompat, compat, seq, sysid, compid, msg0, msg1, msg2, payload..., crc_lo, crc_hi]
        0xFD => {
            if buf.len() < 12 {
                return None;
            }
            let len = buf[1] as usize;
            if buf.len() < 10 + len + 2 {
                return None;
            }
            let msgid = (buf[7] as u32) | ((buf[8] as u32) << 8) | ((buf[9] as u32) << 16);
            (buf[5], buf[6], msgid, &buf[1..10 + len], &buf[10 + len..12 + len], &buf[10..10 + len])
        }
        _ => return None,
    };

    if msgid != 33 {
        return None;
    }
    let got_crc = u16::from_le_bytes([crc_bytes[0], crc_bytes[1]]);
    if mavlink_crc(crc_region, CRC_EXTRA_GLOBAL_POSITION_INT) != got_crc {
        return None;
    }

    // MAVLink v2 mag trailing nulbytes afkappen; vul veilig aan tot 28 bytes.
    if payload.len() < 16 {
        return None;
    }
    let mut p = [0u8; 28];
    let n = payload.len().min(28);
    p[..n].copy_from_slice(&payload[..n]);

    let lat = i32::from_le_bytes(p[4..8].try_into().ok()?) as f64 / 1e7;
    let lon = i32::from_le_bytes(p[8..12].try_into().ok()?) as f64 / 1e7;
    let alt_m = i32::from_le_bytes(p[12..16].try_into().ok()?) as f64 / 1000.0;
    let hdg_raw = u16::from_le_bytes(p[26..28].try_into().ok()?);

    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) || (lat == 0.0 && lon == 0.0) {
        return None;
    }
    let heading_deg = (hdg_raw != u16::MAX && hdg_raw < 36_000).then(|| hdg_raw as f64 / 100.0);

    Some(MavPositie { sysid, compid, lat, lon, alt_m, heading_deg })
}

/// Start de optionele MAVLink UDP-listener als `SKIRMTAK_MAVLINK_UDP` is ingesteld.
pub fn spawn_if_configured(app: Arc<App>) {
    let Ok(addr) = std::env::var("SKIRMTAK_MAVLINK_UDP") else {
        return;
    };
    let addr = addr.trim().to_string();
    if addr.is_empty() {
        return;
    }
    let prefix = std::env::var("SKIRMTAK_MAVLINK_PREFIX").unwrap_or_else(|_| "DRONE-".into());
    tokio::spawn(async move {
        let Ok(sock) = UdpSocket::bind(&addr).await else {
            tracing::warn!("mavlink: kan UDP-poort {addr} niet openen");
            return;
        };
        tracing::info!("mavlink: luistert op udp://{addr} (prefix '{prefix}')");
        let mut stop = app.shutdown.subscribe();
        let mut buf = [0u8; 512];
        loop {
            tokio::select! {
                _ = stop.changed() => break,
                res = sock.recv_from(&mut buf) => {
                    let Ok((n, _)) = res else { continue };
                    if let Some(pos) = parse_global_position_int(&buf[..n]) {
                        let xml = pos.to_cot(&prefix);
                        if let Some(event) = cot::Event::parse(&xml) {
                            app.hub.publish(hub::Envelope {
                                from: None,
                                sender: Some("mavlink".into()),
                                groups: vec![hub::ALL.into()],
                                event,
                                xml: xml.into(),
                            });
                        }
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn maak_payload(lat: i32, lon: i32, alt_mm: i32, hdg_cdeg: u16) -> [u8; 28] {
        let mut p = [0u8; 28];
        p[4..8].copy_from_slice(&lat.to_le_bytes());
        p[8..12].copy_from_slice(&lon.to_le_bytes());
        p[12..16].copy_from_slice(&alt_mm.to_le_bytes());
        p[26..28].copy_from_slice(&hdg_cdeg.to_le_bytes());
        p
    }

    fn sign_frame(mut frame: Vec<u8>) -> Vec<u8> {
        let crc = mavlink_crc(&frame[1..], CRC_EXTRA_GLOBAL_POSITION_INT);
        frame.extend_from_slice(&crc.to_le_bytes());
        frame
    }

    #[test]
    fn decodeer_mavlink_v2_met_crc_en_weiger_corrupt() {
        let payload = maak_payload(525_290_500, 55_287_000, 42_500, 18_500);
        let mut raw = vec![0xFD, 28, 0, 0, 1, 7, 1, 33, 0, 0];
        raw.extend_from_slice(&payload);
        let frame = sign_frame(raw);

        let pos = parse_global_position_int(&frame).expect("geldig v2 frame");
        assert_eq!(pos.sysid, 7);
        assert!((pos.lat - 52.52905).abs() < 1e-6);
        assert!((pos.lon - 5.52870).abs() < 1e-6);
        assert!((pos.alt_m - 42.5).abs() < 1e-3);
        assert_eq!(pos.heading_deg, Some(185.0));

        // 1 bit omgooien in payload -> CRC weigert!
        let mut corrupt = frame.clone();
        corrupt[15] ^= 0x01;
        assert!(parse_global_position_int(&corrupt).is_none());

        let xml = pos.to_cot("DRONE-");
        let ev = cot::Event::parse(&xml).expect("geldig CoT XML");
        assert_eq!(ev.uid, "MAV-7-1");
        assert_eq!(ev.cot_type, "a-f-A-M-F-Q");
        assert_eq!(ev.callsign.as_deref(), Some("DRONE-7"));
        assert_eq!(ev.course, Some(185.0));
    }

    #[test]
    fn decodeer_mavlink_v1_en_weiger_rommel() {
        let payload = maak_payload(525_000_000, 55_000_000, 10_000, u16::MAX);
        let mut raw = vec![0xFE, 28, 1, 3, 1, 33];
        raw.extend_from_slice(&payload);
        let frame = sign_frame(raw);

        let pos = parse_global_position_int(&frame).expect("geldig v1 frame");
        assert_eq!(pos.sysid, 3);
        assert_eq!(pos.heading_deg, None);

        assert!(parse_global_position_int(&[]).is_none());
        assert!(parse_global_position_int(&[0xFD, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0]).is_none());
        // (0, 0) zonder GPS-fix negeren zelfs met geldige CRC
        let nul = maak_payload(0, 0, 0, 0);
        let mut raw_nul = vec![0xFE, 28, 1, 3, 1, 33];
        raw_nul.extend_from_slice(&nul);
        let f_nul = sign_frame(raw_nul);
        assert!(parse_global_position_int(&f_nul).is_none());
    }
}
