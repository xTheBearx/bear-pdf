//! The little DER writing that certificates and public keys made here need.

pub const SEQUENCE: u8 = 0x30;
pub const SET: u8 = 0x31;
pub const BOOLEAN: u8 = 0x01;
pub const INTEGER: u8 = 0x02;
pub const OCTETS: u8 = 0x04;
pub const UTF8: u8 = 0x0c;
pub const IA5: u8 = 0x16;
pub const UTC_TIME: u8 = 0x17;

/// One value: its tag, its length and its content.
pub fn value(tag: u8, content: &[u8]) -> Vec<u8> {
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

pub fn sequence(parts: &[&[u8]]) -> Vec<u8> {
    value(SEQUENCE, &parts.concat())
}

/// A whole number that is not negative, from its bytes, most weighty first.
pub fn number(bytes: &[u8]) -> Vec<u8> {
    let skip = bytes.iter().take_while(|&&b| b == 0).count();
    let mut digits = bytes[skip..].to_vec();
    if digits.first().is_none_or(|&b| b >= 0x80) {
        digits.insert(0, 0);
    }
    value(INTEGER, &digits)
}

pub fn bits(bytes: &[u8]) -> Vec<u8> {
    let mut content = vec![0];
    content.extend_from_slice(bytes);
    value(0x03, &content)
}

/// An object identifier written in dots.
pub fn oid(dotted: &str) -> Vec<u8> {
    let mut parts = dotted.split('.').filter_map(|p| p.parse::<u64>().ok());
    let first = parts.next().unwrap_or(0) * 40 + parts.next().unwrap_or(0);
    let mut out = Vec::new();
    for part in std::iter::once(first).chain(parts) {
        let mut groups = vec![(part & 0x7f) as u8];
        let mut left = part >> 7;
        while left > 0 {
            groups.push((left & 0x7f) as u8 | 0x80);
            left >>= 7;
        }
        out.extend(groups.into_iter().rev());
    }
    value(0x06, &out)
}

/// An ECDSA signature from its two numbers.
pub fn ecdsa(r: &[u8], s: &[u8]) -> Vec<u8> {
    sequence(&[&number(r), &number(s)])
}
