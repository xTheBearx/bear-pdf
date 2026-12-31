//! Makes a signing identity for someone who has none: a new key and a certificate it signs
//! for itself, in a `.p12` file that only its password opens.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use bear_pdf_core::certificate::Sign;
use p12_keystore::{Certificate, KeyStore, KeyStoreEntry, PrivateKey, PrivateKeyChain};
use p256::ecdsa::signature::Signer;
use p256::pkcs8::EncodePrivateKey;
use rand::Rng;

use crate::{der, ssh};

/// Fewer letters than this are too easily guessed for a key kept in a file.
pub const SHORTEST: usize = 8;

fn new_key() -> Result<p256::SecretKey, String> {
    let mut bytes = [0u8; 32];
    // A number outside the curve's range is all but impossible; another is drawn if so.
    for _ in 0..4 {
        rand::rng().fill_bytes(&mut bytes);
        if let Ok(key) = p256::SecretKey::from_slice(&bytes) {
            return Ok(key);
        }
    }
    Err("no key could be made".to_string())
}

/// A new identity's `.p12` file.
fn made(name: &str, email: &str, password: &str) -> Result<Vec<u8>, String> {
    let failed = |_| "the identity could not be written".to_string();
    let secret = new_key()?;
    let key = p256::ecdsa::SigningKey::from(&secret);
    let point = key.verifying_key().to_sec1_point(false);
    let algorithm = der::sequence(&[
        &der::oid("1.2.840.10045.2.1"),
        &der::oid("1.2.840.10045.3.1.7"),
    ]);
    let public = der::sequence(&[&algorithm, &der::bits(point.as_bytes())]);
    let sign: Arc<Sign> = Arc::new(move |m: &[u8]| {
        let signature: p256::ecdsa::DerSignature = key.sign(m);
        Ok(signature.to_bytes().to_vec())
    });
    let certificate = ssh::certificate(ssh::Kind::P256, &public, name, email, sign.as_ref())?;
    let certificate = Certificate::from_der(&certificate).map_err(failed)?;
    let private = secret
        .to_pkcs8_der()
        .map_err(|_| "the identity could not be written".to_string())?;
    let private = PrivateKey::from_der(private.as_bytes()).map_err(failed)?;
    let chain = PrivateKeyChain::new(b"bear-pdf".to_vec(), private, [certificate]);
    let mut store = KeyStore::new();
    store.add_entry(name, KeyStoreEntry::PrivateKeyChain(chain));
    store.writer(password).write().map_err(failed)
}

/// Writes a new identity to `path`, which must not be there yet.
pub fn identity(path: &Path, name: &str, email: &str, password: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("type the name the certificate is for".to_string());
    }
    if password.chars().count() < SHORTEST {
        return Err(format!("the password needs at least {SHORTEST} characters"));
    }
    let data = made(name, email.trim(), password)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => "a file of that name is there already".to_string(),
        _ => format!("the file cannot be written ({e})"),
    })?;
    file.write_all(&data)
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("the file cannot be written ({e})"))
}
