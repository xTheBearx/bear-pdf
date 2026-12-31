//! Passwords: opening a protected file, and protecting one with AES-256.

use std::collections::BTreeMap;
use std::sync::Arc;

pub use lopdf::Permissions;
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{Document, EncryptionState, EncryptionVersion, Object, StringFormat};
use rand::Rng;

use crate::pdf::save;
use crate::render::Source;
use crate::{Error, Result};

/// What a password lets a reader do, in the groups that are offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Right {
    Print,
    Copy,
    Change,
}

impl Right {
    pub const ALL: [Right; 3] = [Right::Print, Right::Copy, Right::Change];

    fn flags(self) -> Permissions {
        match self {
            Right::Print => Permissions::PRINTABLE | Permissions::PRINTABLE_IN_HIGH_QUALITY,
            Right::Copy => Permissions::COPYABLE,
            Right::Change => {
                Permissions::MODIFIABLE
                    | Permissions::ANNOTABLE
                    | Permissions::FILLABLE
                    | Permissions::ASSEMBLABLE
            }
        }
    }
}

/// How a file is protected when saved.
#[derive(Debug, Clone)]
pub struct Protection {
    /// Opens the file.
    pub password: String,
    /// Lifts the limits. None where the file had limits and only its opening password is
    /// known: the limits are then kept, under a password that nobody has.
    pub owner: Option<String>,
    pub permissions: Permissions,
}

impl Protection {
    /// A password with no limits.
    pub fn new(password: &str) -> Self {
        Self {
            password: password.to_string(),
            owner: Some(password.to_string()),
            permissions: Permissions::all(),
        }
    }

    pub fn allows(&self, right: Right) -> bool {
        self.permissions.intersects(right.flags())
    }

    pub fn set(&mut self, right: Right, allowed: bool) {
        self.permissions.set(right.flags(), allowed);
    }

    pub fn limited(&self) -> bool {
        !Right::ALL.iter().all(|&r| self.allows(r))
    }
}

/// How a protected file that `password` opens was protected, to save it the same way.
pub fn opened(bytes: &[u8], password: &str) -> Protection {
    let mut found = Protection::new(password);
    let options = lopdf::LoadOptions::with_password(password);
    let Ok(doc) = Document::load_mem_with_options(bytes, options) else {
        return found;
    };
    if let Some(state) = &doc.encryption_state {
        found.permissions = state.permissions();
    }
    let owns =
        Document::load_mem(bytes).is_ok_and(|d| d.authenticate_owner_password(password).is_ok());
    if found.limited() && !owns {
        found.owner = None;
    }
    found
}

fn random_password() -> String {
    let mut bytes = [0u8; 24];
    rand::rng().fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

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

/// The file's bytes protected so that it opens only with a password.
pub fn protect(bytes: &[u8], protection: &Protection) -> Result<Vec<u8>> {
    let password = protection.password.as_str();
    if password.is_empty() {
        return Err(Error::Refused("Type a password first."));
    }
    let owner = protection.owner.clone().unwrap_or_else(random_password);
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
        owner_password: &owner,
        user_password: password,
        permissions: protection.permissions,
    })?;
    doc.version = "2.0".to_string();
    doc.encrypt(&state)?;
    let mut out = Vec::new();
    doc.save_to(&mut out)?;
    Ok(out)
}
