//! Decode Brotli in bounded increments without external dictionaries.

use brotli_decompressor::{BrotliDecompressStream, BrotliResult, BrotliState, StandardAlloc};

use super::flate::{CHUNK, append, check_tail};
use super::{Check, Dictionary, FILTER, budget};

// Admit at most a 24-bit history window. Leave room
// for context maps, Huffman tables and the final output as separate costs.
const WORKING: usize = (1 << 24) + (8 << 20);

pub(super) fn decode(data: &[u8], limit: usize, opts: &Dictionary) -> Check<Vec<u8>> {
    for (key, _) in opts.iter() {
        match key.as_slice() {
            b"Predictor" | b"Colors" | b"Columns" | b"BitsPerComponent" => {}
            _ => return Err(FILTER.into()),
        }
    }
    // Standard headers encode up to 24 bits. In extended headers the low
    // six bits of the second byte carry the actual window size.
    if data.first() == Some(&0x11) {
        let bits = data.get(1).ok_or(FILTER)? & 0x3f;
        if !(10..=24).contains(&bits) {
            return Err(FILTER.into());
        }
    }
    budget::reserve(WORKING.saturating_add(limit))?;
    expand(data, limit)
}

fn expand(data: &[u8], limit: usize) -> Check<Vec<u8>> {
    let alloc = StandardAlloc::default;
    let mut state = BrotliState::new(alloc(), alloc(), alloc());
    let mut input = data;
    let mut out = Vec::new();
    let mut chunk = [0u8; CHUNK];
    let mut total = 0;
    loop {
        budget::checkpoint()?;
        let mut available = input.len().min(CHUNK);
        let mut room = (limit - out.len()).saturating_add(1).min(CHUNK);
        let (mut read, mut written) = (0, 0);
        let result = BrotliDecompressStream(
            &mut available,
            &mut read,
            input,
            &mut room,
            &mut written,
            &mut chunk,
            &mut total,
            &mut state,
        );
        append(&mut out, &chunk[..written], limit)?;
        input = &input[read..];
        match result {
            BrotliResult::ResultSuccess => {
                check_tail(input)?;
                return Ok(out);
            }
            BrotliResult::ResultFailure => return Err(FILTER.into()),
            BrotliResult::NeedsMoreInput if input.is_empty() => return Err(FILTER.into()),
            _ if read == 0 && written == 0 => return Err(FILTER.into()),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::session::codec_samples::compressed;
    use lopdf::dictionary;

    fn unpack(data: &[u8], limit: usize) -> Check<Vec<u8>> {
        decode(data, limit, &Dictionary::new())
    }

    #[test]
    fn exact_limits_across_input_and_output_chunks() {
        let mut value = 23u32;
        let raw = (0..CHUNK * 3)
            .map(|_| {
                value = value.wrapping_mul(1664525).wrapping_add(1013904223);
                (value >> 24) as u8
            })
            .collect::<Vec<_>>();
        let data = compressed(&raw);
        assert!(data.len() > CHUNK);
        assert_eq!(unpack(&data, raw.len()).unwrap(), raw);
        assert!(unpack(&data, raw.len() - 1).is_err());
        assert!(unpack(&compressed(&[]), 0).unwrap().is_empty());
        let plain = vec![7; CHUNK * 5];
        assert_eq!(unpack(&compressed(&plain), plain.len()).unwrap(), plain);
    }

    #[test]
    fn extended_header_still_obeys_the_mobile_history_limit() {
        let params = ::brotli::enc::BrotliEncoderParams {
            quality: 4,
            lgwin: 20,
            large_window: true,
            ..Default::default()
        };
        let mut data = Vec::new();
        ::brotli::BrotliCompress(&mut &b"sample"[..], &mut data, &params).unwrap();
        assert_eq!(data[0], 0x11);
        assert_eq!(unpack(&data, 6).unwrap(), b"sample");
        data[1] = (data[1] & 0xc0) | 25;
        assert_eq!(unpack(&data, 6).unwrap_err(), FILTER);
    }

    #[test]
    fn require_complete_stream_and_no_custom_dictionary() {
        let mut data = compressed(b"sample");
        let opts = dictionary! {"Dictionary" => 1};
        assert!(decode(&data, 6, &opts).is_err());
        assert!(unpack(&[0x11, 25], 6).is_err());
        assert!(unpack(&data[..data.len() - 1], 6).is_err());
        data.extend_from_slice(b"\r\n");
        assert_eq!(unpack(&data, 6).unwrap(), b"sample");
        data.push(b'X');
        assert!(unpack(&data, 6).is_err());
    }

    #[test]
    fn require_memory_for_history_and_output_and_honour_cancellation() {
        let data = compressed(b"sample");
        let work = || unpack(&data, 6);
        assert!(budget::limited(WORKING + 5, Duration::from_secs(1), work).is_err());
        assert!(budget::limited(WORKING + 6, Duration::ZERO, work).is_err());
        assert_eq!(
            budget::limited(WORKING + 6, Duration::from_secs(1), work).unwrap(),
            b"sample"
        );
    }
}
