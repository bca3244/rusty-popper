//! The phone remote's secure (https) address: phone browsers only let a page
//! use the microphone, which Table Sound & Volume's decibel meter needs, when it
//! came over https. It's on the same port as the plain one, told apart by a
//! connection's first byte, so the firewall rule covers both.
//!
//! There's no authority to vouch for a cabinet on a home network, so it makes
//! its own certificate, and the phone warns about it once. The certificate is
//! kept, so that the phone doesn't warn again until the cabinet's address
//! changes or it runs out.

use anyhow::{Context, Result};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::ServerConfig;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// How long a certificate is good for (Apple's limit is 825 days), and when a
/// new one is made.
const VALID: Duration = Duration::from_secs(800 * 24 * 60 * 60);
const RENEW: Duration = Duration::from_secs(770 * 24 * 60 * 60);

/// Whether a connection that starts with this byte is a TLS one (a handshake
/// record); an HTTP request starts with a letter.
pub fn is_tls(first: u8) -> bool {
    first == 0x16
}

/// The certificate in use, made (or read) when a phone first asks.
pub struct Tls {
    dir: PathBuf,
    now: Mutex<Option<(Vec<String>, Arc<ServerConfig>)>>,
}

impl Tls {
    /// `dir` is where the certificate is kept.
    pub fn new(dir: PathBuf) -> Tls {
        Tls { dir, now: Mutex::new(None) }
    }

    /// The setup for a connection to the cabinet, known by `names` (host
    /// names and addresses).
    pub fn config(&self, names: &[String]) -> Result<Arc<ServerConfig>> {
        let mut now = self.now.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, c)) = now.as_ref().filter(|(has, _)| covers(has, names)) {
            return Ok(c.clone());
        }
        let (names, cert, key) = match read(&self.dir) {
            Some(kept) if covers(&kept.0, names) => kept,
            _ => make(&self.dir, names)?,
        };
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let mut config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()?
            .with_no_client_auth()
            .with_single_cert(vec![CertificateDer::from(cert)], PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)))?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        let config = Arc::new(config);
        *now = Some((names, config.clone()));
        Ok(config)
    }
}

fn covers(has: &[String], names: &[String]) -> bool {
    names.iter().all(|n| has.contains(n))
}

type Kept = (Vec<String>, Vec<u8>, Vec<u8>);

/// The certificate kept in `dir`, unless it's about to run out.
fn read(dir: &Path) -> Option<Kept> {
    let names = dir.join("names.txt");
    let age = SystemTime::now().duration_since(std::fs::metadata(&names).ok()?.modified().ok()?).ok()?;
    if age > RENEW {
        return None;
    }
    let names = std::fs::read_to_string(names).ok()?.lines().map(str::to_string).collect();
    Some((names, std::fs::read(dir.join("cert.der")).ok()?, std::fs::read(dir.join("key.der")).ok()?))
}

fn make(dir: &Path, names: &[String]) -> Result<Kept> {
    let key = rcgen::KeyPair::generate().context("making a key")?;
    let mut params = rcgen::CertificateParams::new(names.to_vec()).context("naming the certificate")?;
    params.distinguished_name = rcgen::DistinguishedName::new();
    params.distinguished_name.push(rcgen::DnType::CommonName, "Rusty Popper phone remote");
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    let now = SystemTime::now();
    // (From yesterday: the phone's clock may be a little behind.)
    params.not_before = (now - DAY).into();
    params.not_after = (now + VALID).into();
    let cert = params.self_signed(&key).context("making the certificate")?;
    let kept = (names.to_vec(), cert.der().to_vec(), key.serialize_der());
    let write = || -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        // The names last: without them the rest isn't used.
        let _ = std::fs::remove_file(dir.join("names.txt"));
        std::fs::write(dir.join("cert.der"), &kept.1)?;
        std::fs::write(dir.join("key.der"), &kept.2)?;
        std::fs::write(dir.join("names.txt"), names.join("\n"))
    };
    match write() {
        Ok(()) => log::info!("Phone remote: made a certificate for {}", names.join(", ")),
        // It works all the same, but phones will ask again next time.
        Err(e) => log::warn!("Phone remote: couldn't keep the certificate in {}: {e}", dir.display()),
    }
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_its_certificate_until_the_address_changes() {
        let dir = std::env::temp_dir().join(format!("rp-tls-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let names = |ip: &str| vec![ip.to_string(), "PINCAB".to_string()];
        let cert = || std::fs::read(dir.join("cert.der")).unwrap();
        Tls::new(dir.clone()).config(&names("192.168.1.20")).unwrap();
        let first = cert();
        // Started again, or asked by one of its names only.
        Tls::new(dir.clone()).config(&names("192.168.1.20")).unwrap();
        Tls::new(dir.clone()).config(&names("192.168.1.20")[..1]).unwrap();
        assert_eq!(cert(), first);
        Tls::new(dir.clone()).config(&names("192.168.1.21")).unwrap();
        assert_ne!(cert(), first);
        // A broken one isn't used for good.
        std::fs::remove_file(dir.join("key.der")).unwrap();
        Tls::new(dir.clone()).config(&names("192.168.1.21")).unwrap();
        assert!(dir.join("key.der").is_file());
        assert!(is_tls(0x16) && !is_tls(b'G') && !is_tls(b'P'));
        let _ = std::fs::remove_dir_all(dir);
    }
}
