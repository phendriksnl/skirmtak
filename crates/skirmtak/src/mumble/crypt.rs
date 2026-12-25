//! Versleuteling van Mumble-UDP-spraak: OCB2-AES128 zoals Mumble het doet (src/crypto/CryptStateOCB2.cpp).
//!
//! Een pakket is 4 bytes kop (laagste byte van de IV-teller + de eerste 3 bytes van de tag) en dan de
//! versleutelde inhoud. Elke kant houdt zijn eigen `encrypt_iv`/`decrypt_iv` bij; de ontvanger herstelt de
//! teller uit dat ene byte (te laat, verloren, omgeslagen) en weigert herhalingen. Inclusief Mumbles
//! tegenmaatregel tegen de XEX*-aanval op OCB2 (eprint.iacr.org/2019/311, sectie 9).

use aes::cipher::generic_array::GenericArray;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use aes::Aes128;
use std::time::Instant;

pub const BLOK: usize = 16;

/// Verdubbelen in GF(2^128) (Mumbles `S2`).
fn s2(x: u128) -> u128 {
    (x << 1) ^ if x >> 127 == 1 { 0x87 } else { 0 }
}

/// `x · 3` (Mumbles `S3`).
fn s3(x: u128) -> u128 {
    x ^ s2(x)
}

fn blok(b: &[u8]) -> u128 {
    u128::from_be_bytes(b[..BLOK].try_into().unwrap())
}

pub struct CryptState {
    sleutel: [u8; BLOK],
    aes: Aes128,
    pub encrypt_iv: [u8; BLOK],
    pub decrypt_iv: [u8; BLOK],
    geschiedenis: [u8; 256],
    /// Statistiek zoals Mumble (goed, te laat, verloren).
    pub goed: u32,
    pub laat: u32,
    pub kwijt: u32,
    pub laatst_goed: Instant,
}

impl CryptState {
    /// Nieuwe willekeurige sleutel en nonces (Mumbles `genKey`).
    pub fn nieuw() -> CryptState {
        use rand::RngCore;
        let mut r = rand::thread_rng();
        let (mut k, mut e, mut d) = ([0u8; BLOK], [0u8; BLOK], [0u8; BLOK]);
        r.fill_bytes(&mut k);
        r.fill_bytes(&mut e);
        r.fill_bytes(&mut d);
        CryptState::met(k, e, d)
    }

    /// Mumbles `setKey(sleutel, encrypt_iv, decrypt_iv)`.
    pub fn met(sleutel: [u8; BLOK], encrypt_iv: [u8; BLOK], decrypt_iv: [u8; BLOK]) -> CryptState {
        CryptState {
            sleutel,
            aes: Aes128::new(&sleutel.into()),
            encrypt_iv,
            decrypt_iv,
            geschiedenis: [0; 256],
            goed: 0,
            laat: 0,
            kwijt: 0,
            laatst_goed: Instant::now(),
        }
    }

    pub fn sleutel(&self) -> [u8; BLOK] {
        self.sleutel
    }

    /// Resync: de client stuurt zijn `encrypt_iv` (onze `decrypt_iv`).
    pub fn zet_decrypt_iv(&mut self, iv: &[u8]) -> bool {
        match <[u8; BLOK]>::try_from(iv) {
            Ok(iv) => {
                self.decrypt_iv = iv;
                true
            }
            Err(_) => false,
        }
    }

    fn enc(&self, x: u128) -> u128 {
        let mut b = GenericArray::from(x.to_be_bytes());
        self.aes.encrypt_block(&mut b);
        u128::from_be_bytes(b.into())
    }

    fn dec(&self, x: u128) -> u128 {
        let mut b = GenericArray::from(x.to_be_bytes());
        self.aes.decrypt_block(&mut b);
        u128::from_be_bytes(b.into())
    }

    /// Versleutelen: 4 bytes kop + versleutelde inhoud.
    pub fn encrypt(&mut self, plain: &[u8]) -> Vec<u8> {
        for b in self.encrypt_iv.iter_mut() {
            *b = b.wrapping_add(1);
            if *b != 0 {
                break;
            }
        }
        let mut uit = vec![0u8; plain.len() + 4];
        let (tag, _) = self.ocb_encrypt(plain, &mut uit[4..], &self.encrypt_iv, true);
        uit[0] = self.encrypt_iv[0];
        uit[1..4].copy_from_slice(&tag[..3]);
        uit
    }

    /// Ontsleutelen, met herstel van de IV-teller en weigeren van herhalingen (Mumbles `decrypt`).
    pub fn decrypt(&mut self, bron: &[u8]) -> Option<Vec<u8>> {
        if bron.len() < 4 {
            return None;
        }
        let bewaard = self.decrypt_iv;
        let ivbyte = bron[0];
        let mut herstel = false;
        let mut kwijt: i32 = 0;
        let mut laat: i32 = 0;
        let div = &mut self.decrypt_iv;
        if div[0].wrapping_add(1) == ivbyte {
            // op volgorde
            if ivbyte > div[0] {
                div[0] = ivbyte;
            } else if ivbyte < div[0] {
                div[0] = ivbyte;
                for b in div.iter_mut().skip(1) {
                    *b = b.wrapping_add(1);
                    if *b != 0 {
                        break;
                    }
                }
            } else {
                return None;
            }
        } else {
            // buiten volgorde of herhaling
            let mut diff = ivbyte as i32 - div[0] as i32;
            if diff > 128 {
                diff -= 256;
            } else if diff < -128 {
                diff += 256;
            }
            if ivbyte < div[0] && diff > -30 && diff < 0 {
                // te laat, zonder omslag
                laat = 1;
                kwijt = -1;
                div[0] = ivbyte;
                herstel = true;
            } else if ivbyte > div[0] && diff > -30 && diff < 0 {
                // te laat, uit de vorige ronde (laatste was 0x02, nu komt 0xff)
                laat = 1;
                kwijt = -1;
                div[0] = ivbyte;
                for b in div.iter_mut().skip(1) {
                    let oud = *b;
                    *b = b.wrapping_sub(1);
                    if oud != 0 {
                        break;
                    }
                }
                herstel = true;
            } else if ivbyte > div[0] && diff > 0 {
                // een paar verloren
                kwijt = ivbyte as i32 - div[0] as i32 - 1;
                div[0] = ivbyte;
            } else if ivbyte < div[0] && diff > 0 {
                // een paar verloren en omgeslagen
                kwijt = 256 - div[0] as i32 + ivbyte as i32 - 1;
                div[0] = ivbyte;
                for b in div.iter_mut().skip(1) {
                    *b = b.wrapping_add(1);
                    if *b != 0 {
                        break;
                    }
                }
            } else {
                return None;
            }
            if self.geschiedenis[div[0] as usize] == div[1] {
                self.decrypt_iv = bewaard;
                return None;
            }
        }
        let mut plain = vec![0u8; bron.len() - 4];
        let iv = self.decrypt_iv;
        let (tag, ok) = self.ocb_decrypt(&bron[4..], &mut plain, &iv);
        if !ok || tag[..3] != bron[1..4] {
            self.decrypt_iv = bewaard;
            return None;
        }
        self.geschiedenis[iv[0] as usize] = iv[1];
        if herstel {
            self.decrypt_iv = bewaard;
        }
        self.goed += 1;
        if laat > 0 {
            self.laat += laat as u32;
        } else if self.laat as i32 > laat.abs() {
            self.laat -= laat.unsigned_abs();
        }
        if kwijt > 0 {
            self.kwijt += kwijt as u32;
        } else if self.kwijt as i32 > kwijt.abs() {
            self.kwijt -= kwijt.unsigned_abs();
        }
        self.laatst_goed = Instant::now();
        Some(plain)
    }

    /// OCB2-versleuteling; `false` als de XEX*-tegenmaatregel ingreep en `aanpassen` uit stond.
    fn ocb_encrypt(&self, plain: &[u8], uit: &mut [u8], nonce: &[u8; BLOK], aanpassen: bool) -> ([u8; BLOK], bool) {
        let mut ok = true;
        let mut delta = self.enc(u128::from_be_bytes(*nonce));
        let mut checksum = 0u128;
        let mut len = plain.len();
        let mut o = 0;
        while len > BLOK {
            // Tegen de XEX*-aanval: het voorlaatste blok mag niet op de laatste byte na nul zijn.
            // Mumble draait dan bit 0 van byte 0 om (digitale stilte geeft zulke blokken vaak).
            let mut omdraaien = false;
            if len - BLOK <= BLOK && plain[o..o + BLOK - 1].iter().all(|b| *b == 0) {
                if aanpassen {
                    omdraaien = true;
                } else {
                    ok = false;
                }
            }
            let p = blok(&plain[o..]);
            delta = s2(delta);
            let mut tmp = delta ^ p;
            if omdraaien {
                tmp ^= 1u128 << 120;
            }
            tmp = self.enc(tmp);
            uit[o..o + BLOK].copy_from_slice(&(delta ^ tmp).to_be_bytes());
            checksum ^= p;
            if omdraaien {
                checksum ^= 1u128 << 120;
            }
            len -= BLOK;
            o += BLOK;
        }
        delta = s2(delta);
        let pad = self.enc(delta ^ (len as u128 * 8));
        let mut tb = pad.to_be_bytes();
        tb[..len].copy_from_slice(&plain[o..]);
        let tmp = u128::from_be_bytes(tb);
        checksum ^= tmp;
        uit[o..].copy_from_slice(&(pad ^ tmp).to_be_bytes()[..len]);
        delta = s3(delta);
        (self.enc(delta ^ checksum).to_be_bytes(), ok)
    }

    /// OCB2-ontsleuteling; `false` als het laatste blok op een XEX*-vervalsing lijkt.
    fn ocb_decrypt(&self, versleuteld: &[u8], plain: &mut [u8], nonce: &[u8; BLOK]) -> ([u8; BLOK], bool) {
        let mut ok = true;
        let mut delta = self.enc(u128::from_be_bytes(*nonce));
        let mut checksum = 0u128;
        let mut len = versleuteld.len();
        let mut o = 0;
        while len > BLOK {
            delta = s2(delta);
            let p = delta ^ self.dec(delta ^ blok(&versleuteld[o..]));
            plain[o..o + BLOK].copy_from_slice(&p.to_be_bytes());
            checksum ^= p;
            len -= BLOK;
            o += BLOK;
        }
        delta = s2(delta);
        let pad = self.enc(delta ^ (len as u128 * 8));
        let mut tb = [0u8; BLOK];
        tb[..len].copy_from_slice(&versleuteld[o..]);
        let tmp = u128::from_be_bytes(tb) ^ pad;
        checksum ^= tmp;
        let tmpb = tmp.to_be_bytes();
        plain[o..].copy_from_slice(&tmpb[..len]);
        if tmpb[..BLOK - 1] == delta.to_be_bytes()[..BLOK - 1] {
            ok = false;
        }
        delta = s3(delta);
        (self.enc(delta ^ checksum).to_be_bytes(), ok)
    }
}

/// Mumbles eigen tests (src/tests/TestCrypt/TestCrypt.cpp), naar Rust omgezet.
#[cfg(test)]
mod tests {
    use super::*;

    const SLEUTEL: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    const NONCE: [u8; 16] = [0xff, 0xee, 0xdd, 0xcc, 0xbb, 0xaa, 0x99, 0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11, 0x00];

    /// Testvectoren uit draft-krovetz-ocb-00 (OCB-AES-128-0B en -40B), zoals in Mumbles `testvectors`.
    #[test]
    fn testvectoren() {
        let cs = CryptState::met(SLEUTEL, SLEUTEL, SLEUTEL);
        let (tag, ok) = cs.ocb_encrypt(&[], &mut [], &SLEUTEL, true);
        assert!(ok);
        assert_eq!(tag, [0xBF, 0x31, 0x08, 0x13, 0x07, 0x73, 0xAD, 0x5E, 0xC7, 0x0E, 0xC6, 0x9E, 0x78, 0x75, 0xA7, 0xB0]);
        let bron: Vec<u8> = (0..40).collect();
        let mut uit = [0u8; 40];
        let (tag, ok) = cs.ocb_encrypt(&bron, &mut uit, &SLEUTEL, true);
        assert!(ok);
        assert_eq!(tag, [0x9D, 0xB0, 0xCD, 0xF8, 0x80, 0xF7, 0x3E, 0x3E, 0x10, 0xD4, 0xEB, 0x32, 0x17, 0x76, 0x66, 0x88]);
        assert_eq!(
            uit,
            [
                0xF7, 0x5D, 0x6B, 0xC8, 0xB4, 0xDC, 0x8D, 0x66, 0xB8, 0x36, 0xA2, 0xB0, 0x8B, 0x32, 0xA6, 0x36, 0x9F, 0x1C, 0xD3, 0xC5, 0x22,
                0x8D, 0x79, 0xFD, 0x6C, 0x26, 0x7F, 0x5F, 0x6A, 0xA7, 0xB2, 0x31, 0xC7, 0xDF, 0xB9, 0xD5, 0x99, 0x51, 0xAE, 0x9C
            ]
        );
        // en terug
        let mut terug = [0u8; 40];
        let (tag2, ok) = cs.ocb_decrypt(&uit, &mut terug, &SLEUTEL);
        assert!(ok);
        assert_eq!(tag2, tag);
        assert_eq!(&terug[..], &bron[..]);
    }

    /// `authcrypt`: heen en terug voor lengtes 0..128.
    #[test]
    fn heen_en_terug_alle_lengtes() {
        let cs = CryptState::met(SLEUTEL, NONCE, NONCE);
        for len in 0..128usize {
            let bron: Vec<u8> = (0..len).map(|i| (i + 1) as u8).collect();
            let mut v = vec![0u8; len];
            let mut d = vec![0u8; len];
            let (t1, ok1) = cs.ocb_encrypt(&bron, &mut v, &NONCE, true);
            let (t2, ok2) = cs.ocb_decrypt(&v, &mut d, &NONCE);
            assert!(ok1 && ok2, "{len}");
            assert_eq!(t1, t2, "{len}");
            assert_eq!(d, bron, "{len}");
        }
    }

    /// `xexstarAttack`: de aanval uit sectie 4.1 van eprint 2019/311 wordt herkend en voorkomen.
    #[test]
    fn xexster_aanval() {
        let cs = CryptState::met(SLEUTEL, NONCE, NONCE);
        let mut bron = vec![0u8; 32];
        bron[15] = 128;
        bron[16..].fill(42);
        let mut v = vec![0u8; 32];
        let (_, ok_enc) = cs.ocb_encrypt(&bron, &mut v, &NONCE, false);
        // de aanval
        v[15] ^= 128;
        let mut tag = [0u8; 16];
        for i in 0..16 {
            tag[i] = bron[16 + i] ^ v[16 + i];
        }
        let mut d = vec![0u8; 16];
        let (dtag, ok_dec) = cs.ocb_decrypt(&v[..16], &mut d, &NONCE);
        assert_eq!(dtag, tag, "vervalste tag klopt (aanval goed nagebootst)");
        assert!(!ok_enc);
        assert!(!ok_dec);
        // met aanpassen: bit 0 van byte 0 omgedraaid, verder heen en terug in orde
        let (t1, ok1) = cs.ocb_encrypt(&bron, &mut v, &NONCE, true);
        let mut d = vec![0u8; 32];
        let (t2, ok2) = cs.ocb_decrypt(&v, &mut d, &NONCE);
        assert!(ok1 && ok2);
        assert_eq!(t1, t2);
        assert_eq!(bron[0], 0);
        assert_eq!(d[0], 1);
    }

    fn paar() -> (CryptState, CryptState) {
        let mut enc = CryptState::nieuw();
        enc.encrypt_iv = [0x55; 16];
        let dec = CryptState::met(enc.sleutel(), enc.decrypt_iv, enc.encrypt_iv);
        (enc, dec)
    }

    /// `ivrecovery`: herhaling geweigerd, verloren pakketten en omslag hersteld, te ver omgeslagen niet.
    #[test]
    fn iv_herstel() {
        let (mut enc, mut dec) = paar();
        let geheim = b"abcdefghi\0";
        let v = enc.encrypt(geheim);
        assert_eq!(dec.decrypt(&v).as_deref(), Some(&geheim[..]));
        assert!(dec.decrypt(&v).is_none(), "herhaling");
        let mut v = vec![];
        for _ in 0..16 {
            v = enc.encrypt(geheim);
        }
        assert!(dec.decrypt(&v).is_some());
        for _ in 0..128 {
            dec.kwijt = 0;
            for _ in 0..15 {
                v = enc.encrypt(geheim);
            }
            assert!(dec.decrypt(&v).is_some());
            assert_eq!(dec.kwijt, 14);
        }
        assert_eq!(enc.encrypt_iv, dec.decrypt_iv);
        for _ in 0..257 {
            v = enc.encrypt(geheim);
        }
        assert!(dec.decrypt(&v).is_none(), "te ver omgeslagen");
        dec.decrypt_iv = enc.encrypt_iv;
        let v = enc.encrypt(geheim);
        assert!(dec.decrypt(&v).is_some());
    }

    /// `reverserecovery`: tot 30 pakketten te laat gaat goed, verder niet; herhalingen altijd geweigerd.
    #[test]
    fn te_laat_en_herhaling() {
        let (mut enc, mut dec) = paar();
        let geheim = b"abcdefghi\0";
        let v: Vec<Vec<u8>> = (0..128).map(|_| enc.encrypt(geheim)).collect();
        for i in 0..30 {
            assert!(dec.decrypt(&v[127 - i]).is_some(), "{i}");
        }
        for i in 30..128 {
            assert!(dec.decrypt(&v[127 - i]).is_none(), "{i}");
        }
        for i in 0..30 {
            assert!(dec.decrypt(&v[127 - i]).is_none(), "herhaling {i}");
        }
        let v: Vec<Vec<u8>> = (0..512).map(|_| enc.encrypt(geheim)).collect();
        for p in &v {
            assert!(dec.decrypt(p).is_some());
        }
        for p in &v {
            assert!(dec.decrypt(p).is_none());
        }
    }

    /// `tamper`: elke omgedraaide bit wordt geweigerd.
    #[test]
    fn geknoeid() {
        let mut cs = CryptState::met(SLEUTEL, NONCE, NONCE);
        let bericht = b"It was a funky funky town!\0";
        let mut v = cs.encrypt(bericht);
        for i in 0..bericht.len() * 8 {
            v[i / 8] ^= 1 << (i % 8);
            assert!(cs.decrypt(&v).is_none(), "bit {i}");
            v[i / 8] ^= 1 << (i % 8);
        }
        assert_eq!(cs.decrypt(&v).as_deref(), Some(&bericht[..]));
    }
}
