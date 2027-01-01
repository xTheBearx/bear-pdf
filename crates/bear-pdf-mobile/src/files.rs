//! Private import, export and recovery paths supplied only by the native hosts.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;

pub(super) fn read(path: &Path) -> Result<Vec<u8>, String> {
    let limit = super::session::MAX_BYTES as u64;
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|_| "Could not read the selected PDF.")?;
    if bytes.len() as u64 > limit {
        return Err("Choose a PDF of 32 MiB or less.".into());
    }
    Ok(bytes)
}

pub(super) fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let new_file = File::create_new(path);
    let mut file = new_file.map_err(|_| "Could not create a private copy.")?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|_| "Could not write the PDF. Check storage.".into())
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
    unlink(path)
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
