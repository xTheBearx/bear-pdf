//! Passwords: opening a protected file, and protecting one with AES-256.

use std::collections::BTreeMap;
use std::sync::Arc;

use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{Document, EncryptionState, EncryptionVersion, Object, Permissions, StringFormat};
use rand::Rng;

use crate::pdf::save;
use crate::render::Source;
use crate::{Error, Result};

/// Whether the file cannot even be shown without a password.
pub fn needs_password(bytes: &Arc<Vec<u8>>) -> bool {
    Source::new(bytes.clone()).is_err()
        && Document::load_mem(bytes).map_or_else(
            |e| e.to_string().to_lowercase().contains("password"),
            |doc| doc.is_encrypted() || doc.was_encrypted(),
        )
}

/// The file's bytes without protection, given its password.
pub fn unlock(bytes: &[u8], password: &str) -> Result<Vec<u8>> {
    let options = lopdf::LoadOptions::with_password(password);
    let mut doc = Document::load_mem_with_options(bytes, options)
        .map_err(|_| Error::Refused("That is not the password of this file."))?;
    if doc.is_encrypted() {
        doc.decrypt(password)
            .map_err(|_| Error::Refused("That is not the password of this file."))?;
    }
    doc.encryption_state = None;
    save(doc)
}

/// The file's bytes protected so that it opens only with `password`.
pub fn protect(bytes: &[u8], password: &str) -> Result<Vec<u8>> {
    if password.is_empty() {
        return Err(Error::Refused("Type a password first."));
    }
    let mut doc = crate::pdf::load(bytes)?;
    let mut key = [0u8; 32];
    rand::rng().fill_bytes(&mut key);
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    // An encrypted file must name itself in its trailer.
    let mut id = [0u8; 16];
    rand::rng().fill_bytes(&mut id);
    let id = Object::String(id.to_vec(), StringFormat::Hexadecimal);
    doc.trailer.set("ID", vec![id.clone(), id]);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), filter)]),
        file_encryption_key: &key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: password,
        user_password: password,
        permissions: Permissions::all(),
    })?;
    doc.version = "2.0".to_string();
    doc.encrypt(&state)?;
    let mut out = Vec::new();
    doc.save_to(&mut out)?;
    Ok(out)
}
