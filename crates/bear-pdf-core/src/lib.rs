//! The rules of Bear PDF: reading, drawing and changing PDF files without a window.
//!
//! Every change is a function from the file's bytes to new bytes ([`edit::apply`]), so undo,
//! recovery and saving only ever deal with whole files.

pub mod annotate;
mod appearance;
pub mod edit;
mod error;
pub mod forms;
pub mod geometry;
pub mod history;
mod images;
mod merge;
pub mod outline;
mod pages;
mod pdf;
mod redact;
pub mod render;
pub mod text;
pub mod textedit;

pub use error::{Error, Result};
pub use lopdf::{Document, ObjectId};
pub use pdf::load;
