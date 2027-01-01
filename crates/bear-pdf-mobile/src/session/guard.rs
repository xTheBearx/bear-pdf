//! Checks incoming PDF files and identifies signed documents.

use bear_pdf_core::{inspect, load, verify};

use super::MAX_BYTES;

pub(super) fn check_size(size: usize) -> Result<(), String> {
    if size > MAX_BYTES {
        return Err("Use a PDF of 32 MiB or less on this device.".into());
    }
    Ok(())
}

/// Run on the host's serial worker. This does not spawn the desktop helper.
pub(super) fn check(bytes: &[u8]) -> Result<bool, String> {
    check_size(bytes.len())?;
    inspect::inspect(bytes.to_vec(), None).map_err(|e| e.to_string())?;
    // load also rejects encrypted files that have an empty opening password.
    let reason = "Mobile requires a readable, unprotected PDF. Try desktop.";
    let doc = load(bytes).map_err(|_| reason)?;
    Ok(!verify::signatures(&doc, bytes).is_empty())
}
