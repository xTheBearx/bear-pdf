//! The ways an operation on a PDF can fail, worded for the person using the program.

/// Why an operation could not be done. The messages are shown as they are.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("This file could not be read as a PDF: {0}")]
    Unreadable(String),
    #[error("This file is encrypted. It can be read but not changed.")]
    Encrypted,
    #[error("There is no page {0} in this file.")]
    NoSuchPage(usize),
    #[error("A file needs at least one page.")]
    LastPage,
    #[error("The letters {0} cannot be written with this font.")]
    Letters(String),
    #[error("The time server did not stamp the signature: {0}.")]
    TimeServer(String),
    #[error("Signing failed: {0}.")]
    Key(String),
    #[error("This text cannot be changed: {0}.")]
    NotEditable(&'static str),
    #[error("{0}")]
    Refused(&'static str),
    #[error("Cancelled.")]
    Cancelled,
    #[error("The picture could not be read: {0}")]
    Image(#[from] image::ImageError),
    #[error("The PDF could not be changed: {0}")]
    Change(#[from] lopdf::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
