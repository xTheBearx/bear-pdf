//! Checks the signatures of a file: whether what was signed is still as it was, who signed
//! it, and whether that certificate leads to an authority the computer trusts.

use cms::cert::CertificateChoices;
use cms::content_info::ContentInfo;
use cms::signed_data::{SignedData, SignerInfo};
use der::asn1::ObjectIdentifier;
use der::{Decode, Encode};
use lopdf::{Dictionary, Document, Object};
use x509_cert::Certificate;

use crate::certificate::common_name;
use crate::cms_build::MESSAGE_DIGEST;
use crate::pdf::resolve;
use crate::timestamp::{self, TimeStamp};
use crate::trust::{self, Hash, Purpose, Trust};

const TIME_STAMP: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.16.2.14");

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
    /// Whether the signer is to be believed; none where the signature cannot be checked.
    pub trust: Option<Trust>,
    pub stamp: Option<TimeStamp>,
    /// The signer's public key, as the certificate holds it; empty if it is not known.
    pub key: Vec<u8>,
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

/// What a signature's container shows of who signed and when.
struct Checked {
    signer: String,
    holds: bool,
    trust: Trust,
    stamp: Option<TimeStamp>,
    key: Vec<u8>,
}

/// The time stamp on a signature, if it has one that holds.
fn stamp_of(signer: &SignerInfo, roots: &[Certificate]) -> Option<TimeStamp> {
    let attributes = signer.unsigned_attrs.as_ref()?;
    let token = attributes.iter().find(|a| a.oid == TIME_STAMP)?;
    let token = token.values.iter().next()?.to_der().ok()?;
    timestamp::read(&token, signer.signature.as_bytes(), roots)
}

/// Who signed `content`, whether the signature holds over it, and how far to believe it.
fn check(container: &[u8], content: &[u8], roots: &[Certificate]) -> Option<Checked> {
    let info = ContentInfo::from_der(trimmed(container)?).ok()?;
    let data: SignedData = info.content.decode_as().ok()?;
    let signer = data.signer_infos.0.iter().next()?;
    let attributes = signer.signed_attrs.as_ref()?;
    let claimed = attributes.iter().find(|a| a.oid == MESSAGE_DIGEST)?;
    let claimed = claimed.values.iter().next()?.value();
    let hash = Hash::named(signer.digest_alg.oid)?;
    let same = hash.of(content) == claimed;
    let message = attributes.to_der().ok()?;
    let all: Vec<Certificate> = data
        .certificates
        .as_ref()?
        .0
        .iter()
        .filter_map(|choice| match choice {
            CertificateChoices::Certificate(certificate) => Some(certificate.clone()),
            _ => None,
        })
        .collect();
    let signature = signer.signature.as_bytes();
    let mut checked = false;
    let made = all.iter().find(|c| {
        let answer = trust::made_by(c, hash, &message, signature);
        checked |= answer.is_some();
        answer == Some(true)
    });
    let Some(certificate) = made else {
        return all.first().filter(|_| checked).map(|c| Checked {
            signer: common_name(c),
            holds: false,
            trust: Trust::Untrusted("The signature does not hold"),
            stamp: None,
            key: Vec::new(),
        });
    };
    let stamp = stamp_of(signer, roots);
    // A trusted stamp says when it was signed; without one, it must hold today.
    let at = stamp.as_ref().filter(|s| s.trust == Trust::Trusted);
    let at = at.map_or_else(trust::now, |s| s.seconds);
    Some(Checked {
        signer: common_name(certificate),
        holds: same,
        trust: trust::judge(certificate, &all, roots, at, Purpose::Document),
        stamp,
        key: public_key(certificate),
    })
}

fn public_key(certificate: &Certificate) -> Vec<u8> {
    let key = certificate.tbs_certificate().subject_public_key_info();
    key.to_der().unwrap_or_default()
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

fn read(doc: &Document, sig: &Dictionary, file: &[u8], roots: &[Certificate]) -> Signature {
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
        Some((check(container, &content, roots)?, whole))
    });
    let (signer, state, trust, stamp, key) = match checked {
        Some((found, whole)) => {
            let state = match (found.holds, whole) {
                (false, _) => State::Broken,
                (true, true) => State::Intact,
                (true, false) => State::AddedTo,
            };
            (
                found.signer,
                state,
                Some(found.trust),
                found.stamp,
                found.key,
            )
        }
        None if misplaced => (text(b"Name"), State::Broken, None, None, Vec::new()),
        None => (text(b"Name"), State::Unknown, None, None, Vec::new()),
    };
    Signature {
        signer,
        when: text(b"M"),
        state,
        // A broken signature vouches for nothing, whoever's certificate it carries.
        trust: trust.filter(|_| state != State::Broken),
        stamp: stamp.filter(|_| state != State::Broken),
        key: if state == State::Broken {
            Vec::new()
        } else {
            key
        },
    }
}

/// Every signature of the file, in no particular order.
pub fn signatures(doc: &Document, file: &[u8]) -> Vec<Signature> {
    let mut held = signed(doc).peekable();
    if held.peek().is_none() {
        return Vec::new();
    }
    let roots = trust::system_roots();
    held.map(|sig| read(doc, sig, file, roots)).collect()
}

/// As [`signatures`], trusting `roots` in place of the computer's own authorities.
pub fn signatures_trusting(doc: &Document, file: &[u8], roots: &[Certificate]) -> Vec<Signature> {
    signed(doc).map(|sig| read(doc, sig, file, roots)).collect()
}

fn signed(doc: &Document) -> impl Iterator<Item = &Dictionary> {
    doc.objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .filter(|d| d.has(b"ByteRange") && d.has(b"Contents"))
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
