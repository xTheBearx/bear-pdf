//! Reads from GitHub over HTTPS, and from nowhere else.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;

use sha2::{Digest, Sha256};
use ureq::http::{Response, Uri};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, Body};

use super::{Progress, Result};

/// Checksums are about a kilobyte.
const MAX_TEXT: u64 = 1 << 16;
/// Far above any release.
const MAX_SIZE: u64 = 300 << 20;
const PATIENCE: Duration = Duration::from_secs(30);

pub const UNSAVED: &str = "Could not save the update. Check that the disk has free space.";
pub const CANCELLED: &str = "Cancelled.";
const WRONG: &str =
    "The downloaded file is not the released one, so it was not used. Try again later.";
const UNREACHED: &str = "Could not reach GitHub. Check your connection.";

/// GitHub keeps the files on other computers of its own.
fn allowed(url: &str) -> bool {
    let Ok(url) = url.parse::<Uri>() else {
        return false;
    };
    let host = url.host().unwrap_or_default();
    url.scheme_str() == Some("https")
        && url.port().is_none()
        && url.authority().is_some_and(|a| !a.as_str().contains('@'))
        && (host == "github.com" || host.ends_with(".githubusercontent.com"))
}

/// Windows and macOS bring their own TLS; elsewhere it is part of the program. Both trust
/// the certificates the system trusts.
pub(crate) fn tls() -> TlsConfig {
    let builder = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier);
    #[cfg(any(windows, target_os = "macos"))]
    let builder = builder.provider(ureq::tls::TlsProvider::NativeTls);
    // rustls prefers its other provider for its post-quantum keys, but that one cannot be
    // built for another system to check it. GitHub is reached with either.
    #[cfg(not(any(windows, target_os = "macos")))]
    #[allow(deprecated)]
    let builder = builder.unversioned_rustls_crypto_provider(std::sync::Arc::new(
        rustls::crypto::ring::default_provider(),
    ));
    builder.build()
}

pub struct Web(Agent);

impl Web {
    pub fn new() -> Self {
        let config = Agent::config_builder()
            .user_agent(concat!("bear-pdf/", env!("CARGO_PKG_VERSION")))
            .tls_config(tls())
            .https_only(true)
            // Each step is checked before it is followed.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .http_status_as_error(false)
            .timeout_connect(Some(PATIENCE))
            .timeout_recv_response(Some(PATIENCE))
            .timeout_recv_body(Some(Duration::from_secs(20 * 60)))
            .build();
        Self(config.into())
    }

    /// The answer at the end of the redirects, and its address.
    fn get(&self, url: &str) -> Result<(String, Response<Body>)> {
        let mut url = url.to_string();
        for _ in 0..6 {
            if !allowed(&url) {
                break;
            }
            let response = self.0.get(&url).call().map_err(|e| {
                crate::diagnostics::record("update", kind(&e));
                UNREACHED
            })?;
            let status = response.status();
            if status.is_redirection() {
                let next = response.headers().get("location");
                url = next.and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
                continue;
            }
            if !status.is_success() {
                let code = status.as_u16();
                return Err(format!(
                    "GitHub answered with error {code}. Try again later."
                ));
            }
            return Ok((url, response));
        }
        Err("GitHub sent the program elsewhere, so it stopped.".into())
    }

    /// Where a link leads in the end.
    pub fn destination(&self, url: &str) -> Result<String> {
        Ok(self.get(url)?.0)
    }

    pub fn read(&self, url: &str) -> Result<Vec<u8>> {
        let (_, mut response) = self.get(url)?;
        let mut text = Vec::new();
        let body = response.body_mut().as_reader();
        let read = body.take(MAX_TEXT + 1).read_to_end(&mut text);
        read.map_err(|_| UNREACHED)?;
        if text.len() as u64 > MAX_TEXT {
            return Err("GitHub sent too much. Try again later.".into());
        }
        Ok(text)
    }

    /// Leaves no file behind unless it is exactly the released one.
    pub fn save(&self, url: &str, hash: &[u8; 32], path: &Path, progress: &Progress) -> Result<()> {
        let (_, mut response) = self.get(url)?;
        let total = response.body().content_length().unwrap_or(0);
        progress.total.store(total, Relaxed);
        let file = File::create_new(path).map_err(|_| UNSAVED)?;
        let result = write(response.body_mut().as_reader(), file, hash, progress);
        if result.is_err() {
            let _ = std::fs::remove_file(path);
        }
        result
    }
}

fn write(mut from: impl Read, mut file: File, hash: &[u8; 32], progress: &Progress) -> Result<()> {
    let mut hasher = Sha256::new();
    let mut part = vec![0; 1 << 16];
    let mut size = 0;
    loop {
        if progress.cancelled.load(Relaxed) {
            return Err(CANCELLED.into());
        }
        let count = from
            .read(&mut part)
            .map_err(|_| "The download was interrupted. Try again.")?;
        if count == 0 {
            break;
        }
        size += count as u64;
        if size > MAX_SIZE {
            return Err(WRONG.into());
        }
        hasher.update(&part[..count]);
        file.write_all(&part[..count]).map_err(|_| UNSAVED)?;
        progress.done.store(size, Relaxed);
    }
    file.sync_all().map_err(|_| UNSAVED)?;
    if hasher.finalize().as_slice() != hash {
        return Err(WRONG.into());
    }
    Ok(())
}

fn kind(error: &ureq::Error) -> &'static str {
    match error {
        ureq::Error::Timeout(_) => "time ran out",
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => "could not connect",
        _ => "connection failed",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_github_over_https_is_read() {
        assert!(allowed("https://github.com/a/b"));
        assert!(allowed("https://objects.githubusercontent.com/x?y=1"));
        for bad in [
            "http://github.com/a",
            "https://github.com.example.org/a",
            "https://github.com:8443/a",
            "https://github.com@example.org/a",
            "/releases",
            "",
        ] {
            assert!(!allowed(bad), "{bad}");
        }
    }

    #[test]
    fn a_file_that_is_not_the_released_one_is_refused() {
        let path = std::env::temp_dir().join(format!("bear-pdf-sum-{}", std::process::id()));
        let hash: [u8; 32] = Sha256::digest(b"released").into();
        let file = || File::create(&path).unwrap();
        let progress = Progress::default();
        assert!(write(&b"released"[..], file(), &hash, &progress).is_ok());
        assert!(write(&b"changed"[..], file(), &hash, &progress).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
