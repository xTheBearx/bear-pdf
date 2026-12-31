//! One action done to many files, and many files joined into one.

use std::sync::Arc;

use crate::compress::{self, Level};
use crate::edit::{self, Edit};
use crate::protect::Protection;
use crate::{Result, Step, protect};

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Compress(Level),
    Recognise,
    Protect(String),
    Unprotect(String),
    Rotate(i64),
}

impl Action {
    /// What is added to the name of a file the action was done to.
    pub fn suffix(&self) -> &'static str {
        match self {
            Action::Compress(_) => "smaller",
            Action::Recognise => "text",
            Action::Protect(_) => "protected",
            Action::Unprotect(_) => "unprotected",
            Action::Rotate(_) => "rotated",
        }
    }
}

/// The new bytes of one file.
pub fn run(bytes: Vec<u8>, action: &Action, step: Step) -> Result<Vec<u8>> {
    let bytes = Arc::new(bytes);
    match action {
        Action::Compress(level) => compress::compress(&bytes, *level),
        Action::Recognise => edit::apply_watched(&bytes, &Edit::Recognise, step),
        Action::Protect(password) => protect::protect(&bytes, &Protection::new(password)),
        Action::Unprotect(password) => protect::unlock(&bytes, password),
        Action::Rotate(degrees) => {
            let pages = crate::render::Source::new(bytes.clone())?.page_count();
            let edit = Edit::Rotate {
                pages: (0..pages).collect(),
                degrees: *degrees,
            };
            edit::apply(&bytes, &edit)
        }
    }
}

/// The pages of all the files, in order, as one file.
pub fn join(files: Vec<Vec<u8>>) -> Result<Vec<u8>> {
    let mut files = files.into_iter();
    let mut out = Arc::new(files.next().unwrap_or_default());
    for data in files {
        let edit = Edit::Insert {
            data: Arc::new(data),
            at: usize::MAX,
        };
        out = Arc::new(edit::apply(&out, &edit)?);
    }
    Ok(Arc::unwrap_or_clone(out))
}
