//! Private import, export and recovery paths supplied only by the native hosts.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

// Provider metadata is only a label. Keep paths, control characters and
// directional overrides out of the header and the proposed copy name.
pub(super) fn display_name(name: Option<&str>) -> &str {
    let forbidden =
        |c: char| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    name.and_then(|s| s.rsplit(['/', '\\']).next())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('.') && s.len() <= 200)
        .filter(|s| !s.contains(forbidden))
        .unwrap_or("Document.pdf")
}

fn input(path: &Path) -> Result<(File, usize), String> {
    let limit = super::session::MAX_BYTES as u64;
    let file = File::open(path).map_err(|_| "Could not read this PDF.")?;
    let size = file
        .metadata()
        .map_err(|_| "Could not read the PDF size.")?
        .len();
    if size > limit {
        return Err("Choose a PDF of 32 MiB or less.".into());
    }
    Ok((file, size as usize))
}

// All inputs are private staged copies. Never parse a partial transfer or
// let a file growing after stat cause an unbudgeted allocation.
pub(super) fn read(path: &Path) -> Result<Vec<u8>, String> {
    let (mut file, size) = input(path)?;
    crate::budget::reserve(size)?;
    let mut bytes = vec![0; size];
    file.read_exact(&mut bytes)
        .map_err(|_| "Could not read this PDF.")?;
    finish_read(&mut file)?;
    Ok(bytes)
}

fn finish_read(file: &mut File) -> Result<(), String> {
    if file.read(&mut [0]).ok() != Some(0) {
        return Err("The PDF changed while reading.".into());
    }
    crate::budget::checkpoint()
}

fn create_copy(
    path: &Path,
    write: impl FnOnce(&mut File) -> Result<(), String>,
) -> Result<(), String> {
    let mut file = File::create_new(path).map_err(|_| "Could not create a private copy.")?;
    let result = write(&mut file).and_then(|()| {
        file.sync_all()
            .map_err(|_| "Could not finish the PDF. Check storage.".into())
    });
    if result.is_err() {
        drop(file);
        let _ = unlink(path);
    }
    result
}

pub(super) fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    create_copy(path, |file| {
        file.write_all(bytes)
            .map_err(|_| "Could not write the PDF. Check storage.".into())
    })
}

// A quarantined draft must be exportable even when memory pressure
// prevented recovery. Stream it without parsing or loading it all at once.
pub(super) fn copy_draft(draft: &Path, path: &Path) -> Result<(), String> {
    let (mut file, mut remaining) = input(draft)?;
    create_copy(path, |out| {
        let mut buffer = [0; 16 * 1024];
        while remaining != 0 {
            crate::budget::checkpoint()?;
            let count = remaining.min(buffer.len());
            file.read_exact(&mut buffer[..count])
                .map_err(|_| "Could not read the recovery copy.")?;
            out.write_all(&buffer[..count])
                .map_err(|_| "Could not write the PDF. Check storage.")?;
            remaining -= count;
        }
        finish_read(&mut file)
    })
}

pub(super) fn has_draft(draft: &Path) -> Result<bool, String> {
    draft
        .try_exists()
        .map_err(|_| "Could not check for a recovery copy.".into())
}

pub(super) fn replace(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let stage = path.with_extension("partial");
    unlink(&stage)?;
    let result = write_new(&stage, bytes).and_then(|()| {
        let renamed = fs::rename(&stage, path);
        renamed.map_err(|_| "Could not replace recovery.".into())
    });
    if result.is_err() {
        let _ = unlink(&stage);
    }
    result
}

pub(super) fn remove(path: &Path) -> Result<(), String> {
    cleanup(path)?;
    unlink(path)?;
    clear_attempt(path)
}

pub(super) fn cleanup(path: &Path) -> Result<(), String> {
    unlink(&path.with_extension("partial"))
}

fn unlink(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err("Could not remove the previous recovery copy.".into()),
    }
}

// A crash or failed check leaves the marker alongside the untouched draft.
// Start never parses a draft. Only a successful page display releases it.
pub(super) fn blocked(draft: &Path) -> bool {
    draft.with_extension("attempt").try_exists().unwrap_or(true)
}

pub(super) fn begin_attempt(draft: &Path) -> Result<(), String> {
    if !draft.is_file() {
        return Err("The recovery copy is unavailable.".into());
    }
    write_new(&draft.with_extension("attempt"), b"recovering")
        .map_err(|_| "Recovery paused. Save the unopened draft.".into())
}

pub(super) fn clear_attempt(draft: &Path) -> Result<(), String> {
    unlink(&draft.with_extension("attempt"))
}
