//! A signing certificate with the means to sign with its private key. The key is read from a
//! `.p12` or `.pfx` file, or stays with whoever holds it (the system, a card, an agent), who
//! is asked to sign.

use std::sync::Arc;

use der::{Decode, Encode};
use p12_keystore::{KeyStore, Pkcs12ImportPolicy};
use rsa::pkcs1v15;
use rsa::pkcs8::{DecodePrivateKey, DecodePublicKey};
use rsa::signature::{SignatureEncoding, Signer};
use sha2::Sha256;
use x509_cert::Certificate;

use crate::trust::{self, Hash};
use crate::{Error, Result};

/// The kind of a key, which fixes how it signs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Algorithm {
    /// PKCS #1 v1.5 over SHA-256.
    Rsa,
    /// ECDSA over SHA-256.
    P256,
    /// ECDSA over SHA-384.
    P384,
    Ed25519,
}

impl Algorithm {
    /// What the signed data is hashed with.
    pub fn hash(self) -> Hash {
        match self {
            Algorithm::Rsa | Algorithm::P256 => Hash::Sha256,
            Algorithm::P384 => Hash::Sha384,
            // RFC 8419 fixes this for Ed25519.
            Algorithm::Ed25519 => Hash::Sha512,
        }
    }

    /// The kind of the certificate's key, if it is one that can sign here.
    pub fn of(certificate: &Certificate) -> Option<Self> {
        let key = certificate.tbs_certificate().subject_public_key_info();
        let key = key.to_der().ok()?;
        if rsa::PublicKey::from_public_key_der(&key).is_ok() {
            Some(Algorithm::Rsa)
        } else if p256::ecdsa::VerifyingKey::from_public_key_der(&key).is_ok() {
            Some(Algorithm::P256)
        } else if p384::ecdsa::VerifyingKey::from_public_key_der(&key).is_ok() {
            Some(Algorithm::P384)
        } else {
            trust::ed25519_key(&key).map(|_| Algorithm::Ed25519)
        }
    }
}

/// Signs a message, hashing it as the key's algorithm does. The signature is in the form a
/// certificate holds: RSA as it is, ECDSA as DER, Ed25519 as its 64 bytes.
pub type Sign = dyn Fn(&[u8]) -> std::result::Result<Vec<u8>, String> + Send + Sync;

#[derive(Clone)]
pub struct Identity {
    algorithm: Algorithm,
    /// The signer's certificate first, then those above it.
    pub(crate) chain: Vec<Certificate>,
    sign: Arc<Sign>,
}

impl std::fmt::Debug for Identity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Identity({})", self.name())
    }
}

/// The name a certificate was made out to.
pub fn common_name(certificate: &Certificate) -> String {
    let subject = certificate.tbs_certificate().subject().to_string();
    subject
        .split(',')
        .find_map(|part| part.strip_prefix("CN="))
        .unwrap_or(&subject)
        .to_string()
}

/// The signer of a key read from a file.
fn from_key(der: &[u8]) -> Result<Arc<Sign>> {
    let failed = |_| "the key could not sign".to_string();
    if let Ok(key) = rsa::PrivateKey::from_pkcs8_der(der) {
        let key = pkcs1v15::SigningKey::<Sha256>::new(key);
        return Ok(Arc::new(move |m: &[u8]| {
            Ok(key.try_sign(m).map_err(failed)?.to_vec())
        }));
    }
    if let Ok(key) = p256::ecdsa::SigningKey::from_pkcs8_der(der) {
        return Ok(Arc::new(move |m: &[u8]| {
            let signature: p256::ecdsa::DerSignature = key.try_sign(m).map_err(failed)?;
            Ok(signature.to_bytes().to_vec())
        }));
    }
    if let Ok(key) = p384::ecdsa::SigningKey::from_pkcs8_der(der) {
        return Ok(Arc::new(move |m: &[u8]| {
            let signature: p384::ecdsa::DerSignature = key.try_sign(m).map_err(failed)?;
            Ok(signature.to_bytes().to_vec())
        }));
    }
    Err(Error::Refused(
        "Only RSA, P-256 and P-384 keys can sign from a file.",
    ))
}

impl Identity {
    /// An identity whose key is held elsewhere. `chain` is the DER of the signer's
    /// certificate and of those above it.
    pub fn held(chain: &[Vec<u8>], sign: Arc<Sign>) -> Result<Self> {
        let chain = chain
            .iter()
            .map(|c| Certificate::from_der(c))
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(|_| Error::Refused("The certificate cannot be read."))?;
        let first = chain.first();
        let algorithm = first.and_then(Algorithm::of).ok_or(Error::Refused(
            "Only RSA, P-256, P-384 and Ed25519 keys can sign here.",
        ))?;
        Ok(Self {
            algorithm,
            chain,
            sign,
        })
    }

    pub fn open(file: &[u8], password: &str) -> Result<Self> {
        let store = KeyStore::from_pkcs12(file, password, Pkcs12ImportPolicy::Relaxed)
            .map_err(|_| Error::Refused("The certificate file or its password is wrong."))?;
        let (_, found) = store.private_key_chain().ok_or(Error::Refused(
            "This file holds no private key to sign with.",
        ))?;
        let sign = from_key(found.key().as_der())?;
        let chain: Vec<Vec<u8>> = found.certs().iter().map(|c| c.as_der().to_vec()).collect();
        Self::held(&chain, sign)
    }

    pub fn name(&self) -> String {
        common_name(&self.chain[0])
    }

    pub fn algorithm(&self) -> Algorithm {
        self.algorithm
    }

    /// The signature of `message`, checked against the certificate before it is used.
    pub(crate) fn sign(&self, message: &[u8]) -> Result<Vec<u8>> {
        let signature = (self.sign)(message).map_err(Error::Key)?;
        let hash = self.algorithm.hash();
        let holds = trust::made_by(&self.chain[0], hash, message, &signature);
        if holds != Some(true) {
            return Err(Error::Key(
                "its signature does not match the certificate".into(),
            ));
        }
        Ok(signature)
    }
}

/// What is shown of a certificate when choosing one to sign with.
#[derive(Debug, Clone)]
pub struct Described {
    pub name: String,
    pub issuer: String,
    /// The last day it holds, as `YYYY-MM-DD`.
    pub until: String,
}

/// The certificate's description, if it can sign a document today.
pub fn describe(der: &[u8]) -> Option<Described> {
    let certificate = Certificate::from_der(der).ok()?;
    let fit = trust::fit_for(&certificate, trust::Purpose::Document);
    if Algorithm::of(&certificate).is_none() || !fit || !trust::current(&certificate, trust::now())
    {
        return None;
    }
    let tbs = certificate.tbs_certificate();
    let ends = tbs.validity().not_after.to_date_time();
    let issuer = tbs.issuer().to_string();
    let issuer = issuer.split(',').find_map(|p| p.strip_prefix("CN="));
    Some(Described {
        name: common_name(&certificate),
        issuer: issuer.unwrap_or("an unnamed authority").to_string(),
        until: format!("{}-{:02}-{:02}", ends.year(), ends.month(), ends.day()),
    })
}

/// The signer's certificate followed by those above it that are found in `pool`.
pub fn chain(signer: &[u8], pool: &[Vec<u8>]) -> Vec<Vec<u8>> {
    let mut chain = vec![signer.to_vec()];
    let parsed: Vec<(Certificate, &Vec<u8>)> = pool
        .iter()
        .filter_map(|der| Some((Certificate::from_der(der).ok()?, der)))
        .collect();
    let mut last = Certificate::from_der(signer).ok();
    while let Some(certificate) = last.take().filter(|_| chain.len() < 6) {
        let above = parsed
            .iter()
            .find(|(c, der)| !chain.contains(der) && trust::issued(c, &certificate));
        if let Some((certificate, der)) = above {
            chain.push((*der).clone());
            last = Some(certificate.clone());
        }
    }
    chain
}
