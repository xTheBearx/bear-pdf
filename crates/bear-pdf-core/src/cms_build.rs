//! The detached CMS signature that goes inside a PDF.

use cms::cert::{CertificateChoices, IssuerAndSerialNumber};
use cms::content_info::{CmsVersion, ContentInfo};
use cms::signed_data::{
    CertificateSet, EncapsulatedContentInfo, SignedData, SignerIdentifier, SignerInfo, SignerInfos,
};
use der::asn1::{ObjectIdentifier, OctetString, SetOfVec};
use der::{Any, Decode, Encode, Tag};
use x509_cert::attr::Attribute;
use x509_cert::spki::AlgorithmIdentifierOwned;

use crate::certificate::{Algorithm, Identity};
use crate::timestamp::{self, Stamper};
use crate::{Error, Result};

pub const DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.1");
pub const SIGNED_DATA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.7.2");
pub const CONTENT_TYPE: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.3");
pub const MESSAGE_DIGEST: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.4");
const SHA256: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.1");
const RSA: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
const ECDSA_SHA256: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.2");
const ECDSA_SHA384: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.10045.4.3.3");
const ED25519: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.101.112");
const SHA384: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.2");
const SHA512: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.2.3");

fn failed<E>(_: E) -> Error {
    Error::Refused("The signature could not be put together.")
}

fn attribute(oid: ObjectIdentifier, value: Any) -> Result<Attribute> {
    Ok(Attribute {
        oid,
        values: SetOfVec::try_from(vec![value]).map_err(failed)?,
    })
}

/// The names a signature goes by, for the kind of key that made it.
fn algorithms(algorithm: Algorithm) -> (ObjectIdentifier, AlgorithmIdentifierOwned) {
    let named = |oid, parameters| AlgorithmIdentifierOwned { oid, parameters };
    match algorithm {
        Algorithm::Rsa => (SHA256, named(RSA, Some(Any::null()))),
        Algorithm::P256 => (SHA256, named(ECDSA_SHA256, None)),
        Algorithm::P384 => (SHA384, named(ECDSA_SHA384, None)),
        Algorithm::Ed25519 => (SHA512, named(ED25519, None)),
    }
}

fn signer(identity: &Identity, content: &[u8]) -> Result<SignerInfo> {
    let digest = identity.algorithm().hash().of(content);
    let digest = Any::new(Tag::OctetString, digest).map_err(failed)?;
    let attributes = SetOfVec::try_from(vec![
        attribute(CONTENT_TYPE, Any::from(DATA))?,
        attribute(MESSAGE_DIGEST, digest)?,
    ])
    .map_err(failed)?;
    let signature = identity.sign(&attributes.to_der().map_err(failed)?)?;
    let certificate = identity.chain[0].tbs_certificate();
    let (digest_oid, signature_algorithm) = algorithms(identity.algorithm());
    Ok(SignerInfo {
        version: CmsVersion::V1,
        sid: SignerIdentifier::IssuerAndSerialNumber(IssuerAndSerialNumber {
            issuer: certificate.issuer().clone(),
            serial_number: certificate.serial_number().clone(),
        }),
        digest_alg: AlgorithmIdentifierOwned {
            oid: digest_oid,
            parameters: None,
        },
        signed_attrs: Some(attributes),
        signature_algorithm,
        signature: OctetString::new(signature).map_err(failed)?,
        unsigned_attrs: None,
    })
}

const TIME_STAMP: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.16.2.14");

/// The DER of a signature over `content`, which is not itself included.
pub fn detached(identity: &Identity, content: &[u8], stamper: Option<&Stamper>) -> Result<Vec<u8>> {
    let mut signer = signer(identity, content)?;
    if let Some(stamper) = stamper {
        let token = timestamp::fetch(stamper, signer.signature.as_bytes())?;
        let token = Any::from_der(&token).map_err(failed)?;
        let stamped = vec![attribute(TIME_STAMP, token)?];
        signer.unsigned_attrs = Some(SetOfVec::try_from(stamped).map_err(failed)?);
    }
    let certificates = identity
        .chain
        .iter()
        .cloned()
        .map(CertificateChoices::Certificate)
        .collect::<Vec<_>>();
    let data = SignedData {
        version: CmsVersion::V1,
        digest_algorithms: SetOfVec::try_from(vec![signer.digest_alg.clone()]).map_err(failed)?,
        encap_content_info: EncapsulatedContentInfo {
            econtent_type: DATA,
            econtent: None,
        },
        certificates: Some(CertificateSet(
            SetOfVec::try_from(certificates).map_err(failed)?,
        )),
        crls: None,
        signer_infos: SignerInfos(SetOfVec::try_from(vec![signer]).map_err(failed)?),
    };
    let info = ContentInfo {
        content_type: SIGNED_DATA,
        content: Any::from_der(&data.to_der().map_err(failed)?).map_err(failed)?,
    };
    info.to_der().map_err(failed)
}
