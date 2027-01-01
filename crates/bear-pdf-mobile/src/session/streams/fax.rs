//! Strict Group 3 and Group 4 decoding into a fixed-size one-bit surface.

use hayro_ccitt::{CancelHandle, DecodeSettings, Decoder, EncodingMode};
use lopdf::{Object, Stream};

use super::{Check, FILTER, IMAGE, Picture, budget, decoded};

pub(super) fn decode(picture: &Picture<'_>, stream: &Stream) -> Check<Vec<u8>> {
    let stride = picture.mono(stream)?;
    let settings = settings(picture)?;
    let white = if flag(picture, b"BlackIs1", false)? {
        0
    } else {
        255
    };
    let mut rows = Rows {
        width: picture.width,
        stride,
        data: vec![white; stride * picture.height as usize],
        written: 0,
        invalid: false,
    };
    decoded(hayro_ccitt::decode(&stream.content, &mut rows, &settings))?;
    if rows.invalid || rows.written != picture.height as usize {
        return Err(IMAGE.into());
    }
    Ok(rows.data)
}

fn flag(pic: &Picture<'_>, key: &[u8], default: bool) -> Check<bool> {
    if !pic.options.has(key) {
        return Ok(default);
    }
    match pic.options.get_deref(key, pic.doc) {
        Ok(Object::Boolean(value)) => Ok(*value),
        _ => Err(FILTER.into()),
    }
}

fn settings(pic: &Picture<'_>) -> Check<DecodeSettings> {
    let number = |key: &[u8], default| super::predict::integer(pic.doc, pic.options, key, default);
    let rows = number(b"Rows", 0)?;
    if number(b"Columns", 1728)? != i64::from(pic.width)
        || (rows != 0 && rows != i64::from(pic.height))
        || number(b"DamagedRowsBeforeError", 0)? != 0
    {
        return Err(IMAGE.into());
    }
    let encoding = match number(b"K", 0)? {
        0 => EncodingMode::Group3_1D,
        1.. => EncodingMode::Group3_2D,
        _ => EncodingMode::Group4,
    };
    Ok(DecodeSettings {
        columns: pic.width,
        rows: pic.height,
        end_of_block: flag(pic, b"EndOfBlock", true)?,
        end_of_line: flag(pic, b"EndOfLine", false)?,
        rows_are_byte_aligned: flag(pic, b"EncodedByteAlign", false)?,
        encoding,
        strict: true,
        cancel: Some(CancelHandle::new(budget::cancellation())),
    })
}

struct Rows {
    width: u32,
    stride: usize,
    data: Vec<u8>,
    written: usize,
    invalid: bool,
}

impl Decoder for Rows {
    fn push_row(&mut self, changes: &[u32]) {
        let start = self.written * self.stride;
        let Some(row) = self.data.get_mut(start..start + self.stride) else {
            self.invalid = true;
            return;
        };
        let mut previous = 0;
        for pair in changes.chunks(2) {
            let from = pair[0];
            let to = pair.get(1).copied().unwrap_or(self.width);
            if from < previous || to < from || to > self.width {
                self.invalid = true;
                return;
            }
            for x in from..to {
                row[x as usize / 8] ^= 0x80 >> (x % 8);
            }
            previous = to;
        }
        row[self.stride - 1] &= 0xff << ((8 - self.width % 8) % 8);
        self.written += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{Document, dictionary};

    fn fax(k: i64, rows: u32, data: &[u8], black: bool) -> Check<Vec<u8>> {
        let params = dictionary! {
            "K" => k, "Columns" => 8, "BlackIs1" => black,
        };
        let image = Picture {
            doc: &Document::new(),
            width: 8,
            height: rows,
            limit: 16,
            options: &params,
        };
        let dict = dictionary! {"ColorSpace" => "DeviceGray"};
        decode(&image, &Stream::new(dict, data.to_vec()))
    }

    #[test]
    fn group_three_and_four_keep_row_count_and_polarity() {
        let black = [0x35, 0x14];
        assert_eq!(fax(0, 1, &black, false).unwrap(), [0]);
        assert_eq!(fax(0, 1, &black, true).unwrap(), [255]);
        assert_eq!(fax(1, 2, &[0xcd], false).unwrap(), [255, 255]);
        assert_eq!(fax(-1, 1, &[0x26, 0xa2, 0x80], false).unwrap(), [0]);
        assert!(fax(0, 2, &black, false).is_err());
    }
}
