//! Time stamps (RFC 3161): a time server's signed word that a signature existed at a time.
//! Only a fingerprint of the signature is sent to it. The request is made by the caller.

use std::sync::Arc;

use cms::cert::CertificateChoices;
use cms::content_info::ContentInfo;
use cms::signed_data::SignedData;
use der::{Decode, Encode};
use x509_cert::Certificate;

use crate::certificate::common_name;
use crate::cms_build::{MESSAGE_DIGEST, SIGNED_DATA};
use crate::trust::{self, Hash, Purpose, Trust};
use crate::{Error, Result};

/// Sends a request to a time server and gives back its answer.
pub type Ask = dyn Fn(&[u8]) -> std::result::Result<Vec<u8>, String> + Send + Sync;

#[derive(Clone)]
pub struct Stamper(pub Arc<Ask>);

impl std::fmt::Debug for Stamper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Stamper")
    }
}

/// A time stamp that holds for the signature it is on.
#[derive(Debug, Clone)]
pub struct TimeStamp {
    /// The date and time in UTC, as words.
    pub when: String,
    pub(crate) seconds: u64,
    /// The time server's name.
    pub by: String,
    pub trust: Trust,
}

const SEQUENCE: u8 = 0x30;

fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    match content.len() {
        n if n < 128 => out.push(n as u8),
        n => {
            let bytes = n.to_be_bytes();
            let skip = bytes.iter().take_while(|&&b| b == 0).count();
            out.push(0x80 | (bytes.len() - skip) as u8);
            out.extend_from_slice(&bytes[skip..]);
        }
    }
    out.extend_from_slice(content);
    out
}

/// The first value of some DER, and what follows it.
struct Value<'a> {
    tag: u8,
    content: &'a [u8],
    whole: &'a [u8],
    rest: &'a [u8],
}

fn split(der: &[u8]) -> Option<Value<'_>> {
    let (&tag, after) = der.split_first()?;
    let (&first, after) = after.split_first()?;
    let (length, after) = if first < 0x80 {
        (usize::from(first), after)
    } else {
        let count = usize::from(first & 0x7f);
        let bytes = after.get(..count).filter(|_| count <= 4)?;
        let length = bytes.iter().fold(0usize, |n, &b| (n << 8) | usize::from(b));
        (length, after.get(count..)?)
    };
    let content = after.get(..length)?;
    let used = der.len() - after.len() + length;
    Some(Value {
        tag,
        content,
        whole: der.get(..used)?,
        rest: der.get(used..)?,
    })
}

/// The request for a stamp on `signature`, with a number that is not used twice.
fn request(signature: &[u8]) -> Vec<u8> {
    let sha256 = [0x06, 9, 0x60, 0x86, 0x48, 0x01, 0x65, 3, 4, 2, 1, 0x05, 0];
    let mut imprint = tlv(SEQUENCE, &sha256);
    imprint.extend(tlv(0x04, &Hash::Sha256.of(signature)));
    let mut nonce = [0u8; 8];
    rand::Rng::fill_bytes(&mut rand::rng(), &mut nonce);
    nonce[0] = nonce[0] & 0x3f | 0x40;
    let mut body = tlv(0x02, &[1]);
    body.extend(tlv(SEQUENCE, &imprint));
    body.extend(tlv(0x02, &nonce));
    body.extend(tlv(0x01, &[0xff]));
    tlv(SEQUENCE, &body)
}

/// The token in a server's answer, if it granted one.
fn token(answer: &[u8]) -> Option<&[u8]> {
    let status = split(split(answer)?.content)?;
    let code = split(status.content)?.content;
    if !matches!(code, [0] | [1]) {
        return None;
    }
    split(status.rest).map(|token| token.whole)
}

/// Asks for a stamp on `signature` and checks it before handing it on.
pub(crate) fn fetch(stamper: &Stamper, signature: &[u8]) -> Result<Vec<u8>> {
    let answer = (stamper.0)(&request(signature)).map_err(Error::TimeServer)?;
    let refused = || Error::TimeServer("its answer holds no usable stamp".to_string());
    let token = token(&answer).ok_or_else(refused)?;
    read(token, signature, &[]).ok_or_else(refused)?;
    Ok(token.to_vec())
}

/// `YYYYMMDDHHMMSS` with a `Z`, and perhaps parts of a second, as seconds and as words.
fn time(text: &[u8]) -> Option<(u64, String)> {
    let digits = std::str::from_utf8(text.get(..14)?).ok()?;
    if !digits.bytes().all(|b| b.is_ascii_digit()) || text.last() != Some(&b'Z') {
        return None;
    }
    let part = |from: usize, to: usize| digits[from..to].parse::<u16>().ok();
    let small = |from: usize| part(from, from + 2).and_then(|v| u8::try_from(v).ok());
    let at = der::DateTime::new(
        part(0, 4)?,
        small(4)?,
        small(6)?,
        small(8)?,
        small(10)?,
        small(12)?,
    )
    .ok()?;
    let words = format!(
        "{}-{:02}-{:02} {:02}:{:02} UTC",
        at.year(),
        at.month(),
        at.day(),
        at.hour(),
        at.minutes()
    );
    Some((at.unix_duration().as_secs(), words))
}

/// The time the stamp's contents give, if they are about `signature`.
fn told(info: &[u8], signature: &[u8]) -> Option<(u64, String)> {
    let version = split(split(info)?.content)?;
    let policy = split(version.rest)?;
    let imprint = split(policy.rest)?;
    let algorithm = split(imprint.content)?;
    let hashed = split(algorithm.rest)?.content;
    if hashed != Hash::Sha256.of(signature) {
        return None;
    }
    let serial = split(imprint.rest)?;
    let when = split(serial.rest)?;
    time(when.content).filter(|_| when.tag == 0x18)
}

/// The certificate among `all` that signed the token's contents.
fn signed_by<'a>(
    data: &SignedData,
    info: &[u8],
    all: &'a [Certificate],
) -> Option<&'a Certificate> {
    let signer = data.signer_infos.0.iter().next()?;
    let hash = Hash::named(signer.digest_alg.oid)?;
    let attributes = signer.signed_attrs.as_ref()?;
    let claimed = attributes.iter().find(|a| a.oid == MESSAGE_DIGEST)?;
    if claimed.values.iter().next()?.value() != hash.of(info) {
        return None;
    }
    let message = attributes.to_der().ok()?;
    let signature = signer.signature.as_bytes();
    all.iter()
        .find(|c| trust::made_by(c, hash, &message, signature) == Some(true))
}

/// The stamp a token puts on `signature`, if it holds.
pub(crate) fn read(token: &[u8], signature: &[u8], roots: &[Certificate]) -> Option<TimeStamp> {
    let outer = ContentInfo::from_der(token).ok()?;
    if outer.content_type != SIGNED_DATA {
        return None;
    }
    let data: SignedData = outer.content.decode_as().ok()?;
    let info = data.encap_content_info.econtent.as_ref()?.value();
    let (seconds, when) = told(info, signature)?;
    let all: Vec<Certificate> = data
        .certificates
        .as_ref()?
        .0
        .iter()
        .filter_map(|c| match c {
            CertificateChoices::Certificate(c) => Some(c.clone()),
            _ => None,
        })
        .collect();
    let server = signed_by(&data, info, &all)?;
    Some(TimeStamp {
        when,
        seconds,
        by: common_name(server),
        trust: trust::judge(server, &all, roots, seconds, Purpose::TimeStamp),
    })
}

#[cfg(test)]
mod tests {
    use der::Decode;
    use x509_cert::Certificate;

    use super::{read, token};
    use crate::trust::Trust;

    const TOKEN: &[u8] = include_bytes!("../tests/data/token.der");
    const STAMPED: &[u8] = b"a signature to be stamped";

    #[test]
    fn a_stamp_holds_for_what_it_stamped_only() {
        let ca = Certificate::from_der(include_bytes!("../tests/data/ca.der")).unwrap();
        let stamp = read(TOKEN, STAMPED, std::slice::from_ref(&ca)).unwrap();
        assert_eq!(stamp.by, "Test Time Server");
        assert_eq!(stamp.trust, Trust::Trusted);
        assert!(read(TOKEN, STAMPED, &[]).unwrap().trust != Trust::Trusted);
        assert!(read(TOKEN, b"something else", &[ca]).is_none());
    }

    #[test]
    fn a_refusal_gives_no_token() {
        assert!(token(&[0x30, 5, 0x30, 3, 0x02, 1, 2]).is_none());
        assert!(token(b"<html>").is_none());
    }
}
