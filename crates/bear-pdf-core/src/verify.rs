//! Checks the signatures of a file: whether what was signed is still as it was. Whether the
//! signer's certificate is to be trusted is not judged.

use cms::cert::CertificateChoices;
use cms::content_info::ContentInfo;
use cms::signed_data::{SignedData, SignerInfo};
use der::asn1::ObjectIdentifier;
use der::{Decode, Encode};
use lopdf::{Dictionary, Document, Object};
use rsa::pkcs1v15;
use rsa::pkcs8::DecodePublicKey;
use rsa::signature::Verifier;
use sha2::{Digest, Sha256, Sha384, Sha512};
use x509_cert::Certificate;

use crate::certificate::common_name;
use crate::cms_build::MESSAGE_DIGEST;
use crate::pdf::resolve;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum State {
    /// The signed bytes are as they were, and nothing follows them.
    Intact,
    /// The signed bytes are as they were, but more was added to the file afterwards.
    AddedTo,
    /// The signed bytes are not those that were signed.
    Broken,
    /// This kind of signature cannot be checked here.
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Signature {
    pub signer: String,
    pub when: String,
    pub state: State,
}

/// The first DER value of `bytes`, without the padding after it.
fn trimmed(bytes: &[u8]) -> Option<&[u8]> {
    let first = *bytes.get(1)? as usize;
    let total = if first < 0x80 {
        first + 2
    } else {
        let count = first & 0x7f;
        let length = bytes.get(2..2 + count)?;
        let length = length.iter().fold(0usize, |n, &b| (n << 8) | b as usize);
        length.checked_add(2 + count)?
    };
    bytes.get(..total)
}

fn digest(oid: ObjectIdentifier, data: &[u8]) -> Option<Vec<u8>> {
    Some(match oid.to_string().as_str() {
        "2.16.840.1.101.3.4.2.1" => Sha256::digest(data).to_vec(),
        "2.16.840.1.101.3.4.2.2" => Sha384::digest(data).to_vec(),
        "2.16.840.1.101.3.4.2.3" => Sha512::digest(data).to_vec(),
        _ => return None,
    })
}

/// Whether `signature` over `message` was made with the certificate's key.
fn made_by(certificate: &Certificate, signer: &SignerInfo, message: &[u8]) -> Option<bool> {
    let key = certificate.tbs_certificate().subject_public_key_info();
    let key = key.to_der().ok()?;
    let signature = signer.signature.as_bytes();
    let hash = signer.digest_alg.oid.to_string();
    if let Ok(key) = rsa::PublicKey::from_public_key_der(&key) {
        let signature = pkcs1v15::Signature::try_from(signature).ok()?;
        return Some(match hash.as_str() {
            "2.16.840.1.101.3.4.2.1" => pkcs1v15::VerifyingKey::<Sha256>::new(key)
                .verify(message, &signature)
                .is_ok(),
            "2.16.840.1.101.3.4.2.2" => pkcs1v15::VerifyingKey::<Sha384>::new(key)
                .verify(message, &signature)
                .is_ok(),
            "2.16.840.1.101.3.4.2.3" => pkcs1v15::VerifyingKey::<Sha512>::new(key)
                .verify(message, &signature)
                .is_ok(),
            _ => return None,
        });
    }
    let key = p256::ecdsa::VerifyingKey::from_public_key_der(&key).ok()?;
    let signature = p256::ecdsa::DerSignature::try_from(signature).ok()?;
    (hash == "2.16.840.1.101.3.4.2.1").then(|| key.verify(message, &signature).is_ok())
}

/// The signer's name, and whether the signature holds over `content`.
fn check(container: &[u8], content: &[u8]) -> Option<(String, bool)> {
    let info = ContentInfo::from_der(trimmed(container)?).ok()?;
    let data: SignedData = info.content.decode_as().ok()?;
    let signer = data.signer_infos.0.iter().next()?;
    let certificates = data.certificates.as_ref()?;
    let attributes = signer.signed_attrs.as_ref()?;
    let claimed = attributes.iter().find(|a| a.oid == MESSAGE_DIGEST)?;
    let claimed = claimed.values.iter().next()?.value();
    let same = digest(signer.digest_alg.oid, content)? == claimed;
    let message = attributes.to_der().ok()?;
    let mut name = None;
    for choice in certificates.0.iter() {
        let CertificateChoices::Certificate(certificate) = choice else {
            continue;
        };
        if made_by(certificate, signer, &message)? {
            return Some((common_name(certificate), same));
        }
        name.get_or_insert_with(|| common_name(certificate));
    }
    Some((name?, false))
}

/// Whether the unsigned gap holds the signature and nothing else. Anything more in it could
/// be changed after signing without the signature noticing.
fn only_signature(gap: &[u8], signature: &[u8]) -> bool {
    let Some(hex) = gap.strip_prefix(b"<").and_then(|g| g.strip_suffix(b">")) else {
        return false;
    };
    let digits: Option<Vec<u8>> = hex
        .iter()
        .filter(|b| !b.is_ascii_whitespace())
        .map(|&b| char::from(b).to_digit(16).map(|d| d as u8))
        .collect();
    let Some(digits) = digits else {
        return false;
    };
    let bytes = digits.chunks(2).map(|c| c[0] << 4 | c.get(1).unwrap_or(&0));
    bytes.eq(signature.iter().copied())
}

/// The bytes a signature covers, and whether they reach the end of the file. None if the
/// signed parts do not surround the signature itself.
fn covered(doc: &Document, sig: &Dictionary, file: &[u8]) -> Option<(Vec<u8>, bool)> {
    let range: Vec<usize> = resolve(doc, sig.get(b"ByteRange").ok()?)
        .as_array()
        .ok()?
        .iter()
        .filter_map(|o| usize::try_from(o.as_i64().ok()?).ok())
        .collect();
    let [a, b, c, d]: [usize; 4] = range.try_into().ok()?;
    let end = c.checked_add(d)?;
    let signature = sig.get(b"Contents").and_then(Object::as_str).ok()?;
    if a != 0 || !only_signature(file.get(b..c)?, signature) {
        return None;
    }
    let mut out = file.get(..b)?.to_vec();
    out.extend_from_slice(file.get(c..end)?);
    let rest = file.get(end..)?;
    Some((out, rest.iter().all(u8::is_ascii_whitespace)))
}

fn read(doc: &Document, sig: &Dictionary, file: &[u8]) -> Signature {
    let text = |key: &[u8]| {
        let value = sig.get(key).ok();
        value
            .and_then(|o| lopdf::decode_text_string(o).ok())
            .unwrap_or_default()
    };
    let signed = covered(doc, sig, file);
    let misplaced = signed.is_none();
    let checked = signed.and_then(|(content, whole)| {
        let container = sig.get(b"Contents").and_then(Object::as_str).ok()?;
        let (signer, holds) = check(container, &content)?;
        Some((signer, holds, whole))
    });
    let (signer, state) = match checked {
        Some((signer, false, _)) => (signer, State::Broken),
        Some((signer, true, true)) => (signer, State::Intact),
        Some((signer, true, false)) => (signer, State::AddedTo),
        None if misplaced => (text(b"Name"), State::Broken),
        None => (text(b"Name"), State::Unknown),
    };
    Signature {
        signer,
        when: text(b"M"),
        state,
    }
}

/// Every signature of the file, in no particular order.
pub fn signatures(doc: &Document, file: &[u8]) -> Vec<Signature> {
    doc.objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .filter(|d| d.has(b"ByteRange") && d.has(b"Contents"))
        .map(|sig| read(doc, sig, file))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::only_signature;

    #[test]
    fn the_unsigned_gap_may_hold_the_signature_only() {
        assert!(only_signature(b"<0aFF>", &[0x0a, 0xff]));
        for gap in [
            &b"<0aFF> 9 0 obj"[..],
            b"<0aFF00>",
            b"<0a>",
            b"0aFF",
            b"<0aFF><>",
        ] {
            assert!(!only_signature(gap, &[0x0a, 0xff]), "{gap:?}");
        }
    }
}
