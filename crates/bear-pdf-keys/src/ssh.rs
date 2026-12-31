//! SSH keys: what a public key is, the agent that signs with them, key files, and the
//! certificate that lets a signature by one be read by PDF programs.

use std::io::{Read, Write};
use std::sync::Arc;

use bear_pdf_core::certificate::{Identity, Sign};
use sha2::{Digest, Sha256, Sha384, Sha512};
use ssh_key::PrivateKey;
use ssh_key::private::KeypairData;

use crate::der;

/// The head of a length-counted field and what follows it.
fn field(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let length = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    let rest = &bytes[4..];
    Some((rest.get(..length)?, rest.get(length..)?))
}

fn put(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend((bytes.len() as u32).to_be_bytes());
    out.extend_from_slice(bytes);
}

/// The kinds of SSH key that can sign a document. Keys on security keys (`sk-`) sign only
/// for SSH itself, so they are not among them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Rsa,
    P256,
    P384,
    Ed25519,
}

impl Kind {
    pub fn words(self) -> &'static str {
        match self {
            Kind::Rsa => "RSA",
            Kind::P256 => "ECDSA P-256",
            Kind::P384 => "ECDSA P-384",
            Kind::Ed25519 => "Ed25519",
        }
    }
}

/// The kind of a public key in SSH's wire form, and the same key as a certificate holds it.
pub fn public(blob: &[u8]) -> Option<(Kind, Vec<u8>)> {
    let (name, rest) = field(blob)?;
    let ec = |curve: &str| -> Option<Vec<u8>> {
        let (_, rest) = field(rest)?;
        let (point, _) = field(rest)?;
        let algorithm = der::sequence(&[&der::oid("1.2.840.10045.2.1"), &der::oid(curve)]);
        Some(der::sequence(&[&algorithm, &der::bits(point)]))
    };
    Some(match name {
        b"ssh-ed25519" => {
            let (key, _) = field(rest)?;
            let algorithm = der::sequence(&[&der::oid("1.3.101.112")]);
            (Kind::Ed25519, der::sequence(&[&algorithm, &der::bits(key)]))
        }
        b"ssh-rsa" => {
            let (e, rest) = field(rest)?;
            let (n, _) = field(rest)?;
            let algorithm =
                der::sequence(&[&der::oid("1.2.840.113549.1.1.1"), &der::value(0x05, &[])]);
            let key = der::sequence(&[&der::number(n), &der::number(e)]);
            (Kind::Rsa, der::sequence(&[&algorithm, &der::bits(&key)]))
        }
        b"ecdsa-sha2-nistp256" => (Kind::P256, ec("1.2.840.10045.3.1.7")?),
        b"ecdsa-sha2-nistp384" => (Kind::P384, ec("1.3.132.0.34")?),
        _ => return None,
    })
}

/// A public key written as in an `.pub` file, in wire form.
pub fn from_text(text: &str) -> Option<Vec<u8>> {
    let key = ssh_key::PublicKey::from_openssh(text.trim()).ok()?;
    key.to_bytes().ok()
}

trait Line: Read + Write {}
impl<T: Read + Write> Line for T {}

#[cfg(unix)]
fn agent() -> std::io::Result<Box<dyn Line>> {
    let path = std::env::var_os("SSH_AUTH_SOCK").ok_or(std::io::ErrorKind::NotFound)?;
    Ok(Box::new(std::os::unix::net::UnixStream::connect(path)?))
}

/// The agent Windows brings with it listens on a named pipe.
#[cfg(windows)]
fn agent() -> std::io::Result<Box<dyn Line>> {
    let path = std::env::var("SSH_AUTH_SOCK");
    let path = path.unwrap_or_else(|_| r"\\.\pipe\openssh-ssh-agent".to_string());
    let pipe = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?;
    Ok(Box::new(pipe))
}

/// Sends one request to the agent and gives back its answer.
fn ask(request: &[u8]) -> Result<Vec<u8>, String> {
    let failed = |_| "the SSH agent did not answer".to_string();
    let mut line = agent().map_err(|_| "no SSH agent is running".to_string())?;
    let mut message = Vec::new();
    put(&mut message, request);
    line.write_all(&message).map_err(failed)?;
    let mut length = [0u8; 4];
    line.read_exact(&mut length).map_err(failed)?;
    let length = u32::from_be_bytes(length) as usize;
    if length > 1024 * 1024 {
        return Err("the SSH agent's answer was too long".to_string());
    }
    let mut answer = vec![0; length];
    line.read_exact(&mut answer).map_err(failed)?;
    Ok(answer)
}

/// The keys the agent holds, each with its comment.
pub fn held() -> Result<Vec<(Vec<u8>, String)>, String> {
    let answer = ask(&[11])?;
    let count = answer.get(1..5).filter(|_| answer.first() == Some(&12));
    let count = count.ok_or("the SSH agent would not list its keys")?;
    let count = u32::from_be_bytes(count.try_into().unwrap_or_default());
    let mut rest = &answer[5..];
    let mut keys = Vec::new();
    for _ in 0..count.min(256) {
        let Some((blob, after)) = field(rest) else {
            break;
        };
        let Some((comment, after)) = field(after) else {
            break;
        };
        keys.push((blob.to_vec(), String::from_utf8_lossy(comment).into_owned()));
        rest = after;
    }
    Ok(keys)
}

/// The agent's signature of `message`, in the form a certificate holds.
fn by_agent(blob: &[u8], kind: Kind, message: &[u8]) -> Result<Vec<u8>, String> {
    let mut request = vec![13];
    put(&mut request, blob);
    put(&mut request, message);
    // For RSA this asks for SHA-256.
    let flags: u32 = if kind == Kind::Rsa { 2 } else { 0 };
    request.extend(flags.to_be_bytes());
    let answer = ask(&request)?;
    let refused = || "the SSH agent would not sign".to_string();
    let signed = answer.get(1..).filter(|_| answer.first() == Some(&14));
    let (signature, _) = signed.and_then(field).ok_or_else(refused)?;
    let (_, rest) = field(signature).ok_or_else(refused)?;
    let (body, _) = field(rest).ok_or_else(refused)?;
    match kind {
        Kind::Rsa | Kind::Ed25519 => Ok(body.to_vec()),
        Kind::P256 | Kind::P384 => {
            let (r, rest) = field(body).ok_or_else(refused)?;
            let (s, _) = field(rest).ok_or_else(refused)?;
            Ok(der::ecdsa(r, s))
        }
    }
}

/// A signer that asks the agent.
pub fn agent_signer(blob: Vec<u8>, kind: Kind) -> Arc<Sign> {
    Arc::new(move |message: &[u8]| by_agent(&blob, kind, message))
}

fn rsa_signer(key: &ssh_key::private::RsaKeypair) -> Option<Arc<Sign>> {
    use rsa::signature::{SignatureEncoding, Signer};
    let whole = |m: &ssh_key::Mpint| {
        let bytes = m.as_positive_bytes()?;
        Some(rsa::BoxedUint::from_be_slice_vartime(bytes))
    };
    let key = rsa::PrivateKey::from_components(
        whole(&key.public.n)?,
        whole(&key.public.e)?,
        whole(&key.private.d)?,
        vec![whole(&key.private.p)?, whole(&key.private.q)?],
    )
    .ok()?;
    let key = rsa::pkcs1v15::SigningKey::<Sha256>::new(key);
    Some(Arc::new(move |m: &[u8]| {
        let signature = key.try_sign(m).map_err(|_| "the key could not sign")?;
        Ok(signature.to_vec())
    }))
}

fn file_signer(key: &KeypairData) -> Option<Arc<Sign>> {
    use p256::ecdsa::signature::hazmat::PrehashSigner;
    let failed = |_| "the key could not sign".to_string();
    Some(match key {
        KeypairData::Ed25519(pair) => {
            let key = ed25519_dalek::SigningKey::from_bytes(&pair.private.to_bytes());
            Arc::new(move |m: &[u8]| {
                use ed25519_dalek::Signer;
                Ok(key.sign(m).to_bytes().to_vec())
            })
        }
        KeypairData::Rsa(pair) => rsa_signer(pair)?,
        KeypairData::Ecdsa(ssh_key::private::EcdsaKeypair::NistP256 { private, .. }) => {
            let key = p256::ecdsa::SigningKey::from_slice(private.as_slice()).ok()?;
            Arc::new(move |m: &[u8]| {
                let signature: p256::ecdsa::Signature =
                    key.sign_prehash(&Sha256::digest(m)).map_err(failed)?;
                Ok(signature.to_der().to_bytes().to_vec())
            })
        }
        KeypairData::Ecdsa(ssh_key::private::EcdsaKeypair::NistP384 { private, .. }) => {
            let key = p384::ecdsa::SigningKey::from_slice(private.as_slice()).ok()?;
            Arc::new(move |m: &[u8]| {
                let signature: p384::ecdsa::Signature =
                    key.sign_prehash(&Sha384::digest(m)).map_err(failed)?;
                Ok(signature.to_der().to_bytes().to_vec())
            })
        }
        _ => return None,
    })
}

/// A signer from a private key file, opened with its passphrase.
pub fn key_file_signer(text: &str, passphrase: &str) -> Result<Arc<Sign>, String> {
    let mut key = PrivateKey::from_openssh(text)
        .map_err(|_| "the key file is not one OpenSSH wrote".to_string())?;
    if key.is_encrypted() {
        key = key
            .decrypt(passphrase)
            .map_err(|_| "the passphrase is wrong".to_string())?;
    }
    file_signer(key.key_data()).ok_or_else(|| "this kind of key cannot sign".to_string())
}

/// A certificate the key signs for itself, naming its owner. It says the same every time, so
/// a key has one certificate however often it is made. Nobody vouches for it: a reader
/// trusts it only by knowing the key.
pub(crate) fn certificate(
    kind: Kind,
    key: &[u8],
    name: &str,
    email: &str,
    sign: &Sign,
) -> Result<Vec<u8>, String> {
    let algorithm = match kind {
        Kind::Rsa => der::sequence(&[&der::oid("1.2.840.113549.1.1.11"), &der::value(0x05, &[])]),
        Kind::P256 => der::sequence(&[&der::oid("1.2.840.10045.4.3.2")]),
        Kind::P384 => der::sequence(&[&der::oid("1.2.840.10045.4.3.3")]),
        Kind::Ed25519 => der::sequence(&[&der::oid("1.3.101.112")]),
    };
    let part = |oid: &str, tag: u8, text: &str| {
        let pair = der::sequence(&[&der::oid(oid), &der::value(tag, text.as_bytes())]);
        der::value(der::SET, &pair)
    };
    let mut names = part("2.5.4.3", der::UTF8, name);
    if email.is_ascii() && !email.is_empty() {
        names.extend(part("1.2.840.113549.1.9.1", der::IA5, email));
    }
    let names = der::value(der::SEQUENCE, &names);
    let time = |t: &str| der::value(der::UTC_TIME, t.as_bytes());
    let validity = der::sequence(&[&time("200101000000Z"), &time("491231235959Z")]);
    // Digital signature and non-repudiation.
    let usage = der::sequence(&[
        &der::oid("2.5.29.15"),
        &der::value(der::BOOLEAN, &[0xff]),
        &der::value(der::OCTETS, &[0x03, 2, 6, 0xc0]),
    ]);
    let extensions = der::value(0xa3, &der::sequence(&[&usage]));
    let serial = Sha256::new()
        .chain_update(key)
        .chain_update(name)
        .finalize();
    let version = der::value(0xa0, &der::number(&[2]));
    let body = der::sequence(&[
        &version,
        &der::number(&serial[..16]),
        &algorithm,
        &names,
        &validity,
        &names,
        key,
        &extensions,
    ]);
    let signature = sign(&body)?;
    Ok(der::sequence(&[&body, &algorithm, &der::bits(&signature)]))
}

/// An identity for the SSH key `blob`, which `sign` signs with.
pub fn identity(blob: &[u8], name: &str, email: &str, sign: Arc<Sign>) -> Result<Identity, String> {
    let (kind, key) = public(blob).ok_or("this kind of SSH key cannot sign a document")?;
    let certificate = certificate(kind, &key, name, email, sign.as_ref())?;
    Identity::held(&[certificate], sign).map_err(|e| e.to_string())
}

/// `data`'s SHA-256, written the way SSH writes a key's fingerprint.
pub fn fingerprint(blob: &[u8]) -> String {
    let key = ssh_key::PublicKey::from_bytes(blob);
    key.map(|k| k.fingerprint(ssh_key::HashAlg::Sha256).to_string())
        .unwrap_or_else(|_| format!("{:x?}", &Sha512::digest(blob)[..8]))
}
