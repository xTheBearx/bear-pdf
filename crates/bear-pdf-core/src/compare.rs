//! Finds changes to words, whole pages and the way pages look.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use similar::{Algorithm, DiffOp, capture_diff_slices};

use crate::geometry::Rect;
use crate::render::Source;
use crate::text;
use crate::{Error, Result, Step};

/// A change to words, to whole pages or to how a page looks.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub kind: Kind,
    /// The page in the older file for [`Kind::Removed`], else in the newer one.
    pub page: usize,
    pub words: String,
    pub boxes: Vec<Rect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Removed,
    Added,
    Looks,
}

/// Whole-page changes have no word boxes to highlight.
fn whole_page(kind: Kind, page: usize) -> Change {
    let words = match kind {
        Kind::Added | Kind::Removed => "Entire page",
        Kind::Looks => "Pictures, drawings or layout differ",
    };
    Change {
        kind,
        page,
        words: words.to_string(),
        boxes: Vec::new(),
    }
}

struct Word {
    page: usize,
    text: String,
    rect: Rect,
}

fn words(source: &Source, go_on: &dyn Fn(usize) -> bool) -> Result<Vec<Word>> {
    let mut out: Vec<Word> = Vec::new();
    for page in 0..source.page_count() {
        if !go_on(page) {
            return Err(Error::Cancelled);
        }
        for line in text::lines(text::letters(source, page)?) {
            let mut open = false;
            for letter in line.letters {
                if letter.text.trim().is_empty() {
                    open = false;
                } else if let (true, Some(word)) = (open, out.last_mut()) {
                    word.text.push_str(&letter.text);
                    word.rect = word.rect.union(&letter.rect);
                } else {
                    out.push(Word {
                        page,
                        text: letter.text,
                        rect: letter.rect,
                    });
                    open = true;
                }
            }
        }
    }
    Ok(out)
}

/// One change for each page the run of words touches.
fn run(words: &[Word], kind: Kind) -> Vec<Change> {
    words
        .chunk_by(|a, b| a.page == b.page)
        .map(|part| Change {
            kind,
            page: part[0].page,
            words: part
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" "),
            boxes: part.iter().map(|w| w.rect).collect(),
        })
        .collect()
}

fn word_changes(old: &[Word], new: &[Word]) -> Vec<Change> {
    let a: Vec<&str> = old.iter().map(|w| w.text.as_str()).collect();
    let b: Vec<&str> = new.iter().map(|w| w.text.as_str()).collect();
    let mut out = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, &a, &b) {
        if matches!(op, DiffOp::Equal { .. }) {
            continue;
        }
        out.extend(run(&old[op.old_range()], Kind::Removed));
        out.extend(run(&new[op.new_range()], Kind::Added));
    }
    out
}

/// Keep only the fingerprint of each drawing so a long scan does not have to
/// fit in memory as pixels. Matching pages anchor the runs between edits.
fn fingerprints(source: &Source, go_on: &dyn Fn(usize) -> bool) -> Result<Vec<u64>> {
    let mut hashes = Vec::with_capacity(source.page_count());
    for page in 0..source.page_count() {
        if !go_on(page) {
            return Err(Error::Cancelled);
        }
        let image = source.render(page, 0.5)?;
        let mut hash = DefaultHasher::new();
        (image.width, image.height, image.rgba).hash(&mut hash);
        hashes.push(hash.finish());
    }
    Ok(hashes)
}

/// Equal-length versions keep the usual page-by-page comparison. Otherwise
/// align on unchanged pages so an insertion need not change every later page.
fn align(old: &Source, new: &Source, go_on: &dyn Fn(usize) -> bool) -> Result<Vec<DiffOp>> {
    if old.page_count() == new.page_count() {
        return Ok(vec![DiffOp::Replace {
            old_index: 0,
            old_len: old.page_count(),
            new_index: 0,
            new_len: new.page_count(),
        }]);
    }
    let a = fingerprints(old, go_on)?;
    let b = fingerprints(new, &|page| go_on(a.len() + page))?;
    Ok(capture_diff_slices(Algorithm::Myers, &a, &b))
}

/// Whether two pages drawn small differ by more than noise.
fn look_differs(old: &Source, before: usize, new: &Source, after: usize) -> Result<bool> {
    let (a, b) = (old.render(before, 0.5)?, new.render(after, 0.5)?);
    if (a.width, a.height) != (b.width, b.height) {
        return Ok(true);
    }
    let unlike = a
        .rgba
        .iter()
        .zip(&b.rgba)
        .filter(|(x, y)| x.abs_diff(**y) > 24);
    Ok(unlike.count() > a.rgba.len() / 2000)
}

/// Pair edited pages in order between matching runs. Extra pages on either
/// side are insertions or removals, including blank pages with no words.
fn page_changes(
    (old, new): (&Source, &Source),
    aligned: Vec<DiffOp>,
    changes: &mut Vec<Change>,
    go_on: &dyn Fn(usize) -> bool,
) -> Result<()> {
    let words: HashSet<_> = changes.iter().map(|c| (c.kind, c.page)).collect();
    for op in aligned {
        let mut before = op.old_range();
        for b in op.new_range() {
            if !go_on(b) {
                return Err(Error::Cancelled);
            }
            let Some(a) = before.next() else {
                changes.push(whole_page(Kind::Added, b));
                continue;
            };
            if !matches!(op, DiffOp::Equal { .. })
                && !words.contains(&(Kind::Removed, a))
                && !words.contains(&(Kind::Added, b))
                && look_differs(old, a, new, b)?
            {
                changes.push(whole_page(Kind::Looks, b));
            }
        }
        changes.extend(before.map(|p| whole_page(Kind::Removed, p)));
    }
    Ok(())
}

/// Compares two PDF files, returning changes in page order. A false response
/// from `step` cancels it. Errors reading or drawing a page propagate.
pub fn compare(old: &Arc<Vec<u8>>, new: &Arc<Vec<u8>>, step: Step) -> Result<Vec<Change>> {
    let (old, new) = (Source::new(old.clone())?, Source::new(new.clone())?);
    let (first, second) = (old.page_count(), new.page_count());
    let reading = first + second;
    let matching = if first == second { 0 } else { reading };
    let total = reading + matching + second;
    let older = words(&old, &|page| step(page, total))?;
    let newer = words(&new, &|page| step(first + page, total))?;
    let mut changes = word_changes(&older, &newer);
    let aligned = align(&old, &new, &|page| step(reading + page, total))?;
    let go_on = |page| step(reading + matching + page, total);
    page_changes((&old, &new), aligned, &mut changes, &go_on)?;
    changes.sort_by_key(|c| c.page);
    Ok(changes)
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::{GrayImage, ImageFormat, Luma};

    use super::*;

    /// Scanned pages of the same size with different amounts of ink.
    fn scan(shades: &[u8]) -> Arc<Vec<u8>> {
        let pictures: Vec<_> = shades
            .iter()
            .map(|&shade| {
                let picture = GrayImage::from_pixel(64, 64, Luma([shade]));
                let mut bytes = Cursor::new(Vec::new());
                picture.write_to(&mut bytes, ImageFormat::Png).unwrap();
                bytes.into_inner()
            })
            .collect();
        Arc::new(crate::pictures::to_pdf(&pictures).unwrap())
    }

    #[test]
    fn inserted_blank_page_does_not_change_the_following_scans() {
        let short = scan(&[0, 80, 160]);
        let long = scan(&[0, 255, 80, 160]);
        let forward = compare(&short, &long, &|_, _| true).unwrap();
        let backward = compare(&long, &short, &|_, _| true).unwrap();
        assert_eq!(forward, [whole_page(Kind::Added, 1)]);
        assert_eq!(backward, [whole_page(Kind::Removed, 1)]);
    }

    #[test]
    fn changed_picture_is_found_even_after_the_page_numbers_shift() {
        let short = scan(&[0, 80, 160]);
        let long = scan(&[0, 255, 80, 220]);
        let changes = compare(&short, &long, &|_, _| true).unwrap();
        assert_eq!(
            changes,
            [whole_page(Kind::Added, 1), whole_page(Kind::Looks, 3)]
        );
        let changes = compare(&long, &short, &|_, _| true).unwrap();
        assert_eq!(
            changes,
            [whole_page(Kind::Removed, 1), whole_page(Kind::Looks, 2)]
        );
    }

    #[test]
    fn page_matching_honours_cancellation() {
        let short = scan(&[0]);
        let long = scan(&[0, 255]);
        for stop in [3, 4, 6, 7] {
            let result = compare(&short, &long, &|done, _| done < stop);
            assert!(matches!(result, Err(Error::Cancelled)));
        }
    }
}
