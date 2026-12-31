//! The identities in the macOS Keychain, smart cards included. macOS signs, and asks for
//! permission or a PIN itself.

use std::sync::Arc;

use bear_pdf_core::certificate::{self, Algorithm, Identity, Sign};
use security_framework::identity::SecIdentity;
use security_framework::item::{ItemClass, ItemSearchOptions, Limit, Reference, SearchResult};
use security_framework::key::Algorithm as SecAlgorithm;

use crate::{Found, Search};

fn by_keychain(
    held: &SecIdentity,
    algorithm: Algorithm,
    message: &[u8],
) -> Result<Vec<u8>, String> {
    let algorithm = match algorithm {
        Algorithm::Rsa => SecAlgorithm::RSASignatureMessagePKCS1v15SHA256,
        Algorithm::P256 => SecAlgorithm::ECDSASignatureMessageX962SHA256,
        Algorithm::P384 => SecAlgorithm::ECDSASignatureMessageX962SHA384,
        Algorithm::Ed25519 => return Err("the Keychain has no Ed25519 keys to sign with".into()),
    };
    let key = held
        .private_key()
        .map_err(|e| format!("macOS would not open the private key ({e})"))?;
    key.create_signature(algorithm, message)
        .map_err(|e| format!("macOS would not sign ({e})"))
}

fn offer(held: SecIdentity) -> Option<Found> {
    let leaf = held.certificate().ok()?.to_der();
    let described = certificate::describe(&leaf)?;
    Some(Found {
        source: "Keychain",
        name: described.name,
        detail: format!("Issued by {} · until {}", described.issuer, described.until),
        secret: None,
        open: Box::new(move |_| {
            let chain = vec![leaf.clone()];
            let unsigned: Arc<Sign> = Arc::new(|_: &[u8]| Ok(Vec::new()));
            let identity = Identity::held(&chain, unsigned).map_err(|e| e.to_string())?;
            let (algorithm, held) = (identity.algorithm(), held.clone());
            let sign: Arc<Sign> =
                Arc::new(move |message: &[u8]| by_keychain(&held, algorithm, message));
            Identity::held(&chain, sign).map_err(|e| e.to_string())
        }),
    })
}

pub fn search(search: &mut Search) {
    let found = ItemSearchOptions::new()
        .class(ItemClass::identity())
        .load_refs(true)
        .limit(Limit::All)
        .search();
    let Ok(found) = found else {
        // An empty Keychain answers with an error as well.
        return;
    };
    for result in found {
        if let SearchResult::Ref(Reference::Identity(held)) = result {
            search.found.extend(offer(held));
        }
    }
}
