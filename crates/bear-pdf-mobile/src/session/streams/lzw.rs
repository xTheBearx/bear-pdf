//! Decode complete PDF LZW streams within the mobile worker's budget.

use weezl::{BitOrder, LzwStatus, decode::Decoder};

use super::{Check, FILTER, budget, flate};

const CHUNK: usize = 8192;
const CLEAR: u32 = 256;
const END: u32 = 257;

// Includes the decoder's fixed 4096-entry tables and code buffer.
const DECODER_MEMORY: usize = 64 << 10;

pub(super) fn decode(data: &[u8], limit: usize, early: i64) -> Check<Vec<u8>> {
    budget::checkpoint()?;
    // The first nine bits must be the PDF clear-table code (256).
    if !matches!(data, [0x80, 0..=127, ..]) {
        return Err(FILTER.into());
    }
    budget::reserve(DECODER_MEMORY)?;
    let decoder = match early {
        0 => Decoder::new(BitOrder::Msb, 8),
        1 => Decoder::with_tiff_size_switch(BitOrder::Msb, 8),
        _ => return Err(FILTER.into()),
    };
    let plain = expand(decoder, data, limit)?;
    verify_end(data, early as u32)?;
    Ok(plain)
}

fn expand(mut lzw: Decoder, mut input: &[u8], limit: usize) -> Check<Vec<u8>> {
    let mut out = Vec::new();
    let mut chunk = [0; CHUNK];
    loop {
        budget::checkpoint()?;
        // Leave space for one extra byte to distinguish an exact fit from
        // a longer stream. The extra byte is never appended to the result.
        let room = (limit - out.len()).saturating_add(1).min(CHUNK);
        let part = &input[..input.len().min(CHUNK)];
        let step = lzw.decode_bytes(part, &mut chunk[..room]);
        let status = step.status.map_err(|_| FILTER)?;
        flate::append(&mut out, &chunk[..step.consumed_out], limit)?;
        input = &input[step.consumed_in..];
        match status {
            LzwStatus::Done => return Ok(out),
            LzwStatus::NoProgress => return Err(FILTER.into()),
            LzwStatus::Ok => {}
        }
    }
}

// Weezl can prefetch up to eight bytes. Its consumed_in includes that
// lookahead, so it cannot tell us exactly where trailing data starts.
// Walk only the code boundaries here. Weezl handles the dictionary.
fn verify_end(data: &[u8], early: u32) -> Check {
    let (mut width, mut next) = (9, END);
    let (mut word, mut bits) = (0u32, 0);
    for (offset, &byte) in data.iter().enumerate() {
        if offset % CHUNK == 0 {
            budget::checkpoint()?;
        }
        word = (word << 8) | u32::from(byte);
        bits += 8;
        if bits < width {
            continue;
        }
        bits -= width;
        let code = (word >> bits) & ((1 << width) - 1);
        if code == END {
            return check_padding(&data[offset..], bits);
        }
        if code == CLEAR {
            (width, next) = (9, END);
        } else if width < 12 {
            // The first literal after clear creates no dictionary entry.
            next += 1;
            if next + early == 1 << width {
                width += 1;
            }
        }
    }
    Err(FILTER.into())
}

fn check_padding(final_bytes: &[u8], unused: u32) -> Check {
    if final_bytes[0] & ((1 << unused) - 1) != 0 {
        return Err(FILTER.into());
    }
    flate::check_tail(&final_bytes[1..])
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use weezl::encode::Encoder;

    use super::*;
    use crate::session::streams::TOO_LARGE;

    fn encode(plain: &[u8], early: i64) -> Vec<u8> {
        let mut encoder = if early == 1 {
            Encoder::with_tiff_size_switch(BitOrder::Msb, 8)
        } else {
            Encoder::new(BitOrder::Msb, 8)
        };
        encoder.encode(plain).unwrap()
    }

    #[test]
    fn complete_pdf_codes_and_exact_output_limit() {
        // MSB-first clear, literal 'A', end, and five zero padding bits.
        let data = [0x80, 0x10, 0x60, 0x20];
        assert_eq!(decode(&data, 1, 1).unwrap(), b"A");
        assert_eq!(decode(&data, 0, 1).unwrap_err(), TOO_LARGE);
        assert!(decode(&encode(&[], 0), 0, 0).unwrap().is_empty());
        assert!(decode(&data, 1, -1).is_err());
        assert!(decode(&data, 1, 2).is_err());
    }

    #[test]
    fn both_early_changes_cross_input_and_output_chunks() {
        // Adjacent byte pairs vary across rows to grow and reset the table.
        let plain: Vec<_> = (0..=u16::MAX)
            .flat_map(|i| [i as u8, (i >> 8) as u8])
            .collect();
        let late = encode(&plain, 0);
        let early = encode(&plain, 1);
        assert_ne!(late, early);
        for (data, mode) in [(late, 0), (early, 1)] {
            assert!(data.len() > CHUNK);
            assert_eq!(decode(&data, plain.len(), mode).unwrap(), plain);
            let err = decode(&data, plain.len() - 1, mode).unwrap_err();
            assert_eq!(err, TOO_LARGE);
        }
    }

    #[test]
    fn end_code_can_fall_exactly_on_the_first_width_change() {
        // Distinct literals make the first 9-to-10-bit switch predictable.
        let bytes: Vec<_> = (0..=255u8).collect();
        for count in 253..=256 {
            let plain = &bytes[..count];
            for early in [0, 1] {
                let data = encode(plain, early);
                assert_eq!(decode(&data, count, early).unwrap(), plain);
            }
        }
    }

    #[test]
    fn buffered_output_at_eof_must_still_fit() {
        let plain = vec![b'x'; CHUNK * 3];
        let data = encode(&plain, 1);
        assert!(data.len() < CHUNK);
        assert_eq!(decode(&data, plain.len(), 1).unwrap(), plain);
        assert_eq!(decode(&data, CHUNK, 1).unwrap_err(), TOO_LARGE);
    }

    #[test]
    fn require_end_and_zero_padding_before_pdf_whitespace() {
        let mut data = encode(b"Bear PDF", 1);
        let length = data.len();
        assert!(decode(&data[..length - 1], 8, 1).is_err());
        data[length - 1] |= 1;
        assert!(decode(&data, 8, 1).is_err());
        data[length - 1] &= !1;
        data.extend_from_slice(b"\r\n ");
        assert_eq!(decode(&data, 8, 1).unwrap(), b"Bear PDF");
        data.push(b'!');
        assert!(decode(&data, 8, 1).is_err());
    }

    #[test]
    fn require_an_explicit_clear_and_reject_prefetched_trailing_bytes() {
        // The end marker of this one-letter stream ends in a space byte.
        let data = [0x80, 0x10, 0x60, 0x20, b'!'];
        assert!(decode(&[], 1, 0).is_err());
        // Literal A, then end, without the opening clear code.
        assert!(decode(&[0x20, 0xc0, 0x40], 1, 0).is_err());
        assert!(decode(&data, 1, 0).is_err());
    }

    #[test]
    fn deadlines_and_memory_limits_apply_before_decode() {
        let data = encode(b"Notes", 1);
        let work = || decode(&data, 5, 1);
        assert!(budget::limited(DECODER_MEMORY, Duration::ZERO, work).is_err());
        assert!(budget::limited(1024, Duration::from_secs(1), work).is_err());
    }
}
