//! Keeps a copy of unsaved work, to be offered back after a crash.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

use bear_pdf_core::protect;
use bear_pdf_core::protect::Protection;

use crate::jobs::write_safely;

#[cfg(test)]
fn folder() -> Option<PathBuf> {
    use std::sync::LazyLock;
    use std::time::{SystemTime, UNIX_EPOCH};

    static ROOT: LazyLock<PathBuf> = LazyLock::new(|| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let name = format!("bear-pdf-recovery-tests-{}", now.as_nanos());
        std::env::temp_dir().join(name)
    });
    Some(ROOT.clone())
}

#[cfg(not(test))]
fn folder() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("bear-pdf").join("recovery"))
}

fn slot(path: &Path) -> Option<PathBuf> {
    let mut hasher = DefaultHasher::new();
    path.hash(&mut hasher);
    Some(folder()?.join(format!("{:016x}", hasher.finish())))
}

/// Records the unsaved version of the file at `path`, protected as the file itself is.
pub fn keep(path: &Path, bytes: &[u8], password: Option<&Protection>) -> std::io::Result<()> {
    let Some(slot) = slot(path) else {
        return Ok(());
    };
    if let Some(parent) = slot.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match password {
        Some(password) => {
            let locked = protect::protect(bytes, password).map_err(std::io::Error::other)?;
            write_safely(&slot.with_extension("pdf"), &locked)?;
        }
        None => write_safely(&slot.with_extension("pdf"), bytes)?,
    }
    write_safely(
        &slot.with_extension("path"),
        path.to_string_lossy().as_bytes(),
    )
}

/// Forgets the copy, once the file is saved or the changes given up.
pub fn drop_copy(path: &Path) {
    if let Some(slot) = slot(path) {
        for kind in ["pdf", "path"] {
            // Usually there is nothing to remove.
            let _ = std::fs::remove_file(slot.with_extension(kind));
        }
    }
}

/// Work left over from an earlier run: the file it belongs to and the copy.
pub fn left_over() -> Vec<(PathBuf, PathBuf)> {
    let Some(entries) = folder().and_then(|f| std::fs::read_dir(f).ok()) else {
        return Vec::new();
    };
    entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "path"))
        .filter_map(|p| {
            let original = PathBuf::from(std::fs::read_to_string(&p).ok()?);
            let copy = p.with_extension("pdf");
            copy.exists().then_some((original, copy))
        })
        .collect()
}
