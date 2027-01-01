//! Looks for a newer release and installs it, only when the person asks.

pub(crate) mod fetch;
mod install;
mod publisher;

pub use install::{Step, start_successor, succeed};

use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed};

use install::Kind;

/// Where a person can get every release.
pub const PAGE: &str = "https://github.com/xTheBearx/bear-pdf/releases/latest";
const FILES: &str = "https://github.com/xTheBearx/bear-pdf/releases/download";

/// A problem, in words for the person at the window.
pub type Result<T> = std::result::Result<T, String>;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version([u32; 3]);

impl Version {
    pub fn current() -> Self {
        Self::parse(env!("CARGO_PKG_VERSION")).unwrap_or(Self([0; 3]))
    }

    /// Exactly three plain numbers, because they become part of file names.
    fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.');
        let mut number = || {
            let part = parts.next()?;
            let plain = part.bytes().all(|b| b.is_ascii_digit());
            let short = part == "0" || !part.starts_with('0');
            (plain && short).then(|| part.parse().ok()).flatten()
        };
        let version = [number()?, number()?, number()?];
        parts.next().is_none().then_some(Self(version))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

/// The file that updates this copy of the program.
#[derive(Clone, PartialEq, Debug)]
pub struct Package {
    kind: Kind,
    name: String,
    hash: [u8; 32],
}

#[derive(Clone, PartialEq, Debug)]
pub struct Release {
    pub version: Version,
    /// None if this copy was not installed in a way that can be updated.
    pub package: Option<Package>,
}

/// How far the job is, and whether it is still wanted.
#[derive(Default)]
pub struct Progress {
    pub done: AtomicU64,
    /// 0 until it is known.
    pub total: AtomicU64,
    phase: AtomicU8,
}

impl Progress {
    const DOWNLOADING: u8 = 0;
    const CANCELLED: u8 = 1;
    const INSTALLING: u8 = 2;

    pub fn installing(&self) -> bool {
        self.phase.load(Relaxed) == Self::INSTALLING
    }

    fn cancelled(&self) -> bool {
        self.phase.load(Relaxed) == Self::CANCELLED
    }

    /// Exactly one of Cancel and the installer can claim the completed file.
    /// The phase is the entire decision, independent of byte counters.
    pub fn cancel(&self) -> bool {
        self.phase
            .compare_exchange(Self::DOWNLOADING, Self::CANCELLED, Relaxed, Relaxed)
            .is_ok()
    }

    fn begin_install(&self) -> Result<()> {
        self.phase
            .compare_exchange(Self::DOWNLOADING, Self::INSTALLING, Relaxed, Relaxed)
            .map(|_| ())
            .map_err(|_| fetch::CANCELLED.into())
    }
}

fn parse_hash(hex: &str) -> Option<[u8; 32]> {
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut hash = [0; 32];
    for (i, byte) in hash.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(hash)
}

/// Finds the file in a list as `sha256sum` writes it.
fn package(sums: &str, version: Version, kind: Kind) -> Result<Package> {
    let name = kind.file_name(version);
    let mut lines = sums.lines().filter_map(|line| line.split_once("  "));
    let hash = lines
        .find(|(_, file)| *file == name)
        .and_then(|(hash, _)| parse_hash(hash))
        .ok_or("The latest release has no file for this system.")?;
    Ok(Package { kind, name, hash })
}

/// The address of the latest release's page ends with its version.
fn version_of(page: &str) -> Result<Version> {
    page.rsplit_once("/releases/tag/v")
        .and_then(|(_, version)| Version::parse(version))
        .ok_or_else(|| "The latest release has no clear version.".into())
}

/// None if there is nothing newer.
pub fn check() -> Result<Option<Release>> {
    let web = fetch::Web::new();
    // The release page leads to the newest one. GitHub's own interface for programs
    // answers each address only a few times an hour.
    let version = version_of(&web.destination(PAGE)?)?;
    if version <= Version::current() {
        return Ok(None);
    }
    let package = match Kind::find() {
        None => None,
        Some(kind) => {
            let url = format!("{FILES}/v{version}/SHA256SUMS");
            let sums = web.read(&url)?;
            let sig = web.read(&format!("{url}.sig"))?;
            let verified = publisher::checked(&sums, &sig, version)
                .ok_or("Could not verify the update publisher or file list.")?;
            Some(package(verified, version, kind)?)
        }
    };
    Ok(Some(Release { version, package }))
}

/// Where an update is downloaded to. Only updates are kept in it.
fn folder() -> Result<PathBuf> {
    let base = crate::diagnostics::folder().ok_or(fetch::UNSAVED)?;
    Ok(base.join("update"))
}

/// Removes an earlier update. It can still be in use, so failing is fine.
pub fn clean_up() {
    if let Ok(folder) = folder() {
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// Everything after the person agreed: fetches the release's file and installs it.
pub fn run(release: &Release, progress: &Progress) -> Result<Step> {
    let package = release
        .package
        .as_ref()
        .ok_or("There is nothing to install.")?;
    let folder = folder()?;
    clean_up();
    std::fs::create_dir_all(&folder).map_err(|_| fetch::UNSAVED)?;
    let file = folder.join(&package.name);
    let url = format!("{FILES}/v{}/{}", release.version, package.name);
    fetch::Web::new().save(&url, &package.hash, &file, progress)?;
    progress.begin_install()?;
    package.kind.clone().install(release.version, &file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_at_the_end_of_a_download_and_install_are_mutually_exclusive() {
        let cancelled = Progress::default();
        assert!(cancelled.cancel());
        assert_eq!(cancelled.begin_install(), Err(fetch::CANCELLED.into()));
        assert!(cancelled.cancelled());
        assert!(!cancelled.installing());

        let installed = Progress::default();
        installed.begin_install().unwrap();
        assert!(!installed.cancel());
        assert!(!installed.cancelled());
        assert!(installed.installing());
    }

    #[test]
    fn only_plain_versions_are_understood() {
        let v = Version::parse;
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        for bad in [
            "",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.2.3-rc1",
            "1.2.3/..",
            "1..3",
        ] {
            assert_eq!(v(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_version_comes_from_the_page_of_the_release() {
        let page = |end| format!("https://github.com/a/b/releases{end}");
        assert_eq!(version_of(&page("/tag/v0.5.0")), Ok(Version([0, 5, 0])));
        for bad in ["", "/latest", "/tag/0.5.0", "/tag/v0.5.0/x"] {
            assert!(version_of(&page(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_file_needs_its_own_checksum() {
        let version = Version([0, 5, 0]);
        let name = Kind::Deb.file_name(version);
        let find = |sums: &str| package(sums, version, Kind::Deb);
        let hash = "0a".repeat(32);
        let other = format!("{}  other.deb\n", "0b".repeat(32));
        let found = find(&format!("{other}{hash}  {name}\n")).unwrap();
        assert_eq!((found.hash, found.name), ([10; 32], name.clone()));
        for bad in [other, format!("0a  {name}"), format!("{hash}  {name}.old")] {
            assert!(find(&bad).is_err(), "{bad}");
        }
    }
}
