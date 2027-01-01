//! Decode complete PDF zlib streams with bounded input and output steps.

use flate2::{Decompress, FlushDecompress, Status};

use super::{Check, FILTER, TOO_LARGE};
use crate::budget;

pub(super) const CHUNK: usize = 32 * 1024;

/// The renderer and the checker must see the same complete data. Never
/// accept a partial decode or reinterpret a bad zlib stream as raw deflate.
pub(super) fn inflate(data: &[u8], limit: usize) -> Check<Vec<u8>> {
    budget::checkpoint()?;
    let mut decoder = Decompress::new(true);
    let mut out = Vec::new();
    let mut chunk = [0; CHUNK];
    loop {
        budget::checkpoint()?;
        let read = decoder.total_in() as usize;
        let input = &data[read..];
        let room = (limit - out.len()).saturating_add(1).min(CHUNK);
        let status = decoder
            .decompress(
                &input[..input.len().min(CHUNK)],
                &mut chunk[..room],
                FlushDecompress::None,
            )
            .map_err(|_| FILTER)?;
        let count = decoder.total_out() as usize - out.len();
        append(&mut out, &chunk[..count], limit)?;
        let consumed = decoder.total_in() as usize;
        if status == Status::StreamEnd {
            check_tail(&data[consumed..])?;
            return Ok(out);
        }
        if read == consumed && count == 0 {
            return Err(FILTER.into());
        }
    }
}

pub(super) fn append(out: &mut Vec<u8>, chunk: &[u8], limit: usize) -> Check {
    let size = out.len().checked_add(chunk.len()).ok_or(TOO_LARGE)?;
    if size > limit {
        return Err(TOO_LARGE.into());
    }
    if size > out.capacity() {
        let growth = size.checked_next_power_of_two().unwrap_or(size).min(limit);
        budget::reserve(growth)?;
        out.try_reserve_exact(growth - out.len())
            .map_err(|_| TOO_LARGE)?;
    }
    out.extend_from_slice(chunk);
    Ok(())
}

pub(super) fn whitespace(byte: u8) -> bool {
    matches!(byte, 0 | 9 | 10 | 12 | 13 | 32)
}

// Hayro includes the whitespace immediately preceding the inline EI operator.
pub(super) fn check_tail(tail: &[u8]) -> Check {
    for chunk in tail.chunks(CHUNK) {
        budget::checkpoint()?;
        if !chunk.iter().copied().all(whitespace) {
            return Err(FILTER.into());
        }
    }
    budget::checkpoint()
}

#[cfg(test)]
mod tests {
    use std::io::Write;
    use std::time::Duration;

    use flate2::{Compression, write::ZlibEncoder};

    use super::*;

    fn encode(data: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::none());
        encoder.write_all(data).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn multi_chunk_stream_at_exact_limit_and_one_byte_over() {
        let plain = vec![b'a'; CHUNK * 3];
        let compressed = encode(&plain);
        assert_eq!(inflate(&compressed, plain.len()).unwrap(), plain);
        assert_eq!(
            inflate(&compressed, plain.len() - 1).unwrap_err(),
            TOO_LARGE
        );
        assert_eq!(inflate(&encode(&[]), 0).unwrap(), Vec::<u8>::new());
    }

    #[test]
    fn require_checksum_and_allow_only_pdf_whitespace_after_it() {
        let mut data = encode(b"abcd");
        assert!(inflate(&data[..data.len() - 1], 4).is_err());
        data.extend_from_slice(b"\r\n ");
        assert_eq!(inflate(&data, 4).unwrap(), b"abcd");
        data.push(1);
        assert!(inflate(&data, 4).is_err());
    }

    #[test]
    fn deadline_and_memory_limits_are_honoured() {
        let data = encode(b"1234");
        let decode = || inflate(&data, 4);
        assert!(budget::limited(4, Duration::ZERO, decode).is_err());
        assert!(budget::limited(3, Duration::from_secs(1), decode).is_err());
    }
}
