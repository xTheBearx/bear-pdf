//! Whether a signer's certificate leads to an authority this computer trusts. Whether a
//! certificate has since been withdrawn is not asked: that would need the network.

use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use der::asn1::ObjectIdentifier;
use der::{Decode, Encode};
use rsa::pkcs1v15;
use rsa::pkcs8::DecodePublicKey;
use rsa::signature::Verifier;
use rsa::signature::hazmat::PrehashVerifier;
use sha2::{Digest, Sha256, Sha384, Sha512};
use x509_cert::Certificate;
use x509_cert::ext::pkix::constraints::name::NameConstraints;
use x509_cert::ext::pkix::{BasicConstraints, ExtendedKeyUsage, KeyUsage};

/// How many certificates may stand between a signer and a trusted authority.
const DEPTH: usize = 8;
/// The uses of a certificate that signing a document may go with.
const DOCUMENT: [&str; 5] = [
    "2.5.29.37.0",
    "1.3.6.1.5.5.7.3.4",
    "1.3.6.1.5.5.7.3.36",
    "1.2.840.113583.1.1.5",
    "1.3.6.1.4.1.311.10.3.12",
];
const TIME_STAMPING: [&str; 1] = ["1.3.6.1.5.5.7.3.8"];
/// The extensions that are understood well enough to go on when a certificate insists.
const UNDERSTOOD: [&str; 7] = [
    "2.5.29.15",
    "2.5.29.17",
    "2.5.29.19",
    "2.5.29.32",
    "2.5.29.36",
    "2.5.29.37",
    "2.5.29.54",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hash {
    Sha256,
    Sha384,
    Sha512,
}

impl Hash {
    pub fn named(oid: ObjectIdentifier) -> Option<Self> {
        match oid.to_string().as_str() {
            "2.16.840.1.101.3.4.2.1" => Some(Hash::Sha256),
            "2.16.840.1.101.3.4.2.2" => Some(Hash::Sha384),
            "2.16.840.1.101.3.4.2.3" => Some(Hash::Sha512),
            _ => None,
        }
    }

    pub fn of(self, data: &[u8]) -> Vec<u8> {
        match self {
            Hash::Sha256 => Sha256::digest(data).to_vec(),
            Hash::Sha384 => Sha384::digest(data).to_vec(),
            Hash::Sha512 => Sha512::digest(data).to_vec(),
        }
    }
}

fn by_rsa(key: rsa::PublicKey, hash: Hash, message: &[u8], signature: &[u8]) -> Option<bool> {
    let signature = pkcs1v15::Signature::try_from(signature).ok()?;
    Some(match hash {
        Hash::Sha256 => pkcs1v15::VerifyingKey::<Sha256>::new(key)
            .verify(message, &signature)
            .is_ok(),
        Hash::Sha384 => pkcs1v15::VerifyingKey::<Sha384>::new(key)
            .verify(message, &signature)
            .is_ok(),
        Hash::Sha512 => pkcs1v15::VerifyingKey::<Sha512>::new(key)
            .verify(message, &signature)
            .is_ok(),
    })
}

/// The Ed25519 key in a public key's DER, if that is what it holds.
pub(crate) fn ed25519_key(der: &[u8]) -> Option<ed25519_dalek::VerifyingKey> {
    // The form is fixed: this head, then the 32 bytes of the key.
    const HEAD: [u8; 12] = [0x30, 42, 0x30, 5, 0x06, 3, 0x2b, 0x65, 0x70, 0x03, 33, 0];
    let key = der.strip_prefix(&HEAD)?.try_into().ok()?;
    ed25519_dalek::VerifyingKey::from_bytes(key).ok()
}

/// Whether `signature` over `message` was made with the certificate's key; none if that
/// kind of key or signature cannot be checked here.
pub fn made_by(
    certificate: &Certificate,
    hash: Hash,
    message: &[u8],
    signature: &[u8],
) -> Option<bool> {
    let key = certificate.tbs_certificate().subject_public_key_info();
    let key = key.to_der().ok()?;
    if let Some(key) = ed25519_key(&key) {
        // Ed25519 hashes the message itself.
        let signature = ed25519_dalek::Signature::from_slice(signature).ok()?;
        return Some(key.verify_strict(message, &signature).is_ok());
    }
    if let Ok(key) = rsa::PublicKey::from_public_key_der(&key) {
        return by_rsa(key, hash, message, signature);
    }
    let digest = hash.of(message);
    if let Ok(key) = p256::ecdsa::VerifyingKey::from_public_key_der(&key) {
        let signature = p256::ecdsa::DerSignature::try_from(signature).ok()?;
        return Some(key.verify_prehash(&digest, &signature).is_ok());
    }
    let key = p384::ecdsa::VerifyingKey::from_public_key_der(&key).ok()?;
    let signature = p384::ecdsa::DerSignature::try_from(signature).ok()?;
    Some(key.verify_prehash(&digest, &signature).is_ok())
}

/// The authorities the computer trusts.
pub fn system_roots() -> &'static [Certificate] {
    static ROOTS: OnceLock<Vec<Certificate>> = OnceLock::new();
    ROOTS.get_or_init(|| {
        let found = rustls_native_certs::load_native_certs().certs;
        found
            .iter()
            .filter_map(|c| Certificate::from_der(c).ok())
            .collect()
    })
}

pub fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map(|d| d.as_secs()).unwrap_or(0)
}

/// What a certificate is being trusted to do.
#[derive(Clone, Copy, PartialEq)]
pub enum Purpose {
    Document,
    TimeStamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trust {
    Trusted,
    /// Why not, in words for the person reading.
    Untrusted(&'static str),
}

pub(crate) fn current(certificate: &Certificate, at: u64) -> bool {
    let validity = certificate.tbs_certificate().validity();
    let from = validity.not_before.to_unix_duration().as_secs();
    let to = validity.not_after.to_unix_duration().as_secs();
    (from..=to).contains(&at)
}

/// Whether the certificate insists on nothing that is not looked at.
fn understood(certificate: &Certificate) -> bool {
    let tbs = certificate.tbs_certificate();
    let known = |id: ObjectIdentifier| UNDERSTOOD.contains(&id.to_string().as_str());
    let all = tbs.extensions();
    all.is_none_or(|all| all.iter().all(|e| !e.critical || known(e.extn_id)))
        && matches!(tbs.get_extension::<NameConstraints>(), Ok(None))
}

/// Whether the certificate was made out for this use.
pub(crate) fn fit_for(certificate: &Certificate, purpose: Purpose) -> bool {
    let tbs = certificate.tbs_certificate();
    let allowed: &[&str] = match purpose {
        Purpose::Document => &DOCUMENT,
        Purpose::TimeStamp => &TIME_STAMPING,
    };
    let uses = match tbs.get_extension::<ExtendedKeyUsage>() {
        Ok(Some((_, uses))) => uses
            .0
            .iter()
            .any(|u| allowed.contains(&u.to_string().as_str())),
        // Time stamping must be named; a document may be signed by a plain certificate.
        Ok(None) => purpose == Purpose::Document,
        Err(_) => false,
    };
    let signs = match tbs.get_extension::<KeyUsage>() {
        Ok(Some((_, k))) => k.digital_signature() || k.non_repudiation(),
        Ok(None) => true,
        Err(_) => false,
    };
    uses && signs
}

/// Whether `issuer` may sign certificates with `below` others between it and the signer.
fn may_issue(issuer: &Certificate, below: usize) -> bool {
    let tbs = issuer.tbs_certificate();
    let authority = matches!(
        tbs.get_extension::<BasicConstraints>(),
        Ok(Some((_, c))) if c.ca && c.path_len_constraint.is_none_or(|n| usize::from(n) >= below)
    );
    let signs = match tbs.get_extension::<KeyUsage>() {
        Ok(Some((_, k))) => k.key_cert_sign(),
        Ok(None) => true,
        Err(_) => false,
    };
    authority && signs
}

/// Whether `issuer` signed `certificate`.
pub(crate) fn issued(issuer: &Certificate, certificate: &Certificate) -> bool {
    let tbs = certificate.tbs_certificate();
    if issuer.tbs_certificate().subject() != tbs.issuer() {
        return false;
    }
    let hash = match certificate.signature_algorithm().oid.to_string().as_str() {
        "1.2.840.113549.1.1.11" | "1.2.840.10045.4.3.2" => Hash::Sha256,
        "1.2.840.113549.1.1.12" | "1.2.840.10045.4.3.3" => Hash::Sha384,
        "1.2.840.113549.1.1.13" | "1.2.840.10045.4.3.4" | "1.3.101.112" => Hash::Sha512,
        _ => return false,
    };
    let (Ok(message), Some(signature)) = (tbs.to_der(), certificate.signature().as_bytes()) else {
        return false;
    };
    made_by(issuer, hash, &message, signature) == Some(true)
}

/// Follows the certificate's issuers, through those sent with it, to a trusted one.
pub fn judge(
    signer: &Certificate,
    others: &[Certificate],
    roots: &[Certificate],
    at: u64,
    purpose: Purpose,
) -> Trust {
    use Trust::Untrusted;
    if !fit_for(signer, purpose) {
        return Untrusted("The certificate was not made out for this");
    }
    let mut certificate = signer;
    for below in 0..DEPTH {
        if !current(certificate, at) {
            return Untrusted("A certificate was out of date");
        }
        if !understood(certificate) {
            return Untrusted("The certificate has terms that cannot be judged here");
        }
        let anchored = |r: &Certificate| {
            r == certificate || (current(r, at) && may_issue(r, below) && issued(r, certificate))
        };
        if roots.iter().any(anchored) {
            return Trust::Trusted;
        }
        let next = others
            .iter()
            .find(|c| *c != certificate && may_issue(c, below) && issued(c, certificate));
        match next {
            Some(issuer) => certificate = issuer,
            None => break,
        }
    }
    Untrusted("This computer does not trust who issued the certificate")
}
