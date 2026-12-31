//! A short log of what went wrong, kept on this computer. Only the kind of operation and of
//! failure are written: never file names, contents or passwords.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_BYTES: u64 = 256 * 1024;

/// Where the log is kept.
pub fn folder() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join("bear-pdf"))
}

/// Adds a line to the log. A log that cannot be written is left: a full disk can also be
/// what is being reported.
pub fn record(operation: &str, reason: &str) {
    if cfg!(test) {
        return;
    }
    if let Some(folder) = folder() {
        let time = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let line = format!("{time}  {operation}  {}", short(reason));
        let _ = fs::create_dir_all(&folder).and_then(|()| append(&folder, &line, MAX_BYTES));
    }
}

fn short(reason: &str) -> String {
    reason
        .chars()
        .filter(|c| !c.is_control())
        .take(160)
        .collect()
}

/// Adds to the log, keeping it and the one before it under `limit` bytes each.
fn append(folder: &Path, line: &str, limit: u64) -> io::Result<()> {
    let path = folder.join("diagnostics.log");
    if let Ok(info) = path.symlink_metadata() {
        if !info.is_file() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        if info.len() + line.len() as u64 + 1 > limit {
            fs::rename(&path, folder.join("diagnostics.old.log"))?;
        }
    }
    let mut options = fs::OpenOptions::new();
    options.create(true).append(true);
    writeln!(options.open(path)?, "{line}")
}

/// Writes down where the program failed, should it ever stop on its own.
pub fn watch_for_panics() {
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let place = info.location().map(ToString::to_string);
        record("stopped", &place.unwrap_or_default());
        usual(info);
    }));
}

/// Shows the log's folder in the system's file manager.
pub fn open() -> io::Result<()> {
    let folder = folder().ok_or(io::ErrorKind::NotFound)?;
    fs::create_dir_all(&folder)?;
    show(&[folder.as_os_str()])
}

/// Shows the folder a file or folder is in; on a Mac, with the file picked out.
pub fn reveal(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        show(&[path.as_os_str()])
    } else if cfg!(target_os = "macos") {
        show(&["-R".as_ref(), path.as_os_str()])
    } else {
        let folder = path.parent().ok_or(io::ErrorKind::NotFound)?;
        show(&[folder.as_os_str()])
    }
}

fn show(arguments: &[&std::ffi::OsStr]) -> io::Result<()> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = std::process::Command::new(program)
        .args(arguments)
        .spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_current_and_previous_log_are_kept() {
        let folder = std::env::temp_dir().join(format!("bear-pdf-log-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        for word in ["first", "second", "third"] {
            append(&folder, word, 8).unwrap();
        }
        let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap();
        assert_eq!(read("diagnostics.old.log"), "second\n");
        assert_eq!(read("diagnostics.log"), "third\n");
        fs::remove_dir_all(folder).unwrap();
    }
}
