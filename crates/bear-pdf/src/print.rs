//! Sends a file to a printer.

#[cfg(unix)]
use bear_pdf_core::history::Bytes;

/// On Linux and other Unix systems the print service takes the PDF as it is.
#[cfg(unix)]
pub fn print(bytes: Bytes) -> Result<(), String> {
    use std::io::Write;
    use std::process::{Command, Stdio};

    let mut child = Command::new("lp")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Printing needs the “lp” command of CUPS: {e}"))?;
    if let Some(mut input) = child.stdin.take() {
        input.write_all(&bytes).map_err(|e| e.to_string())?;
    }
    let done = child.wait_with_output().map_err(|e| e.to_string())?;
    if done.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&done.stderr).trim().to_string())
    }
}

#[cfg(windows)]
pub use windows::print;

#[cfg(windows)]
mod windows;
