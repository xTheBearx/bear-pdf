//! A signing certificate with its private key, read from a `.p12` or `.pfx` file.

use der::{Decode, Encode};
use p12_keystore::{KeyStore, Pkcs12ImportPolicy};
use rsa::pkcs1v15;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::{SignatureEncoding, Signer};
use sha2::Sha256;
use x509_cert::Certificate;

use crate::{Error, Result};

enum Key {
    Rsa(Box<pkcs1v15::SigningKey<Sha256>>),
    P256(p256::ecdsa::SigningKey),
}

pub struct Identity {
    key: Key,
    /// The signer's certificate first, then those above it.
    pub(crate) chain: Vec<Certificate>,
}

/// The name a certificate was made out to.
pub(crate) fn common_name(certificate: &Certificate) -> String {
    let subject = certificate.tbs_certificate().subject().to_string();
    subject
        .split(',')
        .find_map(|part| part.strip_prefix("CN="))
        .unwrap_or(&subject)
        .to_string()
}

impl Identity {
    pub fn open(file: &[u8], password: &str) -> Result<Self> {
        let store = KeyStore::from_pkcs12(file, password, Pkcs12ImportPolicy::Relaxed)
            .map_err(|_| Error::Refused("The certificate file or its password is wrong."))?;
        let (_, found) = store.private_key_chain().ok_or(Error::Refused(
            "This file holds no private key to sign with.",
        ))?;
        let der = found.key().as_der();
        let key = if let Ok(key) = rsa::PrivateKey::from_pkcs8_der(der) {
            Key::Rsa(Box::new(pkcs1v15::SigningKey::new(key)))
        } else if let Ok(key) = p256::ecdsa::SigningKey::from_pkcs8_der(der) {
            Key::P256(key)
        } else {
            return Err(Error::Refused("Only RSA and P-256 keys can sign here."));
        };
        let chain = found
            .certs()
            .iter()
            .map(|c| Certificate::from_der(c.as_der()))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| Error::Refused("The certificate in this file cannot be read."))?;
        if chain.is_empty() {
            return Err(Error::Refused("This file holds no certificate."));
        }
        Ok(Self { key, chain })
    }

    pub fn name(&self) -> String {
        common_name(&self.chain[0])
    }

    pub(crate) fn is_rsa(&self) -> bool {
        matches!(self.key, Key::Rsa(_))
    }

    /// The signature of `message`, hashed with SHA-256.
    pub(crate) fn sign(&self, message: &[u8]) -> Result<Vec<u8>> {
        let failed = |_| Error::Refused("The key could not sign.");
        Ok(match &self.key {
            Key::Rsa(key) => key.try_sign(message).map_err(failed)?.to_vec(),
            Key::P256(key) => {
                let signature: p256::ecdsa::DerSignature = key.try_sign(message).map_err(failed)?;
                signature
                    .to_der()
                    .map_err(|_| Error::Refused("The key could not sign."))?
            }
        })
    }
}
