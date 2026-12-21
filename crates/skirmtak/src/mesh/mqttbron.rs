//! Meshtastic via MQTT (`source = "mqtt"`): de gateway luistert op de ingebouwde broker in plaats van op een
//! eigen node. Elke node met MQTT-uplink (wifi, of via de Meshtastic-app op de telefoon: "MQTT client proxy",
//! dus over 4G/5G) brengt zo wat hij op LoRa hoort bij skirmtak, en nodes met downlink zenden uit wat
//! skirmtak terugstuurt.
//!
//! Formaat (firmware 2.x): topic `<root>/2/e/<kanaal>/<!gateway>`, payload een `ServiceEnvelope` met een
//! `MeshPacket` waarvan `encrypted` AES-CTR is met de kanaalsleutel (nonce: pakket-id u64 LE ‖ afzender u32 LE ‖ 0).

use super::proto::{Data, MeshPacket};
use aes::cipher::{KeyIvInit, StreamCipher};
use base64::Engine;
use prost::Message;

#[derive(Clone, PartialEq, Message)]
pub struct ServiceEnvelope {
    #[prost(message, optional, tag = "1")]
    pub packet: Option<MeshPacket>,
    #[prost(string, tag = "2")]
    pub channel_id: String,
    #[prost(string, tag = "3")]
    pub gateway_id: String,
}

/// Standaardsleutel van Meshtastic (`AQ==`, kanaal LongFast zonder eigen sleutel).
const STANDAARD: [u8; 16] = [0xd4, 0xf1, 0xbb, 0x3a, 0x20, 0x29, 0x07, 0x59, 0xf0, 0xbc, 0xff, 0xab, 0xcf, 0x4e, 0x69, 0x01];

/// PSK (base64 zoals in de app) → AES-sleutel. Leeg/`AA==` = onversleuteld.
pub fn sleutel(psk: &str) -> anyhow::Result<Vec<u8>> {
    let b = base64::engine::general_purpose::STANDARD.decode(psk.trim()).map_err(|e| anyhow::anyhow!("psk is not valid base64: {e}"))?;
    Ok(match b.len() {
        0 => vec![],
        1 if b[0] == 0 => vec![],
        1 => {
            // 1 = standaardsleutel, 2..=10 = standaardsleutel met laatste byte opgehoogd
            let mut k = STANDAARD.to_vec();
            k[15] = k[15].wrapping_add(b[0] - 1);
            k
        }
        16 | 32 => b,
        n => anyhow::bail!("psk must be 0, 1, 16 or 32 bytes (got {n})"),
    })
}

/// Kanaalhash (zit in elk pakket): xor van de naam ⊕ xor van de sleutel.
pub fn kanaal_hash(naam: &str, sleutel: &[u8]) -> u32 {
    let x = |b: &[u8]| b.iter().fold(0u8, |a, c| a ^ c);
    (x(naam.as_bytes()) ^ x(sleutel)) as u32
}

/// AES-CTR (versleutelen = ontsleutelen).
pub fn ctr(sleutel: &[u8], id: u32, from: u32, data: &mut [u8]) {
    let mut nonce = [0u8; 16];
    nonce[..8].copy_from_slice(&(id as u64).to_le_bytes());
    nonce[8..12].copy_from_slice(&from.to_le_bytes());
    match sleutel.len() {
        16 => ctr::Ctr128BE::<aes::Aes128>::new(sleutel.into(), &nonce.into()).apply_keystream(data),
        32 => ctr::Ctr128BE::<aes::Aes256>::new(sleutel.into(), &nonce.into()).apply_keystream(data),
        _ => {}
    }
}

/// Envelope van de broker → ontsleuteld pakket (of `None`: ander kanaal, verkeerde sleutel, PKI-privébericht).
pub fn uitpakken(payload: &[u8], sleutel: &[u8], hash: u32) -> Option<MeshPacket> {
    let env = ServiceEnvelope::decode(payload).ok()?;
    let mut p = env.packet?;
    if p.decoded.is_none() {
        let mut b = p.encrypted.take()?;
        if p.channel != hash {
            return None;
        }
        ctr(sleutel, p.id, p.from, &mut b);
        let d = Data::decode(&b[..]).ok()?;
        if d.portnum == 0 {
            return None;
        }
        p.decoded = Some(d);
    }
    Some(p)
}

/// Pakket van de gateway → envelope voor de broker.
pub fn inpakken(mut p: MeshPacket, sleutel: &[u8], kanaal: &str, gateway_id: &str) -> Vec<u8> {
    if !sleutel.is_empty() {
        if let Some(d) = p.decoded.take() {
            let mut b = d.encode_to_vec();
            ctr(sleutel, p.id, p.from, &mut b);
            p.encrypted = Some(b);
        }
    }
    ServiceEnvelope { packet: Some(p), channel_id: kanaal.to_string(), gateway_id: gateway_id.to_string() }.encode_to_vec()
}

/// Nodenummer van de gateway zelf (vast per naam, buiten de gereserveerde nummers).
pub fn eigen_num(naam: &str) -> u32 {
    use sha2::Digest;
    let h = sha2::Sha256::digest(format!("skirmtak-mqtt-{naam}").as_bytes());
    0x5e00_0000 | (u32::from_le_bytes([h[0], h[1], h[2], h[3]]) & 0x00ff_ffff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleutels_en_hash() {
        let k = sleutel("AQ==").unwrap();
        assert_eq!(k, STANDAARD.to_vec());
        // bekende waarde: LongFast met de standaardsleutel heeft hash 8
        assert_eq!(kanaal_hash("LongFast", &k), 8);
        assert_eq!(sleutel("Ag==").unwrap()[15], 0x02);
        assert!(sleutel("AA==").unwrap().is_empty());
        assert_eq!(sleutel(&base64::engine::general_purpose::STANDARD.encode([7u8; 32])).unwrap().len(), 32);
        assert!(sleutel("AAAA").is_err());
    }

    #[test]
    fn heen_en_terug() {
        let k = sleutel("AQ==").unwrap();
        let h = kanaal_hash("LongFast", &k);
        let p = MeshPacket {
            from: 0x1234_5678,
            to: 0xffff_ffff,
            channel: h,
            id: 0xabcdef01,
            hop_limit: 3,
            decoded: Some(Data { portnum: 1, payload: b"hallo mesh".to_vec() }),
            ..Default::default()
        };
        let env = inpakken(p.clone(), &k, "LongFast", "!5e000001");
        // versleuteld: de tekst staat er niet leesbaar in
        assert!(!env.windows(10).any(|w| w == b"hallo mesh"));
        let terug = uitpakken(&env, &k, h).unwrap();
        assert_eq!(terug.decoded, p.decoded);
        assert_eq!(terug.from, p.from);
        // ander kanaal of verkeerde sleutel: niets
        assert!(uitpakken(&env, &k, h ^ 1).is_none());
        let fout = sleutel("Ag==").unwrap();
        assert!(uitpakken(&env, &fout, h).is_none_or(|p| p.decoded.unwrap().payload != b"hallo mesh"));
    }
}
