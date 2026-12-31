//! Smart cards and tokens, through their PKCS #11 drivers: a library the card's maker or
//! OpenSC provides. The driver is loaded into the program, so only a known one, or one the
//! person names, is loaded.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use bear_pdf_core::certificate::{self, Algorithm, Identity, Sign};
use cryptoki::context::{CInitializeArgs, CInitializeFlags, Pkcs11};
use cryptoki::mechanism::Mechanism;
use cryptoki::object::{Attribute, AttributeType, ObjectClass, ObjectHandle};
use cryptoki::session::{Session, UserType};
use cryptoki::slot::Slot;
use cryptoki::types::AuthPin;
use sha2::{Digest, Sha256, Sha384};

use crate::{Found, Places, Search, der};

/// Where drivers are usually installed.
const USUAL: &[&str] = if cfg!(windows) {
    &[
        r"C:\Program Files\OpenSC Project\OpenSC\pkcs11\opensc-pkcs11.dll",
        r"C:\Program Files\Yubico\Yubico PIV Tool\bin\libykcs11.dll",
    ]
} else if cfg!(target_os = "macos") {
    &[
        "/Library/OpenSC/lib/opensc-pkcs11.so",
        "/usr/local/lib/libykcs11.dylib",
    ]
} else {
    &[
        "/usr/lib/x86_64-linux-gnu/opensc-pkcs11.so",
        "/usr/lib/aarch64-linux-gnu/opensc-pkcs11.so",
        "/usr/lib64/opensc-pkcs11.so",
        "/usr/lib/opensc-pkcs11.so",
        "/usr/lib/x86_64-linux-gnu/libykcs11.so",
    ]
};

/// A driver is started once and kept: starting one twice fails.
fn driver(path: &PathBuf) -> Result<Pkcs11, String> {
    static STARTED: OnceLock<Mutex<HashMap<PathBuf, Pkcs11>>> = OnceLock::new();
    let started = STARTED.get_or_init(Mutex::default);
    let mut started = started.lock().map_err(|_| "a driver failed".to_string())?;
    if let Some(found) = started.get(path) {
        return Ok(found.clone());
    }
    let failed = |e: cryptoki::error::Error| format!("its driver would not start ({e})");
    let library = Pkcs11::new(path).map_err(failed)?;
    let args = CInitializeArgs::new(CInitializeFlags::OS_LOCKING_OK);
    library.initialize(args).map_err(failed)?;
    started.insert(path.clone(), library.clone());
    Ok(library)
}

/// A certificate on a card, and the number that ties it to its key.
struct OnCard {
    id: Vec<u8>,
    der: Vec<u8>,
}

/// The certificates on a card, which can be read without its PIN.
fn certificates(session: &Session) -> Vec<OnCard> {
    let wanted = [Attribute::Class(ObjectClass::CERTIFICATE)];
    let objects = session.find_objects(&wanted).unwrap_or_default();
    let mut found = Vec::new();
    for object in objects.into_iter().take(64) {
        let asked = [AttributeType::Id, AttributeType::Value];
        let Ok(attributes) = session.get_attributes(object, &asked) else {
            continue;
        };
        let (mut id, mut der) = (Vec::new(), Vec::new());
        for attribute in attributes {
            match attribute {
                Attribute::Id(value) => id = value,
                Attribute::Value(value) => der = value,
                _ => {}
            }
        }
        found.push(OnCard { id, der });
    }
    found
}

/// Logs in and signs with the key numbered `id`.
fn by_card(
    library: &Pkcs11,
    slot: Slot,
    id: &[u8],
    algorithm: Algorithm,
    pin: &str,
    message: &[u8],
) -> Result<Vec<u8>, String> {
    let failed = |e: cryptoki::error::Error| format!("the card would not sign ({e})");
    let session = library.open_ro_session(slot).map_err(failed)?;
    let pin = AuthPin::new(pin.into());
    session
        .login(UserType::User, Some(&pin))
        .map_err(|e| format!("the card refused the PIN ({e})"))?;
    let wanted = [
        Attribute::Class(ObjectClass::PRIVATE_KEY),
        Attribute::Id(id.to_vec()),
    ];
    let key = session.find_objects(&wanted).map_err(failed)?;
    let key = *key
        .first()
        .ok_or("the card holds no key for this certificate")?;
    let signature = if asks_each_time(&session, key) {
        confirmed(&session, key, algorithm, &pin, message)?
    } else {
        let (mechanism, data) = match algorithm {
            Algorithm::Rsa => (Mechanism::Sha256RsaPkcs, message.to_vec()),
            Algorithm::P256 => (Mechanism::Ecdsa, Sha256::digest(message).to_vec()),
            Algorithm::P384 => (Mechanism::Ecdsa, Sha384::digest(message).to_vec()),
            Algorithm::Ed25519 => return Err("Ed25519 keys on cards are not supported".into()),
        };
        session.sign(&mechanism, key, &data).map_err(failed)?
    };
    Ok(match algorithm {
        Algorithm::Rsa => signature,
        _ => {
            let (r, s) = signature.split_at(signature.len() / 2);
            der::ecdsa(r, s)
        }
    })
}

/// Whether the key wants the PIN again for each signature, as signing keys on company and
/// government cards often do.
fn asks_each_time(session: &Session, key: ObjectHandle) -> bool {
    let asked = [AttributeType::AlwaysAuthenticate];
    let got = session.get_attributes(key, &asked).unwrap_or_default();
    got.iter()
        .any(|a| matches!(a, Attribute::AlwaysAuthenticate(true)))
}

/// Signs with such a key: the PIN is given between starting the signature and making it.
/// The card does the hashing, as only those ways can be done in the two steps this needs.
fn confirmed(
    session: &Session,
    key: ObjectHandle,
    algorithm: Algorithm,
    pin: &AuthPin,
    message: &[u8],
) -> Result<Vec<u8>, String> {
    let failed = |e: cryptoki::error::Error| format!("the card would not sign ({e})");
    let mechanism = match algorithm {
        Algorithm::Rsa => Mechanism::Sha256RsaPkcs,
        Algorithm::P256 => Mechanism::EcdsaSha256,
        Algorithm::P384 => Mechanism::EcdsaSha384,
        Algorithm::Ed25519 => return Err("Ed25519 keys on cards are not supported".into()),
    };
    session.sign_init(&mechanism, key).map_err(failed)?;
    session
        .login(UserType::ContextSpecific, Some(pin))
        .map_err(|e| format!("the card refused the PIN ({e})"))?;
    session.sign_update(message).map_err(failed)?;
    session.sign_final().map_err(failed)
}

fn offer(
    library: &Pkcs11,
    slot: Slot,
    card: &str,
    held: &OnCard,
    pool: &[Vec<u8>],
) -> Option<Found> {
    let described = certificate::describe(&held.der)?;
    let chain = certificate::chain(&held.der, pool);
    let (library, id) = (library.clone(), held.id.clone());
    Some(Found {
        source: "Smart card",
        name: described.name,
        detail: format!(
            "{card} · issued by {} · until {}",
            described.issuer, described.until
        ),
        secret: Some("Card PIN"),
        open: Box::new(move |pin: &str| {
            let (library, id, pin) = (library.clone(), id.clone(), pin.to_string());
            let unsigned: Arc<Sign> = Arc::new(|_: &[u8]| Ok(Vec::new()));
            let identity = Identity::held(&chain, unsigned).map_err(|e| e.to_string())?;
            let algorithm = identity.algorithm();
            let sign: Arc<Sign> = Arc::new(move |message: &[u8]| {
                by_card(&library, slot, &id, algorithm, &pin, message)
            });
            Identity::held(&chain, sign).map_err(|e| e.to_string())
        }),
    })
}

fn look(path: &PathBuf, search: &mut Search) -> Result<(), String> {
    let library = driver(path)?;
    let slots = library.get_slots_with_token();
    for slot in slots.map_err(|e| format!("its cards cannot be listed ({e})"))? {
        let Ok(session) = library.open_ro_session(slot) else {
            continue;
        };
        let card = library.get_token_info(slot);
        let card = card.map_or_else(|_| "card".to_string(), |t| t.label().trim().to_string());
        let held = certificates(&session);
        let pool: Vec<Vec<u8>> = held.iter().map(|c| c.der.clone()).collect();
        let offered = held
            .iter()
            .filter_map(|c| offer(&library, slot, &card, c, &pool));
        search.found.extend(offered);
    }
    Ok(())
}

pub fn search(places: &Places, search: &mut Search) {
    let named = places.driver.trim();
    let named = (!named.is_empty()).then(|| PathBuf::from(named));
    let usual = USUAL.iter().map(PathBuf::from).filter(|p| p.is_file());
    // The named driver first; else the first of the usual ones, as they share cards.
    let chosen = named.or_else(|| usual.into_iter().next());
    if let Some(path) = chosen
        && let Err(why) = look(&path, search)
    {
        search.notes.push(format!("Smart cards: {why}."));
    }
}
