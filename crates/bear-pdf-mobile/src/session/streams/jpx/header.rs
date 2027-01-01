//! Check JPEG 2000 image geometry and container framing before allocating planes.

use super::{Check, IMAGE, TOO_LARGE, budget};

const MAX_BOXES: usize = 128;
const MAX_SIDE: u32 = 16_384;
const MAX_TILES: usize = 1_024;
const MAX_PARTS: usize = 4_096;
const MAX_MARKERS: usize = 128;
const MAX_HEADER_BYTES: usize = 64 << 10;
const MAX_TILE_PARAMETERS: usize = 1_024;
const SIGNATURE: &[u8] = b"\0\0\0\x0cjP  \r\n\x87\n";
const INVALID: &str = "This JPEG 2000 image is incomplete or unsupported.";

/// Return the number of full-size sample planes the decoder will produce.
pub(super) fn validate(data: &[u8], width: u32, height: u32) -> Check<u8> {
    budget::checkpoint()?;
    let (header, stream) = if let Some(boxes) = data.strip_prefix(SIGNATURE) {
        let (header, stream) = container(boxes)?;
        (Some(header), stream)
    } else {
        (None, data)
    };
    let (count, depth) = codestream(stream, width, height)?;
    if let Some(header) = header {
        image_header(header, (width, height), count, depth)?;
    }
    budget::checkpoint()?;
    Ok(count)
}

fn field<const N: usize>(data: &[u8], offset: usize) -> Check<[u8; N]> {
    data.get(offset..)
        .and_then(<[u8]>::first_chunk)
        .copied()
        .ok_or_else(|| INVALID.into())
}

fn short(data: &[u8], offset: usize) -> Check<u16> {
    Ok(u16::from_be_bytes(field(data, offset)?))
}

fn long(data: &[u8], offset: usize) -> Check<u32> {
    Ok(u32::from_be_bytes(field(data, offset)?))
}

// Lengths include the box header. Zero takes the rest of the enclosing slice.
fn boxes<'a>(mut data: &'a [u8], mut visit: impl FnMut(&[u8; 4], &'a [u8]) -> Check) -> Check {
    let mut remaining = MAX_BOXES;
    while !data.is_empty() {
        budget::checkpoint()?;
        remaining = remaining.checked_sub(1).ok_or(TOO_LARGE)?;
        let (offset, end) = match long(data, 0)? {
            0 => (8, data.len()),
            1 => {
                let size = u64::from_be_bytes(field(data, 8)?);
                (16, usize::try_from(size).map_err(|_| TOO_LARGE)?)
            }
            n => (8, n as usize),
        };
        let body = data.get(offset..end).ok_or(INVALID)?;
        visit(&field(data, 4)?, body)?;
        data = &data[end..];
    }
    Ok(())
}

fn container(data: &[u8]) -> Check<(&[u8], &[u8])> {
    let (mut header, mut stream) = (None, None);
    let mut typed = false;
    boxes(data, |kind, body| {
        match kind {
            b"ftyp" if !typed && supported_brand(body) => typed = true,
            b"jp2h" if typed && header.is_none() => header = Some(body),
            b"jp2c" if header.is_some() && stream.is_none() => stream = Some(body),
            b"ftyp" | b"jp2h" | b"jp2c" | b"jpch" | b"jplh" | b"comp" => return Err(INVALID.into()),
            _ if typed => {}
            _ => return Err(INVALID.into()),
        }
        Ok(())
    })?;
    Ok((header.ok_or(INVALID)?, stream.ok_or(INVALID)?))
}

fn supported_brand(body: &[u8]) -> bool {
    let Some(brands) = body.get(8..) else {
        return false;
    };
    let (list, remainder) = brands.as_chunks::<4>();
    remainder.is_empty() && (list.contains(b"jp2 ") || list.contains(b"jpx "))
}

fn image_header(data: &[u8], size: (u32, u32), count: u8, depth: u8) -> Check {
    let (mut image, mut colour, mut bits) = (None, None, None);
    boxes(data, |kind, body| {
        match kind {
            b"ihdr" if image.is_none() => image = Some(body),
            b"colr" if colour.is_none() => colour = Some(body),
            b"bpcc" if bits.is_none() => bits = Some(body),
            b"ihdr" | b"colr" | b"bpcc" | b"cdef" | b"cmap" | b"pclr" => return Err(INVALID.into()),
            _ => {}
        }
        Ok(())
    })?;
    let image = image.ok_or(INVALID)?;
    if image.len() != 14 || (long(image, 4)?, long(image, 0)?) != size {
        return Err(IMAGE.into());
    }
    if short(image, 8)? != u16::from(count) || image[11] != 7 {
        return Err(INVALID.into());
    }
    match (image[10], bits) {
        (255, Some(values)) if values == &([depth; 4])[..count as usize] => {}
        (v, None) if v == depth => {}
        _ => return Err(INVALID.into()),
    }
    colour_space(colour.ok_or(INVALID)?, count)
}

// Only accept explicit enumerated spaces Hayro can convert to device samples.
fn colour_space(data: &[u8], count: u8) -> Check {
    if data.len() != 7 || data[0] != 1 {
        return Err(INVALID.into());
    }
    match (long(data, 3)?, count) {
        (17, 1) | (16 | 18, 3) | (12 | 13, 4) => Ok(()),
        _ => Err(INVALID.into()),
    }
}

// SOC, SIZ, then one three-byte record per component. Lsiz includes its
// own two bytes. Both SIZ and ihdr store unsigned precision minus one.
fn codestream(data: &[u8], width: u32, height: u32) -> Check<(u8, u8)> {
    if !data.starts_with(&[0xff, 0x4f, 0xff, 0x51]) {
        return Err(INVALID.into());
    }
    let count = short(data, 40)?;
    if !matches!(count, 1 | 3 | 4) || short(data, 4)? != 38 + 3 * count {
        return Err(INVALID.into());
    }
    let end = 42 + 3 * usize::from(count);
    let records = data.get(42..end).ok_or(INVALID)?;
    let depth = components(records)?;
    let tiles = axis(data, 8, width)? * axis(data, 12, height)?;
    if tiles > MAX_TILES {
        return Err(TOO_LARGE.into());
    }
    tile_parts(&data[end..], tiles)?;
    Ok((count as u8, depth))
}

fn components(records: &[u8]) -> Check<u8> {
    let (planes, remainder) = records.as_chunks::<3>();
    let Some((&[depth, 1, 1], others)) = planes.split_first() else {
        return Err(INVALID.into());
    };
    if depth > 15 || !remainder.is_empty() {
        return Err(INVALID.into());
    }
    for plane in others {
        if !matches!(plane, [d, 1 | 2 | 4, 1 | 2 | 4] if *d == depth) {
            return Err(INVALID.into());
        }
    }
    Ok(depth)
}

// A cropped image must still intersect the first tile on both axes.
fn axis(data: &[u8], at: usize, expected: u32) -> Check<usize> {
    let grid = long(data, at)?;
    let origin = long(data, at + 8)?;
    let step = long(data, at + 16)?;
    let first = long(data, at + 24)?;
    if expected == 0 || grid.checked_sub(origin) != Some(expected) {
        return Err(IMAGE.into());
    }
    if grid > MAX_SIDE || !(1..=MAX_SIDE).contains(&step) {
        return Err(TOO_LARGE.into());
    }
    if first > origin || origin - first >= step {
        return Err(INVALID.into());
    }
    Ok((grid - first).div_ceil(step) as usize)
}

// Stop at the next SOT or SOD. Header marker lengths exclude the marker
// itself. The decoder owns packet parsing and image reconstruction.
fn markers(mut data: &[u8], stop: u16) -> Check<&[u8]> {
    let mut remaining = MAX_HEADER_BYTES;
    let mut parameters = MAX_TILE_PARAMETERS;
    for _ in 0..=MAX_MARKERS {
        let marker = short(data, 0)?;
        if marker == stop {
            return Ok(data);
        }
        let len = usize::from(short(data, 2)?);
        if !(0xff52..=0xff7f).contains(&marker) || len < 2 {
            return Err(INVALID.into());
        }
        remaining = remaining.checked_sub(len + 2).ok_or(TOO_LARGE)?;
        // Each tile inherits coding styles, quantization and progression.
        if matches!(marker, 0xff52 | 0xff53 | 0xff5c | 0xff5d | 0xff5f) {
            parameters = parameters.checked_sub(len).ok_or(TOO_LARGE)?;
        }
        data = data.get(2 + len..).ok_or(INVALID)?;
    }
    Err(TOO_LARGE.into())
}

#[derive(Clone, Copy, Default)]
struct Tile {
    next: u8,
    declared: u8,
}

impl Tile {
    fn add(&mut self, [index, count]: [u8; 2]) -> Check {
        if index != self.next || (count != 0 && self.declared != 0 && count != self.declared) {
            return Err(INVALID.into());
        }
        self.next = self.next.checked_add(1).ok_or(TOO_LARGE)?;
        self.declared = count.max(self.declared);
        Ok(())
    }

    fn complete(&self) -> bool {
        self.next > 0 && (self.declared == 0 || self.next == self.declared)
    }
}

fn tile_parts(data: &[u8], tiles: usize) -> Check {
    let data = data.strip_suffix(b"\xff\xd9").ok_or(INVALID)?;
    let mut rest = markers(data, 0xff90)?;
    let mut seen = [Tile::default(); MAX_TILES];
    let mut remaining = MAX_PARTS;
    while !rest.is_empty() {
        budget::checkpoint()?;
        remaining = remaining.checked_sub(1).ok_or(TOO_LARGE)?;
        if !rest.starts_with(b"\xff\x90\0\x0a") {
            return Err(INVALID.into());
        }
        let tile = usize::from(short(rest, 4)?);
        let parts = seen[..tiles].get_mut(tile).ok_or(INVALID)?;
        parts.add(field(rest, 10)?)?;
        let length = match long(rest, 6)? {
            0 => rest.len(),
            len => len as usize,
        };
        markers(rest.get(12..length).ok_or(INVALID)?, 0xff93)?;
        rest = &rest[length..];
    }
    if !seen[..tiles].iter().all(Tile::complete) {
        return Err(INVALID.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::codec_samples::jp2;

    fn raw() -> Vec<u8> {
        container(&jp2()[SIGNATURE.len()..]).unwrap().1.to_vec()
    }

    fn position(data: &[u8], tag: &[u8]) -> usize {
        data.windows(tag.len()).position(|v| v == tag).unwrap()
    }

    #[test]
    fn truncated_raw_and_boxed_images_fail_preflight() {
        for data in [jp2(), raw()] {
            assert_eq!(validate(&data, 64, 32).unwrap(), 3);
            for end in 0..data.len() {
                assert!(validate(&data[..end], 64, 32).is_err(), "prefix {end}");
            }
        }
    }

    #[test]
    fn extended_box_lengths_and_tail_boxes_stay_within_the_container() {
        let mut data = jp2();
        let start = position(&data, b"jp2c") - 4;
        data[start..start + 4].copy_from_slice(&0_u32.to_be_bytes());
        assert_eq!(validate(&data, 64, 32).unwrap(), 3);
        data[start..start + 4].copy_from_slice(&1_u32.to_be_bytes());
        let len = (data.len() - start + 8) as u64;
        data.splice(start + 8..start + 8, len.to_be_bytes());
        assert_eq!(validate(&data, 64, 32).unwrap(), 3);
        data[start + 8..start + 16].copy_from_slice(&u64::MAX.to_be_bytes());
        assert!(validate(&data, 64, 32).is_err());
    }

    #[test]
    fn ambiguous_or_excessive_boxes_are_refused() {
        let mut data = jp2();
        let start = position(&data, b"jp2c") - 4;
        data.extend_from_within(start..);
        assert!(validate(&data, 64, 32).is_err());
        let mut data = jp2();
        data.extend(b"\0\0\0\x08free".repeat(MAX_BOXES));
        assert_eq!(validate(&data, 64, 32).unwrap_err(), TOO_LARGE);
    }

    #[test]
    fn channel_mappings_and_alpha_are_not_device_samples() {
        for tag in [b"cdef", b"cmap", b"pclr"] {
            let mut data = jp2();
            let start = position(&data, b"jp2h") - 4;
            let len = long(&data, start).unwrap();
            data[start..start + 4].copy_from_slice(&(len + 8).to_be_bytes());
            let end = start + len as usize;
            data.splice(end..end, [b"\0\0\0\x08".as_slice(), tag].concat());
            assert!(validate(&data, 64, 32).is_err());
        }
    }

    #[test]
    fn image_header_and_embedded_grid_must_agree_with_pdf() {
        let mut data = jp2();
        let start = position(&data, b"ihdr") + 4;
        for index in [3, 7, 9, 10] {
            data[start + index] += 1;
            assert!(validate(&data, 64, 32).is_err());
            data[start + index] -= 1;
        }
        let start = position(&data, b"colr") + 4;
        data[start + 6] = 17;
        assert!(validate(&data, 64, 32).is_err());
        assert_eq!(validate(&raw(), 63, 32).unwrap_err(), IMAGE);
    }

    #[test]
    fn device_colour_spaces_require_matching_plane_counts() {
        let data = jp2();
        let mut header = container(&data[SIGNATURE.len()..]).unwrap().0.to_vec();
        let image = position(&header, b"ihdr") + 4;
        let colour = position(&header, b"colr") + 4;
        for (code, count, depth) in [(17, 1, 0), (16, 3, 7), (12, 4, 15)] {
            header[image + 9] = count;
            header[image + 10] = depth;
            header[colour + 6] = code;
            image_header(&header, (64, 32), count, depth).unwrap();
        }
        header[colour + 6] = 16;
        assert!(image_header(&header, (64, 32), 4, 15).is_err());
    }

    #[test]
    fn one_to_sixteen_unsigned_bits_and_bounded_sampling() {
        assert_eq!(components(&[0, 1, 1]).unwrap(), 0);
        assert_eq!(components(&[15, 1, 1, 15, 2, 2, 15, 2, 2]).unwrap(), 15);
        assert_eq!(components(&[7, 1, 1].repeat(4)).unwrap(), 7);
        for (offset, value) in [
            (5, 41),
            (41, 2),
            (42, 128),
            (43, 2),
            (45, 16),
            (46, 0),
            (47, 5),
        ] {
            let mut data = raw();
            data[offset] = value;
            assert!(validate(&data, 64, 32).is_err());
        }
    }

    #[test]
    fn count_tiles_and_validate_tile_part_boundaries() {
        let mut data = raw();
        data[24..32].copy_from_slice(&[0, 0, 0, 1, 0, 0, 0, 1]);
        assert_eq!(validate(&data, 64, 32).unwrap_err(), TOO_LARGE);
        let mut data = raw();
        let sot = position(&data, &[0xff, 0x90]);
        for index in [3, 5, 9, 10, 11] {
            data[sot + index] += 1;
            assert!(validate(&data, 64, 32).is_err());
            data[sot + index] -= 1;
        }
    }

    #[test]
    fn bound_the_header_data_copied_into_each_tile() {
        let mut data = raw();
        let sot = position(&data, &[0xff, 0x90]);
        let mut segment = vec![0xff, 0x5f];
        segment.extend((MAX_TILE_PARAMETERS as u16).to_be_bytes());
        segment.resize(MAX_TILE_PARAMETERS + 2, 0);
        data.splice(sot..sot, segment);
        assert_eq!(validate(&data, 64, 32).unwrap_err(), TOO_LARGE);
    }

    #[test]
    fn metadata_honours_the_worker_deadline() {
        let data = jp2();
        budget::limited(usize::MAX, std::time::Duration::ZERO, || {
            assert_eq!(
                validate(&data, 64, 32).unwrap_err(),
                budget::checkpoint().unwrap_err()
            );
        });
    }
}
