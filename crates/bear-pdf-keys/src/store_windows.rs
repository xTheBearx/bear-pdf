//! The certificates Windows holds for the person, smart cards included. Windows signs, and
//! asks for a PIN itself where the key needs one.

use std::ptr::{null, null_mut};
use std::sync::Arc;

use bear_pdf_core::certificate::{self, Algorithm, Identity, Sign};
use sha2::{Digest, Sha256, Sha384};
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_PAD_PKCS1, BCRYPT_PKCS1_PADDING_INFO, BCRYPT_SHA256_ALGORITHM, CERT_CONTEXT,
    CRYPT_ACQUIRE_ONLY_NCRYPT_KEY_FLAG, CertCloseStore, CertEnumCertificatesInStore,
    CertOpenSystemStoreW, CryptAcquireCertificatePrivateKey, NCryptFreeObject, NCryptSignHash,
};

use crate::{Found, Search, der};

/// The certificates of one of the person's stores, as DER.
fn stored(store: &str) -> Vec<Vec<u8>> {
    let name: Vec<u16> = store.encode_utf16().chain([0]).collect();
    let mut found = Vec::new();
    // SAFETY: the name is zero-terminated, and each context is used only until it is
    // handed back to the next call, which frees it.
    unsafe {
        let handle = CertOpenSystemStoreW(0, name.as_ptr());
        if handle.is_null() {
            return found;
        }
        let mut context = CertEnumCertificatesInStore(handle, null());
        while !context.is_null() && found.len() < 1000 {
            let c: &CERT_CONTEXT = &*context;
            let bytes = std::slice::from_raw_parts(c.pbCertEncoded, c.cbCertEncoded as usize);
            found.push(bytes.to_vec());
            context = CertEnumCertificatesInStore(handle, context);
        }
        CertCloseStore(handle, 0);
    }
    found
}

/// Signs `digest` with the private key of the certificate at `context`.
///
/// # Safety
/// `context` must be a certificate context that is still held.
unsafe fn with_key(
    context: *const CERT_CONTEXT,
    algorithm: Algorithm,
    digest: &[u8],
) -> Result<Vec<u8>, String> {
    let (mut key, mut spec, mut free) = (0usize, 0u32, 0i32);
    // SAFETY: the caller holds the context, and the other pointers are to locals.
    let got = unsafe {
        CryptAcquireCertificatePrivateKey(
            context,
            CRYPT_ACQUIRE_ONLY_NCRYPT_KEY_FLAG,
            null(),
            &mut key,
            &mut spec,
            &mut free,
        )
    };
    if got == 0 {
        return Err("Windows would not open the private key".to_string());
    }
    let padding = BCRYPT_PKCS1_PADDING_INFO {
        pszAlgId: BCRYPT_SHA256_ALGORITHM,
    };
    let (info, flags) = match algorithm {
        Algorithm::Rsa => ((&raw const padding).cast(), BCRYPT_PAD_PKCS1),
        _ => (null(), 0),
    };
    let mut signature = vec![0u8; 1024];
    let mut length = 0u32;
    // SAFETY: the buffers are as long as the lengths given with them.
    let status = unsafe {
        NCryptSignHash(
            key,
            info,
            digest.as_ptr(),
            digest.len() as u32,
            signature.as_mut_ptr(),
            signature.len() as u32,
            &mut length,
            flags,
        )
    };
    if free != 0 {
        // SAFETY: the key was handed to us to free.
        unsafe { NCryptFreeObject(key) };
    }
    if status != 0 {
        return Err(format!("Windows would not sign (error {status:#x})"));
    }
    signature.truncate(length as usize);
    Ok(signature)
}

/// Finds the certificate again and signs with it.
fn by_windows(wanted: &[u8], algorithm: Algorithm, message: &[u8]) -> Result<Vec<u8>, String> {
    let digest = match algorithm {
        Algorithm::Rsa | Algorithm::P256 => Sha256::digest(message).to_vec(),
        Algorithm::P384 => Sha384::digest(message).to_vec(),
        Algorithm::Ed25519 => return Err("Windows has no Ed25519 keys to sign with".into()),
    };
    let name: Vec<u16> = "MY\0".encode_utf16().collect();
    let gone = || "the certificate is no longer there".to_string();
    // SAFETY: as in `stored`; the context is used before the store is closed.
    let signature = unsafe {
        let handle = CertOpenSystemStoreW(0, name.as_ptr());
        if handle.is_null() {
            return Err(gone());
        }
        let mut context = CertEnumCertificatesInStore(handle, null_mut());
        let mut signed = Err(gone());
        while !context.is_null() {
            let c: &CERT_CONTEXT = &*context;
            let bytes = std::slice::from_raw_parts(c.pbCertEncoded, c.cbCertEncoded as usize);
            if bytes == wanted {
                signed = with_key(context, algorithm, &digest);
                // Leaving the walk early, the context is ours to free.
                windows_sys::Win32::Security::Cryptography::CertFreeCertificateContext(context);
                break;
            }
            context = CertEnumCertificatesInStore(handle, context);
        }
        CertCloseStore(handle, 0);
        signed
    }?;
    Ok(match algorithm {
        Algorithm::Rsa => signature,
        _ => {
            let (r, s) = signature.split_at(signature.len() / 2);
            der::ecdsa(r, s)
        }
    })
}

fn offer(leaf: &[u8], pool: &[Vec<u8>]) -> Option<Found> {
    let described = certificate::describe(leaf)?;
    let chain = certificate::chain(leaf, pool);
    let leaf = leaf.to_vec();
    Some(Found {
        source: "Windows",
        name: described.name,
        detail: format!("Issued by {} · until {}", described.issuer, described.until),
        secret: None,
        open: Box::new(move |_| {
            let unsigned: Arc<Sign> = Arc::new(|_: &[u8]| Ok(Vec::new()));
            let identity = Identity::held(&chain, unsigned).map_err(|e| e.to_string())?;
            let (algorithm, leaf) = (identity.algorithm(), leaf.clone());
            let sign: Arc<Sign> =
                Arc::new(move |message: &[u8]| by_windows(&leaf, algorithm, message));
            Identity::held(&chain, sign).map_err(|e| e.to_string())
        }),
    })
}

pub fn search(search: &mut Search) {
    let mut pool = stored("CA");
    pool.extend(stored("ROOT"));
    let offered = stored("MY");
    search
        .found
        .extend(offered.iter().filter_map(|leaf| offer(leaf, &pool)));
}
