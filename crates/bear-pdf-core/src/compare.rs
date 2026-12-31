//! Finds what differs between two files: the words added and removed, and pages whose
//! pictures or drawings changed while their words did not.

use std::sync::Arc;

use similar::{Algorithm, DiffOp, capture_diff_slices};

use crate::geometry::Rect;
use crate::render::Source;
use crate::text;
use crate::{Error, Result, Step};

/// Words that stand in one file and not the other, or a page that looks different.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub kind: Kind,
    /// The page in the older file for [`Kind::Removed`], else in the newer one.
    pub page: usize,
    pub words: String,
    pub boxes: Vec<Rect>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Removed,
    Added,
    Looks,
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

/// Whether two pages drawn small differ by more than noise.
fn look_differs(old: &Source, new: &Source, page: usize) -> Result<bool> {
    let (a, b) = (old.render(page, 0.5)?, new.render(page, 0.5)?);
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

/// What changed from the file `old` to the file `new`.
pub fn compare(old: &Arc<Vec<u8>>, new: &Arc<Vec<u8>>, step: Step) -> Result<Vec<Change>> {
    let (old, new) = (Source::new(old.clone())?, Source::new(new.clone())?);
    // The pages of both files are read, then those of the new one are looked at.
    let (first, second) = (old.page_count(), new.page_count());
    let total = first + 2 * second;
    let older = words(&old, &|page| step(page, total))?;
    let newer = words(&new, &|page| step(first + page, total))?;
    let mut changes = word_changes(&older, &newer);
    if old.page_count() == new.page_count() {
        for page in 0..new.page_count() {
            if !step(first + second + page, total) {
                return Err(Error::Cancelled);
            }
            let has_words = changes.iter().any(|c| c.page == page);
            if !has_words && look_differs(&old, &new, page)? {
                changes.push(Change {
                    kind: Kind::Looks,
                    page,
                    words: "Pictures, drawings or layout differ".to_string(),
                    boxes: Vec::new(),
                });
            }
        }
    }
    changes.sort_by_key(|c| c.page);
    Ok(changes)
}
