//! The rules of Bear PDF: reading, drawing and changing PDF files without a window.
//!
//! Every change is a function from the file's bytes to new bytes ([`edit::apply`]), so undo,
//! recovery and saving only ever deal with whole files.

pub mod annotate;
mod appearance;
pub use appearance::win_ansi;
pub use lettering::writable;
pub mod batch;
pub mod certificate;
mod cms_build;
pub mod compare;
pub mod compress;
pub mod details;
pub mod edit;
pub mod editable;
mod error;
pub mod export;
pub mod fields;
pub mod forms;
pub mod geometry;
pub mod history;
mod images;
pub mod inspect;
pub mod lettering;
pub mod links;
mod markup;
mod merge;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
mod ocr;
pub mod outline;
pub mod page_index;
mod pages;
mod paging;
mod pdf;
pub mod pictures;
pub mod protect;
pub mod publish;
mod redact;
pub mod render;
pub mod revisions;
pub mod scale;
pub mod shape;
mod sign;
pub mod split;
pub mod stamping;
pub mod text;
pub mod textedit;
pub mod timestamp;
pub mod trust;
pub mod verify;

/// Told how much of a long job is done; answering `false` stops it.
pub type Step<'a> = &'a dyn Fn(usize, usize) -> bool;

pub use error::{Error, Result};
pub use lopdf::{Document, ObjectId};
pub use pdf::{MOBILE_STREAM_BYTES, load, load_mobile};
