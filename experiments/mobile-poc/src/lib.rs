//! SkirmTAK Mobiele App — pure-Rust protocolkern-PoC (`MIT OR Apache-2.0`).
//!
//! Ontworpen om later met **UniFFI** aan Kotlin/Jetpack Compose (Android) en Swift/SwiftUI (iOS)
//! te koppelen. Bevat:
//! - QR-koppel-URI parser (`tak://com.atakmap.app/enroll?...` en `skirmtak://koppel?...`)
//! - CoT XML positie-builder (ATAK/iTAK/SkirmTAK compatibel)
//! - Offline wachtrij + transportstatus (`FiveG` / `LoRa` / `Offline`)
//! - `SosHoldGuard` (1,5 s ingedrukt houden tegen broekzak-SOS)

use chrono::{DateTime, Duration, SecondsFormat, Utc};

// Interoperabiliteit controleren met de echte serverparser, alleen in tests.
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../crates/skirmtak/src/cot.rs"]
mod server_cot;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    FiveG,
    LoRa,
    Offline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerStatus {
    Actief,
    HitSpawn,
    Medic,
    Pauze,
}

impl PlayerStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Actief => "ACTIEF",
            Self::HitSpawn => "HIT/SPAWN",
            Self::Medic => "MEDIC",
            Self::Pauze => "PAUZE",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum KoppelInfo {
    Toestel {
        host: String,
        username: String,
        token: String,
    },
    Veld {
        host: String,
        code: String,
        kant: String,
    },
}

/// Parse zowel `tak://com.atakmap.app/enroll?...` als `skirmtak://koppel?...` QR-codes.
pub fn parse_koppel_uri(uri: &str) -> Result<KoppelInfo, &'static str> {
    let s = uri.trim();
    let toestel = s.starts_with("tak:");
    let query = s
        .strip_prefix("tak://com.atakmap.app/enroll?")
        .or_else(|| s.strip_prefix("skirmtak://koppel?"))
        .ok_or("onbekend QR-formaat")?;
    let mut host = String::new();
    let mut username = String::new();
    let mut token = String::new();
    let mut kant = String::new();
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let dest = match k {
                "host" | "server" => &mut host,
                "username" | "user" => &mut username,
                "token" | "code" => &mut token,
                "kant" | "team" => &mut kant,
                _ => continue,
            };
            if !dest.is_empty() || v.is_empty() {
                return Err("dubbel of leeg QR-veld");
            }
            *dest = percent_encoding::percent_decode_str(v)
                .decode_utf8()
                .map_err(|_| "ongeldige QR-tekst")?
                .into_owned();
        }
    }
    if host.is_empty() || token.is_empty() || host.contains(char::is_whitespace) {
        return Err("ongeldige host of ontbrekende code");
    }
    if toestel {
        if username.is_empty() {
            return Err("gebruikersnaam ontbreekt");
        }
        Ok(KoppelInfo::Toestel {
            host,
            username,
            token,
        })
    } else {
        Ok(KoppelInfo::Veld {
            host,
            code: token,
            kant,
        })
    }
}

pub struct Position {
    pub xml: String,
    pub time: DateTime<Utc>,
    pub stale: DateTime<Utc>,
}

/// Een positie blijft drie intervallen geldig bij het langzaamste GPS-profiel.
pub fn build_cot_position(
    uid: &str,
    callsign: &str,
    team: &str,
    role: &str,
    lat: f64,
    lon: f64,
    status: PlayerStatus,
    time_iso: &str,
) -> Result<Position, &'static str> {
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
        return Err("ongeldige coördinaten");
    }
    if uid.is_empty()
        || [uid, callsign, team, role]
            .iter()
            .any(|v| v.chars().any(char::is_control))
    {
        return Err("ongeldig XML-veld");
    }
    let time = DateTime::parse_from_rfc3339(time_iso)
        .map_err(|_| "ongeldige tijd")?
        .to_utc();
    let stale = time
        .checked_add_signed(Duration::seconds(90))
        .ok_or("ongeldige eindtijd")?;
    let start = time.to_rfc3339_opts(SecondsFormat::Millis, true);
    let end = stale.to_rfc3339_opts(SecondsFormat::Millis, true);
    let [uid, callsign, team, role] = [uid, callsign, team, role].map(|s| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    });
    let remarks = format!("SkirmTAK mobile · {}", status.as_str());
    let xml = format!(
        r#"<event version="2.0" uid="{uid}" type="a-f-G-U-C" time="{start}" start="{start}" stale="{end}" how="m-g"><point lat="{lat:.6}" lon="{lon:.6}" hae="0.0" ce="10.0" le="9999999.0"/><detail><contact callsign="{callsign}"/><__group name="{team}" role="{role}"/><remarks>{remarks}</remarks></detail></event>"#
    );
    Ok(Position { xml, time, stale })
}

/// Voorkomt per ongeluk SOS vanuit een broekzak/plate carrier (min. `hold_ms` vasthouden).
#[derive(Debug, Clone)]
pub struct SosHoldGuard {
    pub hold_ms: u64,
    pressed_at_ms: Option<u64>,
}

impl SosHoldGuard {
    pub fn new(hold_ms: u64) -> Self {
        Self {
            hold_ms,
            pressed_at_ms: None,
        }
    }

    pub fn press(&mut self, now_ms: u64) {
        if self.pressed_at_ms.is_none() {
            self.pressed_at_ms = Some(now_ms);
        }
    }

    pub fn release(&mut self) {
        self.pressed_at_ms = None;
    }

    /// Geeft `0.0..=1.0` voortgang terug voor de UI-ring, en `true` zodra SOS echt mag gaan.
    pub fn poll(&mut self, now_ms: u64) -> (f32, bool) {
        let Some(start) = self.pressed_at_ms else {
            return (0.0, false);
        };
        let elapsed = now_ms.saturating_sub(start);
        let progress = (elapsed as f32 / self.hold_ms.max(1) as f32).clamp(0.0, 1.0);
        if elapsed >= self.hold_ms {
            self.pressed_at_ms = None;
            (1.0, true)
        } else {
            (progress, false)
        }
    }
}

/// Eenvoudige offline-first staat voor de mobiele app.
pub struct FieldState {
    pub callsign: String,
    pub team: String,
    pub role: String,
    pub transport: Transport,
    pub status: PlayerStatus,
    pub battery_pct: u8,
    pending: Option<(u64, Position)>,
    next_id: u64,
}

impl FieldState {
    pub fn new(callsign: &str, team: &str, role: &str) -> Self {
        Self {
            callsign: callsign.to_string(),
            team: team.to_string(),
            role: role.to_string(),
            transport: Transport::Offline,
            status: PlayerStatus::Actief,
            battery_pct: 100,
            pending: None,
            next_id: 0,
        }
    }

    /// Slim GPS-interval (s): spaart accu bij stilstaan of lage batterij.
    pub fn recommended_gps_interval_s(&self, moving: bool) -> u32 {
        if self.battery_pct <= 15 {
            30
        } else if moving {
            3
        } else {
            12
        }
    }

    /// Eén eigen toestel: alleen de nieuwste positie is relevant voor de kaart.
    pub fn enqueue(&mut self, position: Position) {
        if self
            .pending
            .as_ref()
            .is_some_and(|(_, p)| p.time > position.time)
        {
            return;
        }
        self.next_id += 1;
        self.pending = Some((self.next_id, position));
    }

    pub fn pending(&mut self, now: DateTime<Utc>) -> Option<(u64, &str)> {
        if self.pending.as_ref().is_some_and(|(_, p)| p.stale <= now) {
            self.pending = None;
        }
        if self.transport == Transport::Offline {
            return None;
        }
        self.pending.as_ref().map(|(id, p)| (*id, p.xml.as_str()))
    }

    pub fn acknowledge(&mut self, id: u64) {
        if self
            .pending
            .as_ref()
            .is_some_and(|(current, _)| *current == id)
        {
            self.pending = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_beide_qr_formaten() {
        let a = parse_koppel_uri(
            "tak://com.atakmap.app/enroll?host=example.org&username=viper%20A&token=X%2BY%26Z",
        )
        .unwrap();
        assert!(
            matches!(a,KoppelInfo::Toestel { username, token, .. } if username=="viper A" && token=="X+Y&Z")
        );
        let b =
            parse_koppel_uri("skirmtak://koppel?server=example.org&code=ABC&kant=Blauw").unwrap();
        assert!(matches!(b,KoppelInfo::Veld { kant,.. } if kant=="Blauw"));
        assert!(parse_koppel_uri("skirmtak://koppel?server=example.org").is_err());
        assert!(parse_koppel_uri("https://example.org").is_err());
    }

    #[test]
    fn sos_hold_guard_voorkomt_ongeluk() {
        let mut g = SosHoldGuard::new(1500);
        g.press(1000);
        let (p1, fire1) = g.poll(1750);
        assert!((p1 - 0.5).abs() < 0.01 && !fire1);
        let (p2, fire2) = g.poll(2500);
        assert_eq!(p2, 1.0);
        assert!(fire2);
        // Tweede poll zonder opnieuw indrukken vuurt niet
        assert!(!g.poll(3000).1);
    }

    #[test]
    fn offline_queue_en_gps_interval() {
        let mut st = FieldState::new("viper", "Blauw", "Team Lead");
        assert_eq!(st.recommended_gps_interval_s(true), 3);
        assert_eq!(st.recommended_gps_interval_s(false), 12);
        st.battery_pct = 10;
        assert_eq!(st.recommended_gps_interval_s(true), 30);

        st.transport = Transport::Offline;
        let pos = || {
            build_cot_position(
                "uid-1",
                "A & \"B\"",
                "Blauw",
                "Team Lead",
                52.52905,
                5.52870,
                PlayerStatus::Actief,
                "2026-12-31T23:59:59Z",
            )
            .unwrap()
        };
        let now = pos().time;
        let parsed = server_cot::Event::parse(&pos().xml).unwrap();
        assert_eq!(parsed.callsign.as_deref(), Some("A & \"B\""));
        assert_eq!(parsed.stale, "2027-01-01T00:01:29.000Z");
        st.enqueue(pos());
        assert!(st.pending(now).is_none());
        st.transport = Transport::LoRa;
        let first = st.pending(now).unwrap().0;
        st.enqueue(pos());
        st.acknowledge(first);
        let second = st.pending(now).unwrap().0;
        st.acknowledge(second);
        assert!(st.pending(now).is_none());
        st.enqueue(pos());
        assert!(st.pending(now + Duration::seconds(90)).is_none());
    }
}
