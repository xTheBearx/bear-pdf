//! Asks a time server to stamp a signature. This is done only when an address has been
//! typed in, and only a fingerprint of the signature goes to it.

use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use bear_pdf_core::timestamp::Stamper;
use ureq::Agent;

use crate::update::fetch;

const PATIENCE: Duration = Duration::from_secs(20);
/// A stamp is a few thousand bytes; an answer far longer than that is not one.
const MOST: u64 = 256 * 1024;

fn ask(url: &str, request: &[u8]) -> Result<Vec<u8>, String> {
    let config = Agent::config_builder()
        .tls_config(fetch::tls())
        // The request goes where the person said and nowhere else.
        .max_redirects(0)
        .timeout_global(Some(PATIENCE))
        .build();
    let agent: Agent = config.into();
    let failed = |e: ureq::Error| format!("it could not be asked ({e})");
    let mut response = agent
        .post(url)
        .header("content-type", "application/timestamp-query")
        .send(request)
        .map_err(failed)?;
    let mut answer = Vec::new();
    let body = response.body_mut().as_reader();
    body.take(MOST)
        .read_to_end(&mut answer)
        .map_err(|_| "its answer was cut off".to_string())?;
    Ok(answer)
}

/// What to sign with a stamp from `address`; none if no address is given.
pub fn stamper(address: &str) -> Option<Stamper> {
    let url = address.trim().to_string();
    (!url.is_empty()).then(|| Stamper(Arc::new(move |request: &[u8]| ask(&url, request))))
}
