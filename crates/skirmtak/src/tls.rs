//! TLS-instellingen: servercertificaat van de eigen CA, met of zonder verplicht clientcertificaat.
//! Bewust `ring` als crypto (geen C/cmake nodig, makkelijk kruiscompileren naar aarch64-musl voor
//! bijv. de Flipper One); rustls markeert dat als verouderd omdat ring geen post-quantum heeft.
#![allow(deprecated)]

use crate::ca::Ca;
use crate::db::Db;
use anyhow::Context;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::server::WebPkiClientVerifier;
use rustls::{RootCertStore, ServerConfig};
use std::sync::Arc;

fn load(ca: &Ca) -> anyhow::Result<(Vec<CertificateDer<'static>>, PrivateKeyDer<'static>)> {
    // veldserver in een federatie: het certificaat van de centrale CA (dat vertrouwen de telefoons al)
    let (fc, fk) = ca.fed_server_paths();
    let (cp, kp) = if fc.exists() && fk.exists() { (fc, fk) } else { (ca.server_cert_path(), ca.server_key_path()) };
    let chain = rustls_pemfile::certs(&mut std::io::BufReader::new(std::fs::File::open(cp)?))
        .collect::<Result<Vec<_>, _>>()?;
    let key = rustls_pemfile::private_key(&mut std::io::BufReader::new(std::fs::File::open(kp)?))?
        .context("no key in server.key")?;
    Ok((chain, key))
}

/// `client_auth`: clientcertificaat van onze CA verplicht (CoT 8089, Marti 8443).
pub fn server_config(ca: &Ca, client_auth: bool, alpn_http: bool) -> anyhow::Result<Arc<ServerConfig>> {
    let (chain, key) = load(ca)?;
    let builder = ServerConfig::builder();
    let mut cfg = if client_auth {
        let mut roots = RootCertStore::empty();
        roots.add(CertificateDer::from(ca.ca_der.clone()))?;
        for r in ca.extra_roots() {
            roots.add(CertificateDer::from(r))?;
        }
        let verifier = WebPkiClientVerifier::builder(Arc::new(roots)).build()?;
        builder.with_client_cert_verifier(verifier).with_single_cert(chain, key)?
    } else {
        builder.with_no_client_auth().with_single_cert(chain, key)?
    };
    if alpn_http {
        cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    }
    Ok(Arc::new(cfg))
}

/// Inschrijfpoort: publiek certificaat als dat ingesteld is, anders dat van de eigen CA.
pub fn enroll_config(ca: &Ca, cfg: &crate::config::Config) -> anyhow::Result<Arc<ServerConfig>> {
    let (Some(c), Some(k)) = (&cfg.ca.public_cert, &cfg.ca.public_key) else {
        return server_config(ca, false, true);
    };
    let chain = rustls_pemfile::certs(&mut std::io::BufReader::new(std::fs::File::open(c).with_context(|| c.display().to_string())?))
        .collect::<Result<Vec<_>, _>>()?;
    let key = rustls_pemfile::private_key(&mut std::io::BufReader::new(std::fs::File::open(k).with_context(|| k.display().to_string())?))?
        .context("no key in public_key")?;
    let mut s = ServerConfig::builder().with_no_client_auth().with_single_cert(chain, key)?;
    s.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(s))
}

/// Mumble: het publieke certificaat als dat er is (dan geen "vertrouw je deze server?" in Mumla), anders het
/// eigen servercertificaat. Geen clientcertificaat (inloggen met wachtwoord), geen ALPN.
pub fn mumble_config(ca: &Ca, cfg: &crate::config::Config) -> anyhow::Result<Arc<ServerConfig>> {
    let mut c = (*enroll_config(ca, cfg)?).clone();
    c.alpn_protocols.clear();
    Ok(Arc::new(c))
}

/// Gebruiker bij een (door rustls al tegen de CA gecontroleerd) clientcertificaat.
/// Controleert intrekking en of de gebruiker nog actief is.
pub fn user_for_cert(db: &Db, certs: Option<&[CertificateDer<'_>]>) -> Option<String> {
    let der = certs?.first()?;
    let serial = crate::ca::serial_of(der)?;
    match db.cert_ok(&serial) {
        Some(u) => Some(u),
        None => {
            tracing::warn!(
                "certificate {serial} ({}) rejected: unknown, revoked or user inactive",
                crate::ca::cn_of(der).unwrap_or_default()
            );
            None
        }
    }
}
