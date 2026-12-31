//! Which pages go into each part when one file is split into several.

use crate::{Error, Result};

const HOW: &str = "Write page numbers and ranges with commas between them, such as 1-3, 4-6, 9.";

/// Parts of `size` pages each; the last may be shorter.
pub fn every(size: usize, count: usize) -> Result<Vec<Vec<usize>>> {
    if size == 0 {
        return Err(Error::Refused("A part needs at least one page."));
    }
    let pages: Vec<usize> = (0..count).collect();
    Ok(pages.chunks(size).map(<[usize]>::to_vec).collect())
}

fn number(text: &str, count: usize) -> Result<usize> {
    let n: usize = text.trim().parse().map_err(|_| Error::Refused(HOW))?;
    if n == 0 || n > count {
        return Err(Error::NoSuchPage(n));
    }
    Ok(n)
}

/// One part for each range as a person writes them, with pages counted from 1.
pub fn ranges(text: &str, count: usize) -> Result<Vec<Vec<usize>>> {
    let mut parts = Vec::new();
    for range in text.split(',').filter(|r| !r.trim().is_empty()) {
        let (first, last) = range.split_once('-').unwrap_or((range, range));
        let (first, last) = (number(first, count)?, number(last, count)?);
        if first > last {
            return Err(Error::Refused(HOW));
        }
        parts.push((first - 1..last).collect());
    }
    if parts.is_empty() {
        return Err(Error::Refused(HOW));
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_hold_the_pages_asked_for() {
        assert_eq!(every(2, 3).unwrap(), [vec![0, 1], vec![2]]);
        assert_eq!(ranges("2-3, 1,", 3).unwrap(), [vec![1, 2], vec![0]]);
        for wrong in ["", "4", "0-1", "3-2", "a", "1-2-3"] {
            assert!(ranges(wrong, 3).is_err(), "{wrong}");
        }
        assert!(every(0, 3).is_err());
    }
}
