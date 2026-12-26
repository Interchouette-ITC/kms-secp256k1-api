//! Local RAW / DIGEST verification for allowlisted ECDSA profiles.

use crate::KmsError;
use crate::services::signing_profile::{GenericMessageType, SigningProfile};
use k256::ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
use k256::pkcs8::{DecodePublicKey, EncodePublicKey};
use p521::ecdsa::signature::hazmat::{
    PrehashSigner as P521PrehashSigner, PrehashVerifier as P521PrehashVerifier,
};
use p521::elliptic_curve::sec1::ToEncodedPoint;
use p521::pkcs8::{DecodePublicKey as _, EncodePublicKey as _};
use sha2::{Digest, Sha256, Sha512};

/// Verify a DER signature with the profile public key (SPKI DER).
///
/// # Errors
///
/// Returns [`KmsError::InvalidSigningInput`] when the key or signature cannot be parsed,
/// or [`KmsError::UnsupportedProfile`] when the profile is disabled.
pub fn verify_local(
    profile: SigningProfile,
    public_key_spki: &[u8],
    message: &[u8],
    message_type: GenericMessageType,
    signature_der: &[u8],
) -> crate::Result<bool> {
    profile.ensure_enabled()?;
    profile.validate_message(message, message_type)?;
    match profile {
        SigningProfile::Secp256k1 => {
            verify_secp256k1(public_key_spki, message, message_type, signature_der)
        }
        SigningProfile::P521 => verify_p521(public_key_spki, message, message_type, signature_der),
        SigningProfile::MlDsa65 => Err(KmsError::UnsupportedProfile {
            profile: profile.as_str().to_string(),
            reason: crate::services::signing_profile::ML_DSA_65_UNSUPPORTED_REASON.into(),
        }),
    }
}

fn digest_for(
    profile: SigningProfile,
    message: &[u8],
    message_type: GenericMessageType,
) -> Vec<u8> {
    match (profile, message_type) {
        (_, GenericMessageType::Digest) => message.to_vec(),
        (SigningProfile::P521, GenericMessageType::Raw) => Sha512::digest(message).to_vec(),
        (_, GenericMessageType::Raw) => Sha256::digest(message).to_vec(),
    }
}

fn verify_secp256k1(
    public_key_spki: &[u8],
    message: &[u8],
    message_type: GenericMessageType,
    signature_der: &[u8],
) -> crate::Result<bool> {
    let verifying_key = k256::ecdsa::VerifyingKey::from_public_key_der(public_key_spki)
        .map_err(|e| KmsError::InvalidSigningInput(format!("invalid secp256k1 SPKI: {e}")))?;
    let signature = k256::ecdsa::Signature::from_der(signature_der).map_err(|e| {
        KmsError::InvalidSigningInput(format!("invalid secp256k1 DER signature: {e}"))
    })?;
    let digest = digest_for(SigningProfile::Secp256k1, message, message_type);
    Ok(verifying_key.verify_prehash(&digest, &signature).is_ok())
}

fn verify_p521(
    public_key_spki: &[u8],
    message: &[u8],
    message_type: GenericMessageType,
    signature_der: &[u8],
) -> crate::Result<bool> {
    let public_key = p521::PublicKey::from_public_key_der(public_key_spki)
        .map_err(|e| KmsError::InvalidSigningInput(format!("invalid P-521 SPKI: {e}")))?;
    let verifying_key =
        p521::ecdsa::VerifyingKey::from_encoded_point(&public_key.to_encoded_point(false))
            .map_err(|e| KmsError::InvalidSigningInput(format!("invalid P-521 public key: {e}")))?;
    let signature = p521::ecdsa::Signature::from_der(signature_der)
        .map_err(|e| KmsError::InvalidSigningInput(format!("invalid P-521 DER signature: {e}")))?;
    let digest = digest_for(SigningProfile::P521, message, message_type);
    Ok(verifying_key.verify_prehash(&digest, &signature).is_ok())
}

/// Sign with a secp256k1 key. Used by the in-memory mock.
///
/// # Errors
///
/// Returns [`KmsError::SigningFailed`] when signing fails.
pub fn sign_secp256k1(
    signing_key: &k256::ecdsa::SigningKey,
    message: &[u8],
    message_type: GenericMessageType,
) -> crate::Result<Vec<u8>> {
    let digest = digest_for(SigningProfile::Secp256k1, message, message_type);
    let signature: k256::ecdsa::Signature = signing_key
        .sign_prehash(&digest)
        .map_err(|e| KmsError::SigningFailed(e.to_string()))?;
    Ok(signature.to_der().as_bytes().to_vec())
}

/// Sign with a P-521 key. Used by the in-memory mock.
///
/// # Errors
///
/// Returns [`KmsError::SigningFailed`] when signing fails.
pub fn sign_p521(
    signing_key: &p521::ecdsa::SigningKey,
    message: &[u8],
    message_type: GenericMessageType,
) -> crate::Result<Vec<u8>> {
    let digest = digest_for(SigningProfile::P521, message, message_type);
    let signature: p521::ecdsa::Signature = signing_key
        .sign_prehash(&digest)
        .map_err(|e| KmsError::SigningFailed(e.to_string()))?;
    Ok(signature.to_der().as_bytes().to_vec())
}

/// SPKI DER for a secp256k1 verifying key.
///
/// # Errors
///
/// Returns [`KmsError::Crypto`] when encoding fails.
pub fn secp256k1_spki(signing_key: &k256::ecdsa::SigningKey) -> crate::Result<Vec<u8>> {
    signing_key
        .verifying_key()
        .to_public_key_der()
        .map(|der| der.as_bytes().to_vec())
        .map_err(|e| KmsError::Crypto(format!("secp256k1 SPKI encode failed: {e}")))
}

/// SPKI DER for a P-521 verifying key.
///
/// # Errors
///
/// Returns [`KmsError::Crypto`] when encoding fails.
pub fn p521_spki(signing_key: &p521::ecdsa::SigningKey) -> crate::Result<Vec<u8>> {
    let verifying_key = p521::ecdsa::VerifyingKey::from(signing_key);
    let public_key =
        p521::PublicKey::from_sec1_bytes(verifying_key.to_encoded_point(false).as_bytes())
            .map_err(|e| KmsError::Crypto(format!("P-521 public key encode failed: {e}")))?;
    public_key
        .to_public_key_der()
        .map(|der| der.as_bytes().to_vec())
        .map_err(|e| KmsError::Crypto(format!("P-521 SPKI encode failed: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use k256::elliptic_curve::Generate;

    #[test]
    fn p521_raw_roundtrip_and_wrong_key() {
        let signing_key =
            p521::ecdsa::SigningKey::random(&mut p521::elliptic_curve::rand_core::OsRng);
        let other = p521::ecdsa::SigningKey::random(&mut p521::elliptic_curve::rand_core::OsRng);
        let spki = p521_spki(&signing_key).unwrap();
        let other_spki = p521_spki(&other).unwrap();
        let message = b"p521-raw-message";
        let signature = sign_p521(&signing_key, message, GenericMessageType::Raw).unwrap();

        assert!(
            verify_local(
                SigningProfile::P521,
                &spki,
                message,
                GenericMessageType::Raw,
                &signature
            )
            .unwrap()
        );
        assert!(
            !verify_local(
                SigningProfile::P521,
                &other_spki,
                message,
                GenericMessageType::Raw,
                &signature
            )
            .unwrap()
        );
        assert!(
            !verify_local(
                SigningProfile::P521,
                &spki,
                b"altered",
                GenericMessageType::Raw,
                &signature
            )
            .unwrap()
        );
    }

    #[test]
    fn secp256k1_digest_roundtrip() {
        let signing_key = k256::ecdsa::SigningKey::generate();
        let spki = secp256k1_spki(&signing_key).unwrap();
        let digest = [7u8; 32];
        let signature = sign_secp256k1(&signing_key, &digest, GenericMessageType::Digest).unwrap();
        assert!(
            verify_local(
                SigningProfile::Secp256k1,
                &spki,
                &digest,
                GenericMessageType::Digest,
                &signature
            )
            .unwrap()
        );
    }
}
