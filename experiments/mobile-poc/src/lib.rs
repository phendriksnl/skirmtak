//! SkirmTAK Mobiele App — pure-Rust protocolkern-PoC (`MIT OR Apache-2.0`).
//!
//! Ontworpen om later met **UniFFI** aan Kotlin/Jetpack Compose (Android) en Swift/SwiftUI (iOS)
//! te koppelen. Bevat:
//! - QR-koppel-URI parser (`tak://com.atakmap.app/enroll?...` en `skirmtak://koppel?...`)
//! - CoT XML positie-builder (ATAK/iTAK/SkirmTAK compatibel)
//! - Offline wachtrij + transportstatus (`FiveG` / `LoRa` / `Offline`)
//! - `SosHoldGuard` (1,5 s ingedrukt houden tegen broekzak-SOS)

use std::collections::VecDeque;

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KoppelInfo {
    pub host: String,
    pub username: String,
    pub token: String,
    pub kant: String,
}

/// Parse zowel `tak://com.atakmap.app/enroll?...` als `skirmtak://koppel?...` QR-codes.
pub fn parse_koppel_uri(uri: &str) -> Result<KoppelInfo, &'static str> {
    let s = uri.trim();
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
            match k {
                "host" | "server" => host = v.to_string(),
                "username" | "user" => username = v.to_string(),
                "token" | "code" => token = v.to_string(),
                "kant" | "team" => kant = v.to_string(),
                _ => {}
            }
        }
    }
    if host.is_empty() {
        return Err("host/server ontbreekt in QR");
    }
    Ok(KoppelInfo { host, username, token, kant })
}

/// Bouw een geldig ATAK/SkirmTAK CoT XML positiebericht.
pub fn build_cot_position(uid: &str, callsign: &str, team: &str, role: &str, lat: f64, lon: f64, status: PlayerStatus, time_iso: &str) -> String {
    let remarks = format!("SkirmTAK mobile · {}", status.as_str());
    format!(
        r#"<event version="2.0" uid="{uid}" type="a-f-G-U-C" time="{time_iso}" start="{time_iso}" stale="{time_iso}" how="m-g"><point lat="{lat:.6}" lon="{lon:.6}" hae="0.0" ce="10.0" le="9999999.0"/><detail><contact callsign="{callsign}"/><__group name="{team}" role="{role}"/><remarks>{remarks}</remarks></detail></event>"#
    )
}

/// Voorkomt per ongeluk SOS vanuit een broekzak/plate carrier (min. `hold_ms` vasthouden).
#[derive(Debug, Clone)]
pub struct SosHoldGuard {
    pub hold_ms: u64,
    pressed_at_ms: Option<u64>,
}

impl SosHoldGuard {
    pub fn new(hold_ms: u64) -> Self {
        Self { hold_ms, pressed_at_ms: None }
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
    pub queue: VecDeque<String>,
    pub max_queue: usize,
}

impl FieldState {
    pub fn new(callsign: &str, team: &str, role: &str) -> Self {
        Self {
            callsign: callsign.to_string(),
            team: team.to_string(),
            role: role.to_string(),
            transport: Transport::FiveG,
            status: PlayerStatus::Actief,
            battery_pct: 100,
            queue: VecDeque::new(),
            max_queue: 200,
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

    /// Verstuur een CoT-event of zet hem in de offline wachtrij.
    pub fn send_or_queue(&mut self, cot_xml: String) -> bool {
        if self.transport == Transport::Offline {
            if self.queue.len() >= self.max_queue {
                self.queue.pop_front();
            }
            self.queue.push_back(cot_xml);
            false
        } else {
            true
        }
    }

    /// Haal alle opgespaarde events op zodra 5G of LoRa terug is.
    pub fn drain_queue(&mut self) -> Vec<String> {
        if self.transport == Transport::Offline {
            return vec![];
        }
        self.queue.drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_beide_qr_formaten() {
        let a = parse_koppel_uri("tak://com.atakmap.app/enroll?host=app.pewpatrol.nl&username=viper&token=XYZ").unwrap();
        assert_eq!(a.host, "app.pewpatrol.nl");
        assert_eq!(a.username, "viper");
        assert_eq!(a.token, "XYZ");
        let b = parse_koppel_uri("skirmtak://koppel?server=beta.pewpatrol.nl&code=ABC&kant=Blauw").unwrap();
        assert_eq!(b.host, "beta.pewpatrol.nl");
        assert_eq!(b.kant, "Blauw");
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
        let cot = build_cot_position("uid-1", "viper", "Blauw", "Team Lead", 52.52905, 5.52870, PlayerStatus::Actief, "2026-12-22T08:00:00Z");
        assert!(cot.contains(r#"callsign="viper""#));
        assert!(!st.send_or_queue(cot));
        assert_eq!(st.queue.len(), 1);
        assert!(st.drain_queue().is_empty());
        st.transport = Transport::LoRa;
        assert_eq!(st.drain_queue().len(), 1);
    }
}
