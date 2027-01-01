//! Undo row differencing in place after Flate, LZW or Brotli decompression.

use super::{Check, Dictionary, Document, FILTER, Object, budget};

pub(super) fn integer(doc: &Document, opts: &Dictionary, key: &[u8], default: i64) -> Check<i64> {
    if !opts.has(key) {
        return Ok(default);
    }
    opts.get_deref(key, doc)
        .and_then(Object::as_i64)
        .map_err(|_| FILTER.into())
}

pub(super) fn apply(doc: &Document, opts: &Dictionary, data: &mut Vec<u8>) -> Check {
    let number = |key: &[u8], default| integer(doc, opts, key, default);
    let kind = number(b"Predictor", 1)?;
    if kind == 1 {
        return Ok(());
    }
    let columns = number(b"Columns", 1)?;
    let channels = number(b"Colors", 1)?;
    let bits = number(b"BitsPerComponent", 8)?;
    if !(1..=16_384).contains(&columns)
        || !(1..=32).contains(&channels)
        || !matches!(bits, 1 | 2 | 4 | 8 | 16)
    {
        return Err(FILTER.into());
    }
    let count = (columns * channels) as usize;
    let row = (count * bits as usize).div_ceil(8);
    let pixel = (channels * bits) as usize;
    match kind {
        2 if data.len().is_multiple_of(row) => {
            for line in data.chunks_exact_mut(row) {
                budget::checkpoint()?;
                tiff(line, count, channels as usize, bits as usize)?;
            }
            Ok(())
        }
        10..=15 if data.len().is_multiple_of(row + 1) => png(data, row, pixel.div_ceil(8)),
        _ => Err(FILTER.into()),
    }
}

fn tiff(line: &mut [u8], count: usize, channels: usize, bits: usize) -> Check {
    for index in channels..count {
        if index.is_multiple_of(32768) {
            budget::checkpoint()?;
        }
        let offset = index * bits / 8;
        let before = (index - channels) * bits / 8;
        match bits {
            16 => {
                let get = |i: usize| u16::from_be_bytes([line[i], line[i + 1]]);
                let value = get(offset).wrapping_add(get(before));
                line[offset..offset + 2].copy_from_slice(&value.to_be_bytes());
            }
            8 => line[offset] = line[offset].wrapping_add(line[before]),
            _ => {
                let mask = (1u8 << bits) - 1;
                let shift = |i| 8 - bits - (i * bits % 8);
                let get = |i: usize| (line[i * bits / 8] >> shift(i)) & mask;
                let sample = (get(index) + get(index - channels)) & mask;
                line[offset] &= !(mask << shift(index));
                line[offset] |= sample << shift(index);
            }
        }
    }
    Ok(())
}

fn png(data: &mut Vec<u8>, row: usize, pixel: usize) -> Check {
    let mut dest = 0;
    for start in (0..data.len()).step_by(row + 1) {
        let filter = data[start];
        for col in 0..row {
            if col.is_multiple_of(32768) {
                budget::checkpoint()?;
            }
            let left = if col >= pixel { data[dest - pixel] } else { 0 };
            let up = if dest >= row { data[dest - row] } else { 0 };
            let base = match filter {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => {
                    let has_corner = col >= pixel && dest >= row;
                    let corner = if has_corner {
                        data[dest - row - pixel]
                    } else {
                        0
                    };
                    paeth(left, up, corner)
                }
                _ => return Err(FILTER.into()),
            };
            data[dest] = data[start + 1 + col].wrapping_add(base);
            dest += 1;
        }
    }
    data.truncate(dest);
    Ok(())
}

fn paeth(left: u8, up: u8, corner: u8) -> u8 {
    let value = i16::from(left) + i16::from(up) - i16::from(corner);
    [left, up, corner]
        .into_iter()
        .min_by_key(|&n| value.abs_diff(i16::from(n)))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::dictionary;

    fn row(kind: i64, bits: i64, bytes: &[u8]) -> Check<Vec<u8>> {
        let opts = dictionary! {
            "Predictor"=>kind, "Columns"=>2, "BitsPerComponent"=>bits,
        };
        let mut data = bytes.to_vec();
        apply(&Document::new(), &opts, &mut data)?;
        Ok(data)
    }

    #[test]
    fn tiff_adds_samples_without_carry_between_channels_or_padding() {
        assert_eq!(row(2, 1, &[0x80]).unwrap(), [0xc0]);
        assert_eq!(row(2, 2, &[0x71]).unwrap(), [0x41]);
        assert_eq!(row(2, 4, &[0xff]).unwrap(), [0xfe]);
        assert_eq!(row(2, 8, &[255, 1, 1, 4]).unwrap(), [255, 0, 1, 5]);
        assert_eq!(row(2, 16, &[0, 255, 0, 1]).unwrap(), [0, 255, 1, 0]);
        let opts = dictionary! {"Predictor"=>2,"Colors"=>3,"Columns"=>2};
        let mut data = vec![1, 2, 3, 1, 1, 1];
        apply(&Document::new(), &opts, &mut data).unwrap();
        assert_eq!(data, [1, 2, 3, 2, 3, 4]);
    }

    #[test]
    fn png_handles_every_filter_byte_and_fails_on_incomplete_rows() {
        let data = [0, 1, 2, 1, 2, 2, 2, 1, 0, 3, 1, 0, 4, 1, 1];
        assert_eq!(row(15, 8, &data).unwrap(), [1, 2, 2, 4, 3, 4, 2, 3, 3, 4]);
        for (kind, bits, data) in [
            (2, 8, &[1][..]),
            (10, 8, &[0, 1]),
            (15, 8, &[5, 0, 0]),
            (12, 3, &[]),
            (5, 8, &[]),
        ] {
            assert!(row(kind, bits, data).is_err());
        }
    }
}
