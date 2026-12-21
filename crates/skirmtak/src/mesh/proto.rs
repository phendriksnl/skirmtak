//! Het deel van de Meshtastic-protobufs (github.com/meshtastic/protobufs: mesh.proto, atak.proto,
//! telemetry.proto) dat de gateway gebruikt. Met de hand overgenomen (zelfde veldnummers), zodat er geen
//! protoc nodig is. Oneofs zijn als losse optionele velden geschreven: op de draad is dat hetzelfde.
#![allow(clippy::derive_partial_eq_without_eq)]

use prost::Message;

pub const BROADCAST: u32 = 0xffff_ffff;

/// PortNum (portnums.proto).
pub mod port {
    pub const TEXT_MESSAGE: i32 = 1;
    pub const POSITION: i32 = 3;
    pub const NODEINFO: i32 = 4;
    pub const TELEMETRY: i32 = 67;
    pub const ATAK_PLUGIN: i32 = 72;
    pub const ATAK_PLUGIN_V2: i32 = 78;
}

/// Naar de node.
#[derive(Clone, PartialEq, Message)]
pub struct ToRadio {
    #[prost(message, optional, tag = "1")]
    pub packet: Option<MeshPacket>,
    #[prost(uint32, optional, tag = "3")]
    pub want_config_id: Option<u32>,
    #[prost(bool, optional, tag = "4")]
    pub disconnect: Option<bool>,
    #[prost(message, optional, tag = "7")]
    pub heartbeat: Option<Heartbeat>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Heartbeat {}

/// Van de node.
#[derive(Clone, PartialEq, Message)]
pub struct FromRadio {
    #[prost(uint32, tag = "1")]
    pub id: u32,
    #[prost(message, optional, tag = "2")]
    pub packet: Option<MeshPacket>,
    #[prost(message, optional, tag = "3")]
    pub my_info: Option<MyNodeInfo>,
    #[prost(message, optional, tag = "4")]
    pub node_info: Option<NodeInfo>,
    #[prost(uint32, optional, tag = "7")]
    pub config_complete_id: Option<u32>,
    #[prost(bool, optional, tag = "8")]
    pub rebooted: Option<bool>,
    #[prost(message, optional, tag = "13")]
    pub metadata: Option<DeviceMetadata>,
}

#[derive(Clone, PartialEq, Message)]
pub struct DeviceMetadata {
    #[prost(string, tag = "1")]
    pub firmware_version: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct MyNodeInfo {
    #[prost(uint32, tag = "1")]
    pub my_node_num: u32,
}

#[derive(Clone, PartialEq, Message)]
pub struct NodeInfo {
    #[prost(uint32, tag = "1")]
    pub num: u32,
    #[prost(message, optional, tag = "2")]
    pub user: Option<User>,
    #[prost(message, optional, tag = "3")]
    pub position: Option<Position>,
    #[prost(float, tag = "4")]
    pub snr: f32,
    #[prost(fixed32, tag = "5")]
    pub last_heard: u32,
    #[prost(message, optional, tag = "6")]
    pub device_metrics: Option<DeviceMetrics>,
    #[prost(uint32, optional, tag = "9")]
    pub hops_away: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct User {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(string, tag = "2")]
    pub long_name: String,
    #[prost(string, tag = "3")]
    pub short_name: String,
    #[prost(int32, tag = "5")]
    pub hw_model: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Position {
    #[prost(sfixed32, optional, tag = "1")]
    pub latitude_i: Option<i32>,
    #[prost(sfixed32, optional, tag = "2")]
    pub longitude_i: Option<i32>,
    #[prost(int32, optional, tag = "3")]
    pub altitude: Option<i32>,
    #[prost(fixed32, tag = "4")]
    pub time: u32,
    #[prost(uint32, optional, tag = "15")]
    pub ground_speed: Option<u32>,
    #[prost(uint32, optional, tag = "16")]
    pub ground_track: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct MeshPacket {
    #[prost(fixed32, tag = "1")]
    pub from: u32,
    #[prost(fixed32, tag = "2")]
    pub to: u32,
    #[prost(uint32, tag = "3")]
    pub channel: u32,
    #[prost(message, optional, tag = "4")]
    pub decoded: Option<Data>,
    #[prost(bytes = "vec", optional, tag = "5")]
    pub encrypted: Option<Vec<u8>>,
    #[prost(fixed32, tag = "6")]
    pub id: u32,
    #[prost(fixed32, tag = "7")]
    pub rx_time: u32,
    #[prost(float, tag = "8")]
    pub rx_snr: f32,
    #[prost(uint32, tag = "9")]
    pub hop_limit: u32,
    #[prost(bool, tag = "10")]
    pub want_ack: bool,
    #[prost(int32, tag = "12")]
    pub rx_rssi: i32,
    #[prost(uint32, tag = "15")]
    pub hop_start: u32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Data {
    #[prost(int32, tag = "1")]
    pub portnum: i32,
    #[prost(bytes = "vec", tag = "2")]
    pub payload: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Telemetry {
    #[prost(fixed32, tag = "1")]
    pub time: u32,
    #[prost(message, optional, tag = "2")]
    pub device_metrics: Option<DeviceMetrics>,
}

#[derive(Clone, PartialEq, Message)]
pub struct DeviceMetrics {
    #[prost(uint32, optional, tag = "1")]
    pub battery_level: Option<u32>,
    #[prost(float, optional, tag = "2")]
    pub voltage: Option<f32>,
}

/// ATAK-plugin (atak.proto). De firmware pakt `is_compressed` zelf uit voordat het naar de client gaat,
/// en comprimeert wat de client stuurt.
#[derive(Clone, PartialEq, Message)]
pub struct TakPacket {
    #[prost(bool, tag = "1")]
    pub is_compressed: bool,
    #[prost(message, optional, tag = "2")]
    pub contact: Option<Contact>,
    #[prost(message, optional, tag = "3")]
    pub group: Option<Group>,
    #[prost(message, optional, tag = "4")]
    pub status: Option<Status>,
    #[prost(message, optional, tag = "5")]
    pub pli: Option<Pli>,
    #[prost(message, optional, tag = "6")]
    pub chat: Option<GeoChat>,
    #[prost(bytes = "vec", optional, tag = "7")]
    pub detail: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Contact {
    #[prost(string, tag = "1")]
    pub callsign: String,
    /// De uid van het ATAK-toestel.
    #[prost(string, tag = "2")]
    pub device_callsign: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Group {
    #[prost(int32, tag = "1")]
    pub role: i32,
    #[prost(int32, tag = "2")]
    pub team: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Status {
    #[prost(uint32, tag = "1")]
    pub battery: u32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Pli {
    #[prost(sfixed32, tag = "1")]
    pub latitude_i: i32,
    #[prost(sfixed32, tag = "2")]
    pub longitude_i: i32,
    #[prost(int32, tag = "3")]
    pub altitude: i32,
    #[prost(uint32, tag = "4")]
    pub speed: u32,
    #[prost(uint32, tag = "5")]
    pub course: u32,
}

#[derive(Clone, PartialEq, Message)]
pub struct GeoChat {
    #[prost(string, tag = "1")]
    pub message: String,
    #[prost(string, optional, tag = "2")]
    pub to: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub to_callsign: Option<String>,
}

/// Team-enum van atak.proto, als ATAK-groepsnaam.
pub const TEAMS: [&str; 15] =
    ["", "White", "Yellow", "Orange", "Magenta", "Red", "Maroon", "Purple", "Dark Blue", "Blue", "Cyan", "Teal", "Green", "Dark Green", "Brown"];
/// MemberRole-enum van atak.proto, als ATAK-rol.
pub const ROLES: [&str; 9] = ["", "Team Member", "Team Lead", "HQ", "Sniper", "Medic", "Forward Observer", "RTO", "K9"];

pub fn team_name(i: i32) -> Option<&'static str> {
    TEAMS.get(i as usize).copied().filter(|s| !s.is_empty())
}
pub fn role_name(i: i32) -> Option<&'static str> {
    ROLES.get(i as usize).copied().filter(|s| !s.is_empty())
}
pub fn team_num(name: &str) -> i32 {
    TEAMS.iter().position(|t| t.eq_ignore_ascii_case(name)).unwrap_or(10) as i32
}
pub fn role_num(name: &str) -> i32 {
    ROLES.iter().position(|t| !t.is_empty() && t.eq_ignore_ascii_case(name)).unwrap_or(1) as i32
}

/// Meshtastic-node-id zoals in de app: `!a1b2c3d4`.
pub fn node_id(num: u32) -> String {
    format!("!{num:08x}")
}

// ---------- framing van de stream-API (serieel en TCP) ----------

pub const START1: u8 = 0x94;
pub const START2: u8 = 0xc3;
pub const MAX_FRAME: usize = 512;

pub fn frame(msg: &ToRadio) -> Vec<u8> {
    let body = msg.encode_to_vec();
    let mut v = Vec::with_capacity(body.len() + 4);
    v.extend_from_slice(&[START1, START2, (body.len() >> 8) as u8, body.len() as u8]);
    v.extend_from_slice(&body);
    v
}

/// Knipt binnenkomende bytes in frames; tekst daartussen (debuglog van de firmware) wordt overgeslagen.
#[derive(Default)]
pub struct Deframer {
    buf: Vec<u8>,
}

impl Deframer {
    pub fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
    }

    pub fn next_frame(&mut self) -> Option<Vec<u8>> {
        loop {
            let start = self.buf.windows(2).position(|w| w == [START1, START2]);
            match start {
                None => {
                    // laatste byte bewaren: misschien begint daar een frame
                    let keep = usize::from(self.buf.last() == Some(&START1));
                    let n = self.buf.len() - keep;
                    self.buf.drain(..n);
                    return None;
                }
                Some(i) => {
                    self.buf.drain(..i);
                }
            }
            if self.buf.len() < 4 {
                return None;
            }
            let len = ((self.buf[2] as usize) << 8) | self.buf[3] as usize;
            if len > MAX_FRAME {
                self.buf.drain(..2); // geen geldig frame, verder zoeken
                continue;
            }
            if self.buf.len() < 4 + len {
                return None;
            }
            let f = self.buf[4..4 + len].to_vec();
            self.buf.drain(..4 + len);
            return Some(f);
        }
    }
}

/// Frame zoals een node het stuurt (voor tests en een nagebootste node).
#[cfg(test)]
pub fn from_frame(msg: &FromRadio) -> Vec<u8> {
    let body = msg.encode_to_vec();
    let mut v = vec![START1, START2, (body.len() >> 8) as u8, body.len() as u8];
    v.extend_from_slice(&body);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deframer_slaat_log_over() {
        let f = frame(&ToRadio { want_config_id: Some(42), ..Default::default() });
        let mut d = Deframer::default();
        d.push(b"DEBUG | 12:00 boot\r\n");
        d.push(&f[..3]);
        assert!(d.next_frame().is_none());
        d.push(&f[3..]);
        d.push(b"meer log");
        let body = d.next_frame().unwrap();
        assert_eq!(ToRadio::decode(&body[..]).unwrap().want_config_id, Some(42));
        assert!(d.next_frame().is_none());
    }

    #[test]
    fn teams_en_rollen() {
        assert_eq!(team_name(10), Some("Cyan"));
        assert_eq!(team_num("dark blue"), 8);
        assert_eq!(role_name(5), Some("Medic"));
        assert_eq!(role_num("Team Lead"), 2);
        assert_eq!(node_id(0xa1b2c3d4), "!a1b2c3d4");
    }
}
