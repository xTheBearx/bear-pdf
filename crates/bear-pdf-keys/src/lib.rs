//! Finds the keys a person can sign with that are not in a certificate file: their git
//! identity's SSH key, the certificates the system holds, and smart cards and tokens. The
//! private key stays where it is; it is only asked to sign.

pub mod create;
pub mod der;
pub mod git;
pub mod ssh;
#[cfg(target_os = "macos")]
mod store_macos;
#[cfg(windows)]
mod store_windows;
pub mod token;

use bear_pdf_core::certificate::Identity;

/// Where keys are looked for.
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// A smart card or token driver (a PKCS #11 library) to use besides the usual ones.
    pub driver: String,
}

/// Opens a key for signing, given its PIN or passphrase, or nothing.
type Open = dyn Fn(&str) -> Result<Identity, String> + Send + Sync;

/// A key that can be signed with.
pub struct Found {
    /// Where it is kept, in a word or two.
    pub source: &'static str,
    /// Whose it is.
    pub name: String,
    /// What tells it apart from others of that name.
    pub detail: String,
    /// What has to be typed before it signs, if anything does.
    pub secret: Option<&'static str>,
    open: Box<Open>,
}

impl std::fmt::Debug for Found {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Found({}: {})", self.source, self.name)
    }
}

impl Found {
    pub fn open(&self, secret: &str) -> Result<Identity, String> {
        (self.open)(secret)
    }
}

/// The keys found, and a line for each place that could not be looked in.
#[derive(Debug, Default)]
pub struct Search {
    pub found: Vec<Found>,
    pub notes: Vec<String>,
    /// The name and address git has.
    pub name: String,
    pub email: String,
}

#[cfg(target_os = "macos")]
use store_macos as store;
#[cfg(windows)]
use store_windows as store;

/// Looks everywhere. This can take a moment: cards are read and programs are asked.
pub fn search(places: &Places) -> Search {
    let mut search = Search::default();
    let git = git::Settings::read();
    #[cfg(any(windows, target_os = "macos"))]
    store::search(&mut search);
    token::search(places, &mut search);
    git::search(&git, &mut search);
    (search.name, search.email) = (git.name, git.email);
    search
}
