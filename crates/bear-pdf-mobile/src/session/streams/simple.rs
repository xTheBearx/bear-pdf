//! Strict byte filters shared by standalone streams and inline images.

use super::flate::{self, CHUNK, append, check_tail, whitespace};
use super::{Check, FILTER};
use crate::budget;

pub(super) fn decode(name: &[u8], bytes: &[u8], limit: usize) -> Check<Vec<u8>> {
    budget::checkpoint()?;
    let decoded = match name {
        b"Fl" | b"FlateDecode" => flate::inflate(bytes, limit)?,
        b"AHx" | b"ASCIIHexDecode" => ascii_hex(body(bytes, b">")?, limit)?,
        b"A85" | b"ASCII85Decode" => ascii_85(body(bytes, b"~>")?, limit)?,
        b"RL" | b"RunLengthDecode" => run_length(bytes, limit)?,
        _ => return Err(FILTER.into()),
    };
    budget::checkpoint()?;
    Ok(decoded)
}

// Discard only PDF whitespace after the required end marker.
fn body<'a>(mut bytes: &'a [u8], marker: &[u8]) -> Check<&'a [u8]> {
    for chunk in bytes.rchunks(CHUNK) {
        budget::checkpoint()?;
        let spaces = chunk.iter().rev().take_while(|&&v| whitespace(v)).count();
        bytes = &bytes[..bytes.len() - spaces];
        if spaces < chunk.len() {
            break;
        }
    }
    bytes.strip_suffix(marker).ok_or_else(|| FILTER.into())
}

fn ascii_hex(bytes: &[u8], limit: usize) -> Check<Vec<u8>> {
    let mut out = Vec::new();
    let mut high = None;
    for chunk in bytes.chunks(CHUNK) {
        budget::checkpoint()?;
        for &v in chunk {
            if whitespace(v) {
                continue;
            }
            let digit = (v as char).to_digit(16).ok_or(FILTER)? as u8;
            match high.take() {
                None => high = Some(digit << 4),
                Some(first) => append(&mut out, &[first | digit], limit)?,
            }
        }
    }
    if let Some(last) = high {
        append(&mut out, &[last], limit)?;
    }
    Ok(out)
}

fn ascii_85(bytes: &[u8], limit: usize) -> Check<Vec<u8>> {
    let mut out = Vec::new();
    let mut digits = [84; 5];
    let mut n = 0;
    for chunk in bytes.chunks(CHUNK) {
        budget::checkpoint()?;
        for &v in chunk {
            if whitespace(v) {
                continue;
            }
            match v {
                b'z' if n == 0 => append(&mut out, &[0; 4], limit)?,
                b'!'..=b'u' => {
                    digits[n] = v - b'!';
                    n += 1;
                    if n == 5 {
                        append(&mut out, &group(digits)?, limit)?;
                        n = 0;
                    }
                }
                _ => return Err(FILTER.into()),
            }
        }
    }
    if n == 1 {
        return Err(FILTER.into());
    }
    if n > 1 {
        // A final group of 2–4 digits pads with 'u' and yields n-1 bytes.
        digits[n..].fill(84);
        append(&mut out, &group(digits)?[..n - 1], limit)?;
    }
    Ok(out)
}

fn group(digits: [u8; 5]) -> Check<[u8; 4]> {
    let mut word = 0u32;
    for digit in digits {
        word = word
            .checked_mul(85)
            .and_then(|v| v.checked_add(u32::from(digit)))
            .ok_or(FILTER)?;
    }
    Ok(word.to_be_bytes())
}

fn run_length(mut bytes: &[u8], limit: usize) -> Check<Vec<u8>> {
    let mut out = Vec::new();
    while let Some((&length, rest)) = bytes.split_first() {
        budget::checkpoint()?;
        match length {
            128 => {
                check_tail(rest)?;
                return Ok(out);
            }
            0..128 => {
                let count = usize::from(length) + 1;
                let (run, tail) = rest.split_at_checked(count).ok_or(FILTER)?;
                append(&mut out, run, limit)?;
                bytes = tail;
            }
            _ => {
                let (&value, tail) = rest.split_first().ok_or(FILTER)?;
                let count = 257 - usize::from(length);
                append(&mut out, &[value; 128][..count], limit)?;
                bytes = tail;
            }
        }
    }
    Err(FILTER.into())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn exact_bytes_with_final_partial_groups() {
        let text = b"Hello world!";
        assert_eq!(decode(b"A85", b"87cURD]j7BEbo80~>", 12).unwrap(), text);
        assert_eq!(
            decode(b"ASCII85Decode", b"87cURDZ~>\n", 5).unwrap(),
            b"Hello"
        );
        assert_eq!(decode(b"AHx", b"0\0f a>\r\n", 2).unwrap(), [15, 160]);
        assert_eq!(decode(b"RL", b"\x01ab\xfe!\x80 ", 5).unwrap(), b"ab!!!");
    }

    #[test]
    fn reject_truncation_invalid_groups_or_trailing_data() {
        for bytes in [&b"z!~>"[..], b"!!z~>", b"uuuuu~>", b"z~", b"z~>x"] {
            assert!(decode(b"A85", bytes, 16).is_err());
        }
        for bytes in [&b"0F"[..], b"fg>", b"0>1>"] {
            assert!(decode(b"AHx", bytes, 16).is_err());
        }
        for bytes in [&b"\x01a"[..], b"\xfe", b"\x80\x01"] {
            assert!(decode(b"RL", bytes, 16).is_err());
        }
    }

    #[test]
    fn output_limits_and_deadlines_apply_even_with_whitespace() {
        let mut ascii = vec![b' '; CHUNK - 1];
        ascii.extend_from_slice(b"87cUR~>");
        ascii.extend_from_slice(&[b'\n'; CHUNK + 1]);
        assert_eq!(decode(b"A85", &ascii, 4).unwrap(), b"Hell");
        let work = || decode(b"A85", &ascii, 4);
        assert!(budget::limited(64, Duration::ZERO, work).is_err());
        assert!(decode(b"ASCII85Decode", b"z~>", 3).is_err());
        assert!(decode(b"ASCIIHexDecode", b"011>", 1).is_err());
        assert!(decode(b"RunLengthDecode", b"\x81a\x80", 127).is_err());
    }
}
