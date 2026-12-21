//! Eigen certificaatautoriteit: CA, servercertificaat, clientcertificaten (CSR van ATAK/iTAK of
//! zelf gemaakt) en PKCS#12-bestanden voor verbindingspakketten.
//! Intrekken werkt echt: elk uitgegeven certificaat staat in de database en wordt bij elke
//! TLS-verbinding gecontroleerd (zie `db::cert_ok`).

use crate::config::{Config, Paths};
use crate::db::Db;
use anyhow::{bail, Context};
use rcgen::{
    BasicConstraints, Certificate, CertificateParams, CertificateSigningRequestParams, DistinguishedName, DnType,
    ExtendedKeyUsagePurpose, IsCa, KeyPair, KeyUsagePurpose, SerialNumber,
};
use std::path::{Path, PathBuf};
use time::{Duration, OffsetDateTime};

pub struct Ca {
    cert: Certificate,
    key: KeyPair,
    /// PEM van de CA zoals op schijf (de handtekening van `cert` hierboven is opnieuw gemaakt).
    pub ca_pem: String,
    pub ca_der: Vec<u8>,
    dir: PathBuf,
    org: String,
    org_unit: String,
    client_days: u32,
}

pub struct Issued {
    pub cert_pem: String,
    pub cert_der: Vec<u8>,
    pub key_der: Option<Vec<u8>>,
    pub serial: String,
}

fn random_serial() -> (SerialNumber, String) {
    use rand::RngCore;
    let mut b = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut b);
    b[0] = (b[0] & 0x7f) | 0x01; // positief en geen voorloopnul: zelfde bytes in DER als hier
    (SerialNumber::from_slice(&b), hex::encode(b))
}

fn dn(cn: &str, org: &str, ou: &str) -> DistinguishedName {
    let mut d = DistinguishedName::new();
    d.push(DnType::CommonName, cn);
    d.push(DnType::OrganizationName, org);
    d.push(DnType::OrganizationalUnitName, ou);
    d
}

fn pem_to_der(pem: &str) -> anyhow::Result<Vec<u8>> {
    let mut r = std::io::BufReader::new(pem.as_bytes());
    let c = rustls_pemfile::certs(&mut r).next().context("no certificate in PEM")??;
    Ok(c.to_vec())
}

fn write_private(path: &Path, data: &str) -> anyhow::Result<()> {
    std::fs::write(path, data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Serienummer (hex) uit een DER-certificaat, zoals we het in de database zetten.
pub fn serial_of(der: &[u8]) -> Option<String> {
    let (_, c) = x509_parser::parse_x509_certificate(der).ok()?;
    let raw = c.tbs_certificate.raw_serial();
    // een eventuele DER-voorloopnul weghalen
    let raw = if raw.len() > 1 && raw[0] == 0 { &raw[1..] } else { raw };
    Some(hex::encode(raw))
}

/// Common name uit een DER-certificaat.
pub fn cn_of(der: &[u8]) -> Option<String> {
    let (_, c) = x509_parser::parse_x509_certificate(der).ok()?;
    let cn = c.subject().iter_common_name().next()?.as_str().ok()?.to_string();
    Some(cn)
}

impl Ca {
    /// CA laden, of bij de eerste start aanmaken (inclusief servercertificaat).
    pub fn load_or_create(cfg: &Config) -> anyhow::Result<Ca> {
        let dir = cfg.ca_dir();
        std::fs::create_dir_all(&dir)?;
        let (cp, kp) = (dir.join("ca.pem"), dir.join("ca.key"));
        let (ca_pem, key) = if cp.exists() {
            let key = KeyPair::from_pem(&std::fs::read_to_string(&kp)?).context("ca.key")?;
            (std::fs::read_to_string(&cp)?, key)
        } else {
            tracing::info!("creating new CA in {}", dir.display());
            let key = KeyPair::generate()?;
            let mut p = CertificateParams::new(Vec::<String>::new())?;
            p.distinguished_name = dn(&format!("{} CA", cfg.ca.organization), &cfg.ca.organization, &cfg.ca.org_unit);
            p.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
            p.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign, KeyUsagePurpose::DigitalSignature];
            p.not_before = OffsetDateTime::now_utc() - Duration::days(1);
            p.not_after = OffsetDateTime::now_utc() + Duration::days(3650);
            p.serial_number = Some(random_serial().0);
            let c = p.self_signed(&key)?;
            write_private(&kp, &key.serialize_pem())?;
            std::fs::write(&cp, c.pem())?;
            (c.pem(), key)
        };
        // rcgen wil een Certificate-object als uitgever; dezelfde naam en sleutel, dus gelijkwaardig
        let params = CertificateParams::from_ca_cert_pem(&ca_pem)?;
        let cert = params.self_signed(&key)?;
        let ca = Ca {
            cert,
            key,
            ca_der: pem_to_der(&ca_pem)?,
            ca_pem,
            dir,
            org: cfg.ca.organization.clone(),
            org_unit: cfg.ca.org_unit.clone(),
            client_days: cfg.ca.client_days,
        };
        ca.ensure_server_cert(cfg)?;
        Ok(ca)
    }

    pub fn server_cert_path(&self) -> PathBuf {
        self.dir.join("server.pem")
    }
    pub fn server_key_path(&self) -> PathBuf {
        self.dir.join("server.key")
    }

    /// Federatie (veldkant): servercertificaat van de centrale CA, als dat er is (telefoons vertrouwen dan ook
    /// de veldserver).
    pub fn fed_server_paths(&self) -> (PathBuf, PathBuf) {
        (self.dir.join("fed-server.pem"), self.dir.join("fed-server.key"))
    }

    /// Federatie (veldkant): CA van de centrale server, voor clientcertificaten van centraal gekoppelde telefoons.
    pub fn centraal_ca_path(&self) -> PathBuf {
        self.dir.join("centraal-ca.pem")
    }

    pub fn extra_roots(&self) -> Vec<Vec<u8>> {
        std::fs::read_to_string(self.centraal_ca_path()).ok().and_then(|p| pem_to_der(&p).ok()).into_iter().collect()
    }

    /// Servercertificaat voor andere namen (federatie: voor een veldserver). Geeft (keten-PEM, sleutel-PEM).
    pub fn issue_server_for(&self, names: &[String]) -> anyhow::Result<(String, String)> {
        let key = KeyPair::generate()?;
        let mut p = CertificateParams::new(names.to_vec())?;
        p.distinguished_name = dn(names.first().map(String::as_str).unwrap_or("veld"), &self.org, &self.org_unit);
        p.key_usages = vec![KeyUsagePurpose::DigitalSignature, KeyUsagePurpose::KeyEncipherment];
        p.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth, ExtendedKeyUsagePurpose::ClientAuth];
        p.not_before = OffsetDateTime::now_utc() - Duration::days(1);
        p.not_after = OffsetDateTime::now_utc() + Duration::days(800);
        p.serial_number = Some(random_serial().0);
        p.use_authority_key_identifier_extension = true;
        let c = p.signed_by(&key, &self.cert, &self.key)?;
        Ok((format!("{}{}", c.pem(), self.ca_pem), key.serialize_pem()))
    }

    /// Servercertificaat maken of vernieuwen als de namen veranderd zijn of het bijna verloopt.
    fn ensure_server_cert(&self, cfg: &Config) -> anyhow::Result<()> {
        let mut names = vec![cfg.hostname.clone()];
        names.extend(cfg.extra_names.iter().cloned());
        let names_file = self.dir.join("server.names");
        let want = names.join("\n");
        let fresh = self.server_cert_path().exists()
            && std::fs::read_to_string(&names_file).map(|n| n == want).unwrap_or(false)
            && std::fs::read_to_string(self.server_cert_path())
                .ok()
                .and_then(|p| pem_to_der(&p).ok())
                .and_then(|d| {
                    let (_, c) = x509_parser::parse_x509_certificate(&d).ok()?;
                    let v = c.validity();
                    let ios_ok = v.not_after.timestamp() - v.not_before.timestamp() <= 825 * 86400;
                    Some(ios_ok && v.not_after.timestamp() - OffsetDateTime::now_utc().unix_timestamp() > 30 * 86400)
                })
                .unwrap_or(false);
        if fresh {
            return Ok(());
        }
        tracing::info!("creating server certificate for {names:?}");
        let key = KeyPair::generate()?;
        let mut p = CertificateParams::new(names.clone())?;
        p.distinguished_name = dn(&cfg.hostname, &self.org, &self.org_unit);
        p.key_usages = vec![KeyUsagePurpose::DigitalSignature, KeyUsagePurpose::KeyEncipherment];
        p.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth, ExtendedKeyUsagePurpose::ClientAuth];
        p.not_before = OffsetDateTime::now_utc() - Duration::days(1);
        // iOS (iTAK) weigert servercertificaten die langer dan 825 dagen geldig zijn (van not_before tot not_after)
        p.not_after = OffsetDateTime::now_utc() + Duration::days(800);
        p.serial_number = Some(random_serial().0);
        let c = p.signed_by(&key, &self.cert, &self.key)?;
        write_private(&self.server_key_path(), &key.serialize_pem())?;
        // keten: server + CA
        std::fs::write(self.server_cert_path(), format!("{}{}", c.pem(), self.ca_pem))?;
        std::fs::write(names_file, want)?;
        Ok(())
    }

    fn client_params(&self, p: &mut CertificateParams) -> String {
        let (serial, hex) = random_serial();
        p.serial_number = Some(serial);
        p.is_ca = IsCa::ExplicitNoCa;
        p.key_usages = vec![KeyUsagePurpose::DigitalSignature, KeyUsagePurpose::KeyEncipherment];
        p.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];
        p.not_before = OffsetDateTime::now_utc() - Duration::hours(1);
        p.not_after = OffsetDateTime::now_utc() + Duration::days(self.client_days as i64);
        hex
    }

    fn record(&self, db: &Db, username: &str, uid: Option<&str>, serial: &str) -> anyhow::Result<()> {
        let now = chrono::Utc::now();
        let exp = now + chrono::Duration::days(self.client_days as i64);
        let f = |t: chrono::DateTime<chrono::Utc>| t.to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        db.add_cert(serial, username, uid, &f(now), &f(exp))
    }

    /// CSR van ATAK/iTAK ondertekenen. ATAK stuurt soms alleen base64 zonder PEM-kopregels.
    /// De CN moet gelijk zijn aan de gebruikersnaam (zoals OpenTAKServer).
    pub fn sign_csr(&self, db: &Db, csr: &str, username: &str, uid: Option<&str>) -> anyhow::Result<Issued> {
        let mut pem = csr.trim().to_string();
        if !pem.contains("BEGIN CERTIFICATE REQUEST") {
            pem = format!("-----BEGIN CERTIFICATE REQUEST-----\n{pem}\n-----END CERTIFICATE REQUEST-----\n");
        }
        let mut req = CertificateSigningRequestParams::from_pem(&pem).context("invalid CSR")?;
        let cn = req
            .params
            .distinguished_name
            .get(&DnType::CommonName)
            .and_then(dn_value_str)
            .unwrap_or_default();
        if cn != username {
            bail!("CN in CSR ({cn}) does not match the username ({username})");
        }
        req.params.distinguished_name = dn(username, &self.org, &self.org_unit);
        let serial = self.client_params(&mut req.params);
        let c = req.signed_by(&self.cert, &self.key)?;
        self.record(db, username, uid, &serial)?;
        Ok(Issued { cert_pem: c.pem(), cert_der: c.der().to_vec(), key_der: None, serial })
    }

    /// Clientcertificaat mét sleutel maken (voor een verbindingspakket of de web-UI).
    pub fn issue_client(&self, db: &Db, username: &str) -> anyhow::Result<Issued> {
        let key = KeyPair::generate()?;
        let mut p = CertificateParams::new(Vec::<String>::new())?;
        p.distinguished_name = dn(username, &self.org, &self.org_unit);
        let serial = self.client_params(&mut p);
        let c = p.signed_by(&key, &self.cert, &self.key)?;
        self.record(db, username, None, &serial)?;
        Ok(Issued { cert_pem: c.pem(), cert_der: c.der().to_vec(), key_der: Some(key.serialize_der()), serial })
    }

    /// PEM zonder kop- en voetregels (zoals ATAK het in het inschrijfantwoord verwacht).
    pub fn strip_pem(pem: &str) -> String {
        pem.lines().filter(|l| !l.starts_with("-----")).collect::<Vec<_>>().join("\n")
    }

    /// PKCS#12 met clientsleutel, certificaat en CA.
    pub fn client_p12(&self, issued: &Issued, password: &str, name: &str) -> anyhow::Result<Vec<u8>> {
        let key = issued.key_der.as_ref().context("no key")?;
        let pfx = p12::PFX::new(&issued.cert_der, key, Some(&self.ca_der), password, name).context("creating p12")?;
        Ok(pfx.to_der())
    }

    /// PKCS#12 met alleen het CA-certificaat (truststore voor ATAK).
    pub fn truststore_p12(&self, password: &str) -> anyhow::Result<Vec<u8>> {
        truststore(&self.ca_der, password, &format!("{} CA", self.org))
    }
}

fn dn_value_str(v: &rcgen::DnValue) -> Option<String> {
    use rcgen::DnValue::*;
    Some(match v {
        Utf8String(s) => s.clone(),
        PrintableString(s) => s.as_str().to_string(),
        Ia5String(s) => s.as_str().to_string(),
        TeletexString(s) => s.as_str().to_string(),
        BmpString(s) => String::from_utf16(&s.as_bytes().chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()).ok()?,
        UniversalString(_) => return None,
        _ => return None,
    })
}

fn bmp_string(s: &str) -> Vec<u8> {
    let mut b: Vec<u8> = s.encode_utf16().flat_map(|c| c.to_be_bytes()).collect();
    b.extend_from_slice(&[0, 0]);
    b
}

/// PKCS#12 met alleen certificaten (de p12-crate kan dat zelf niet). Zelfde versleuteling als `PFX::new`
/// (3DES/SHA1), die ook oude Android-versies lezen.
fn truststore(ca_der: &[u8], password: &str, name: &str) -> anyhow::Result<Vec<u8>> {
    use p12::{CertBag, ContentInfo, EncryptedData, MacData, PKCS12Attribute, SafeBag, SafeBagKind, PFX};
    let pw = bmp_string(password);
    let bag = SafeBag { bag: SafeBagKind::CertBag(CertBag::X509(ca_der.to_vec())), attributes: vec![PKCS12Attribute::FriendlyName(name.into())] };
    let enc = EncryptedData::from_safe_bags(&[bag], &pw).context("encrypting truststore")?;
    let contents = yasna::construct_der(|w| w.write_sequence_of(|w| ContentInfo::EncryptedData(enc).write(w.next())));
    let mac = MacData::new(&contents, &pw);
    Ok(PFX { version: 3, auth_safe: ContentInfo::Data(contents), mac_data: Some(mac) }.to_der())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (tempfile::TempDir, Config, Ca, Db) {
        let t = tempfile::tempdir().unwrap();
        let cfg = Config { data_dir: t.path().into(), hostname: "tak.example.nl".into(), extra_names: vec!["10.0.0.1".into()], ..Default::default() };
        let ca = Ca::load_or_create(&cfg).unwrap();
        let db = Db::memory();
        (t, cfg, ca, db)
    }

    #[test]
    fn ca_blijft_gelijk_na_herladen() {
        let (_t, cfg, ca, _) = setup();
        let ca2 = Ca::load_or_create(&cfg).unwrap();
        assert_eq!(ca.ca_pem, ca2.ca_pem);
        assert!(ca.server_cert_path().exists());
    }

    #[test]
    fn csr_ondertekenen() {
        let (_t, _cfg, ca, db) = setup();
        db.add_user("romeo", "geheim123", "user", &[]).unwrap();
        let key = KeyPair::generate().unwrap();
        let mut p = CertificateParams::new(Vec::<String>::new()).unwrap();
        p.distinguished_name = DistinguishedName::new();
        p.distinguished_name.push(DnType::CommonName, "romeo");
        let csr = p.serialize_request(&key).unwrap().pem().unwrap();
        let issued = ca.sign_csr(&db, &Ca::strip_pem(&csr), "romeo", Some("ANDROID-1")).unwrap();
        assert_eq!(serial_of(&issued.cert_der).unwrap(), issued.serial);
        assert_eq!(cn_of(&issued.cert_der).as_deref(), Some("romeo"));
        assert_eq!(db.cert_ok(&issued.serial).as_deref(), Some("romeo"));
        // verkeerde CN
        assert!(ca.sign_csr(&db, &csr, "india", None).is_err());
    }

    #[test]
    fn p12_terug_te_lezen() {
        let (_t, _cfg, ca, db) = setup();
        db.add_user("india", "geheim123", "user", &[]).unwrap();
        let i = ca.issue_client(&db, "india").unwrap();
        let p = p12::PFX::parse(&ca.client_p12(&i, "atakatak", "india").unwrap()).unwrap();
        assert!(p.verify_mac("atakatak"));
        assert_eq!(p.key_bags("atakatak").unwrap().len(), 1);
        let t = p12::PFX::parse(&ca.truststore_p12("atakatak").unwrap()).unwrap();
        assert!(t.verify_mac("atakatak"));
        assert_eq!(t.cert_x509_bags("atakatak").unwrap(), vec![ca.ca_der.clone()]);
    }
}
