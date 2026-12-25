//! Mumble-protocol (github.com/mumble-voip/mumble, src/Mumble.proto): het deel dat de server gebruikt.
//! Control-berichten over TLS: 2 bytes type + 4 bytes lengte (big-endian) + protobuf.
//! Spraak gaat in het "legacy" formaat (Mumble < 1.5): versleuteld over UDP (zie `crypt.rs`), of als
//! `UDPTunnel` (type 1) over dezelfde TLS-verbinding.
#![allow(clippy::derive_partial_eq_without_eq)]

use prost::Message;

pub mod t {
    pub const VERSION: u16 = 0;
    pub const UDP_TUNNEL: u16 = 1;
    pub const AUTHENTICATE: u16 = 2;
    pub const PING: u16 = 3;
    pub const REJECT: u16 = 4;
    pub const SERVER_SYNC: u16 = 5;
    pub const CHANNEL_REMOVE: u16 = 6;
    pub const CHANNEL_STATE: u16 = 7;
    pub const USER_REMOVE: u16 = 8;
    pub const USER_STATE: u16 = 9;
    pub const TEXT_MESSAGE: u16 = 11;
    pub const PERMISSION_DENIED: u16 = 12;
    pub const CRYPT_SETUP: u16 = 15;
    pub const PERMISSION_QUERY: u16 = 20;
    pub const CODEC_VERSION: u16 = 21;
    pub const SERVER_CONFIG: u16 = 24;
}

/// Rechten (ChanACL::Perm).
pub mod perm {
    pub const TRAVERSE: u32 = 0x2;
    pub const ENTER: u32 = 0x4;
    pub const SPEAK: u32 = 0x8;
    pub const WHISPER: u32 = 0x100;
    pub const TEXT_MESSAGE: u32 = 0x200;
    pub const LISTEN: u32 = 0x800;
}

#[derive(Clone, PartialEq, Message)]
pub struct Version {
    #[prost(uint32, optional, tag = "1")]
    pub version_v1: Option<u32>,
    #[prost(string, optional, tag = "2")]
    pub release: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub os: Option<String>,
    #[prost(string, optional, tag = "4")]
    pub os_version: Option<String>,
    #[prost(uint64, optional, tag = "5")]
    pub version_v2: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Authenticate {
    #[prost(string, optional, tag = "1")]
    pub username: Option<String>,
    #[prost(string, optional, tag = "2")]
    pub password: Option<String>,
    #[prost(string, repeated, tag = "3")]
    pub tokens: Vec<String>,
    #[prost(bool, optional, tag = "5")]
    pub opus: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Ping {
    #[prost(uint64, optional, tag = "1")]
    pub timestamp: Option<u64>,
    #[prost(uint32, optional, tag = "7")]
    pub tcp_packets: Option<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Reject {
    /// 2 = InvalidUsername, 3 = WrongUserPW, 5 = UsernameInUse, 6 = ServerFull
    #[prost(int32, optional, tag = "1")]
    pub r#type: Option<i32>,
    #[prost(string, optional, tag = "2")]
    pub reason: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ServerSync {
    #[prost(uint32, optional, tag = "1")]
    pub session: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub max_bandwidth: Option<u32>,
    #[prost(string, optional, tag = "3")]
    pub welcome_text: Option<String>,
    #[prost(uint64, optional, tag = "4")]
    pub permissions: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ChannelState {
    #[prost(uint32, optional, tag = "1")]
    pub channel_id: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub parent: Option<u32>,
    #[prost(string, optional, tag = "3")]
    pub name: Option<String>,
    #[prost(string, optional, tag = "5")]
    pub description: Option<String>,
    #[prost(bool, optional, tag = "8")]
    pub temporary: Option<bool>,
    #[prost(int32, optional, tag = "9")]
    pub position: Option<i32>,
    #[prost(bool, optional, tag = "12")]
    pub is_enter_restricted: Option<bool>,
    #[prost(bool, optional, tag = "13")]
    pub can_enter: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ChannelRemove {
    #[prost(uint32, tag = "1")]
    pub channel_id: u32,
}

#[derive(Clone, PartialEq, ::prost::Message)]
pub struct UserRemove {
    #[prost(uint32, tag = "1")]
    pub session: u32,
    #[prost(uint32, optional, tag = "2")]
    pub actor: Option<u32>,
    #[prost(string, optional, tag = "3")]
    pub reason: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct UserState {
    #[prost(uint32, optional, tag = "1")]
    pub session: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub actor: Option<u32>,
    #[prost(string, optional, tag = "3")]
    pub name: Option<String>,
    #[prost(uint32, optional, tag = "4")]
    pub user_id: Option<u32>,
    #[prost(uint32, optional, tag = "5")]
    pub channel_id: Option<u32>,
    #[prost(bool, optional, tag = "6")]
    pub mute: Option<bool>,
    #[prost(bool, optional, tag = "7")]
    pub deaf: Option<bool>,
    #[prost(bool, optional, tag = "8")]
    pub suppress: Option<bool>,
    #[prost(bool, optional, tag = "9")]
    pub self_mute: Option<bool>,
    #[prost(bool, optional, tag = "10")]
    pub self_deaf: Option<bool>,
    #[prost(string, optional, tag = "14")]
    pub comment: Option<String>,
    #[prost(uint32, repeated, packed = "false", tag = "21")]
    pub listening_channel_add: Vec<u32>,
    #[prost(uint32, repeated, packed = "false", tag = "22")]
    pub listening_channel_remove: Vec<u32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct TextMessage {
    #[prost(uint32, optional, tag = "1")]
    pub actor: Option<u32>,
    #[prost(uint32, repeated, packed = "false", tag = "2")]
    pub session: Vec<u32>,
    #[prost(uint32, repeated, packed = "false", tag = "3")]
    pub channel_id: Vec<u32>,
    #[prost(uint32, repeated, packed = "false", tag = "4")]
    pub tree_id: Vec<u32>,
    #[prost(string, tag = "5")]
    pub message: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct PermissionDenied {
    #[prost(uint32, optional, tag = "1")]
    pub permission: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub channel_id: Option<u32>,
    #[prost(uint32, optional, tag = "3")]
    pub session: Option<u32>,
    #[prost(string, optional, tag = "4")]
    pub reason: Option<String>,
    /// 0 = Text, 1 = Permission
    #[prost(int32, optional, tag = "5")]
    pub r#type: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct PermissionQuery {
    #[prost(uint32, optional, tag = "1")]
    pub channel_id: Option<u32>,
    #[prost(uint32, optional, tag = "2")]
    pub permissions: Option<u32>,
    #[prost(bool, optional, tag = "3")]
    pub flush: Option<bool>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CodecVersion {
    // Proto2: ook nulwaarden moeten op de draad staan. Mumla verwerpt anders
    // het hele codecbericht en initialiseert de Opus-encoder niet.
    #[prost(int32, required, tag = "1")]
    pub alpha: i32,
    #[prost(int32, required, tag = "2")]
    pub beta: i32,
    #[prost(bool, required, tag = "3", default = "true")]
    pub prefer_alpha: bool,
    #[prost(bool, optional, tag = "4")]
    pub opus: Option<bool>,
}

/// Sleutel en nonces voor UDP-spraak (OCB2-AES128). Zonder velden van de client: resync-verzoek.
#[derive(Clone, PartialEq, Message)]
pub struct CryptSetup {
    #[prost(bytes = "vec", optional, tag = "1")]
    pub key: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub client_nonce: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "3")]
    pub server_nonce: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ServerConfig {
    #[prost(uint32, optional, tag = "1")]
    pub max_bandwidth: Option<u32>,
    #[prost(string, optional, tag = "2")]
    pub welcome_text: Option<String>,
    #[prost(bool, optional, tag = "3")]
    pub allow_html: Option<bool>,
    #[prost(uint32, optional, tag = "4")]
    pub message_length: Option<u32>,
    #[prost(uint32, optional, tag = "5")]
    pub image_message_length: Option<u32>,
    #[prost(uint32, optional, tag = "6")]
    pub max_users: Option<u32>,
}

/// Control-bericht inpakken.
pub fn frame(typ: u16, body: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(body.len() + 6);
    v.extend_from_slice(&typ.to_be_bytes());
    v.extend_from_slice(&(body.len() as u32).to_be_bytes());
    v.extend_from_slice(body);
    v
}

pub fn msg<M: Message>(typ: u16, m: &M) -> Vec<u8> {
    frame(typ, &m.encode_to_vec())
}

// ---------------- spraakpakketten (legacy) ----------------

/// Codec in de kopbyte (bovenste 3 bits).
pub const VOICE_PING: u8 = 1;
pub const VOICE_OPUS: u8 = 4;
/// "Terminator" in de Opus-lengte: laatste pakket van een uitzending.
pub const OPUS_TERMINATOR: u64 = 0x2000;

/// Mumble-varint (anders dan protobuf): 1-9 bytes, big-endian.
pub fn put_varint(out: &mut Vec<u8>, v: u64) {
    if v < 0x80 {
        out.push(v as u8);
    } else if v < 0x4000 {
        out.extend_from_slice(&[(v >> 8) as u8 | 0x80, v as u8]);
    } else if v < 0x20_0000 {
        out.extend_from_slice(&[(v >> 16) as u8 | 0xc0, (v >> 8) as u8, v as u8]);
    } else if v < 0x1000_0000 {
        out.extend_from_slice(&[(v >> 24) as u8 | 0xe0, (v >> 16) as u8, (v >> 8) as u8, v as u8]);
    } else if v < 0x1_0000_0000 {
        out.push(0xf0);
        out.extend_from_slice(&(v as u32).to_be_bytes());
    } else {
        out.push(0xf4);
        out.extend_from_slice(&v.to_be_bytes());
    }
}

/// (waarde, lengte); negatieve varints komen in spraakpakketten niet voor.
#[cfg_attr(not(test), allow(dead_code))]
pub fn get_varint(b: &[u8]) -> Option<(u64, usize)> {
    let b0 = *b.first()? as u64;
    let at = |i: usize| b.get(i).map(|x| *x as u64);
    Some(match b0 {
        _ if b0 & 0x80 == 0 => (b0, 1),
        _ if b0 & 0xc0 == 0x80 => (((b0 & 0x3f) << 8) | at(1)?, 2),
        _ if b0 & 0xe0 == 0xc0 => (((b0 & 0x1f) << 16) | (at(1)? << 8) | at(2)?, 3),
        _ if b0 & 0xf0 == 0xe0 => (((b0 & 0x0f) << 24) | (at(1)? << 16) | (at(2)? << 8) | at(3)?, 4),
        _ if b0 & 0xfc == 0xf0 => (u32::from_be_bytes(b.get(1..5)?.try_into().ok()?) as u64, 5),
        _ if b0 & 0xfc == 0xf4 => (u64::from_be_bytes(b.get(1..9)?.try_into().ok()?), 9),
        _ => return None,
    })
}

/// Spraakpakket van een client → (codec, doel, rest na de kopbyte).
pub fn parse_voice(p: &[u8]) -> Option<(u8, u8, &[u8])> {
    let h = *p.first()?;
    Some((h >> 5, h & 0x1f, &p[1..]))
}

/// Onversleutelde UDP-ping voor de serverlijst (12 bytes: 4 nullen + 8 bytes kenmerk) → antwoord van
/// 24 bytes: versie, kenmerk, gebruikers, max. gebruikers, bandbreedte (alles big-endian).
pub fn serverlijst_ping(p: &[u8], versie: u32, gebruikers: u32, max: u32, bandbreedte: u32) -> Option<[u8; 24]> {
    if p.len() != 12 || p[..4] != [0; 4] {
        return None;
    }
    let mut a = [0u8; 24];
    a[..4].copy_from_slice(&versie.to_be_bytes());
    a[4..12].copy_from_slice(&p[4..12]);
    a[12..16].copy_from_slice(&gebruikers.to_be_bytes());
    a[16..20].copy_from_slice(&max.to_be_bytes());
    a[20..24].copy_from_slice(&bandbreedte.to_be_bytes());
    Some(a)
}

/// Pakket naar clients: kopbyte, sessie van de spreker, dan het origineel (volgnummer + audio).
pub fn voice_out(codec: u8, target: u8, session: u32, rest: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(rest.len() + 6);
    v.push((codec << 5) | (target & 0x1f));
    put_varint(&mut v, session as u64);
    v.extend_from_slice(rest);
    v
}

/// Opus-pakket van de server zelf (PMR-bot): volgnummer + lengte(+terminator) + data.
pub fn opus_body(seq: u64, data: &[u8], last: bool) -> Vec<u8> {
    let mut v = Vec::with_capacity(data.len() + 6);
    put_varint(&mut v, seq);
    put_varint(&mut v, data.len() as u64 | if last { OPUS_TERMINATOR } else { 0 });
    v.extend_from_slice(data);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_heen_en_terug() {
        for v in [0u64, 1, 127, 128, 300, 0x3fff, 0x4000, 0x1f_ffff, 0x20_0000, 0x0fff_ffff, 0x1000_0000, 0xffff_ffff, 1 << 40] {
            let mut b = vec![];
            put_varint(&mut b, v);
            assert_eq!(get_varint(&b), Some((v, b.len())), "{v}");
        }
    }

    #[test]
    fn spraakpakket_doorsturen() {
        // client: kop (opus, doel 0) + volgnr 5 + lengte 3 + data
        let mut p = vec![VOICE_OPUS << 5];
        p.extend(opus_body(5, &[1, 2, 3], false));
        let (codec, doel, rest) = parse_voice(&p).unwrap();
        assert_eq!((codec, doel), (VOICE_OPUS, 0));
        let uit = voice_out(codec, doel, 42, rest);
        assert_eq!(uit[0], 0x80);
        assert_eq!(get_varint(&uit[1..]), Some((42, 1)));
        assert_eq!(&uit[2..], rest);
    }

    #[test]
    fn ping_voor_de_serverlijst() {
        let p = [0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8];
        let a = serverlijst_ping(&p, 0x0001_0400, 3, 200, 72000).unwrap();
        assert_eq!(&a[..4], &[0, 1, 4, 0]);
        assert_eq!(&a[4..12], &p[4..]);
        assert_eq!(u32::from_be_bytes(a[12..16].try_into().unwrap()), 3);
        assert_eq!(u32::from_be_bytes(a[16..20].try_into().unwrap()), 200);
        assert_eq!(u32::from_be_bytes(a[20..24].try_into().unwrap()), 72000);
        assert!(serverlijst_ping(&p[..11], 1, 0, 0, 0).is_none());
        assert!(serverlijst_ping(&[1; 12], 1, 0, 0, 0).is_none());
    }
}
