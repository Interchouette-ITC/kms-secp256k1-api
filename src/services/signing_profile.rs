//! Allowlisted signing profiles resolved from KMS key metadata.
//!
//! Profiles bind a KMS key spec to a signing algorithm, digest length, and
//! encodings. Callers may name a profile, but sign and verify always use the
//! profile derived from the key itself.

use crate::KmsError;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Public name for the default chain profile.
pub const PROFILE_SECP256K1: &str = "secp256k1";
/// Public name for the NIST P-521 profile.
pub const PROFILE_P521: &str = "p521";
/// Public name for the ML-DSA-65 profile (recognized, not enabled).
pub const PROFILE_ML_DSA_65: &str = "ml-dsa-65";

/// Why ML-DSA-65 stays disabled on the pinned `LocalStack` image.
pub const ML_DSA_65_UNSUPPORTED_REASON: &str = "ML-DSA-65 (ML_DSA_65 / ML_DSA_SHAKE_256) is not supported on pinned LocalStack 4.14.0: CreateKey returns UnsupportedOperationException. The profile remains an extension point until a backend accepts that key spec.";

/// Allowlisted signing profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
pub enum SigningProfile {
    /// `ECC_SECG_P256K1` + `ECDSA_SHA_256`. Default for chain keys.
    #[serde(
        rename = "secp256k1",
        alias = "ECC_SECG_P256K1",
        alias = "ecdsa-sha-256"
    )]
    Secp256k1,
    /// `ECC_NIST_P521` + `ECDSA_SHA_512`.
    #[serde(rename = "p521", alias = "ECC_NIST_P521", alias = "ecdsa-sha-512")]
    P521,
    /// `ML_DSA_65` + `ML_DSA_SHAKE_256`. Recognized and rejected until a backend supports it.
    #[serde(rename = "ml-dsa-65", alias = "ML_DSA_65", alias = "ml_dsa_65")]
    MlDsa65,
}

/// KMS message type for generic sign and verify.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "UPPERCASE")]
pub enum GenericMessageType {
    /// KMS hashes the message with the profile digest.
    #[default]
    Raw,
    /// Caller supplies a digest of the profile length.
    Digest,
}

/// Static metadata for one allowlisted profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
pub struct SigningProfileInfo {
    /// Client-facing profile name.
    pub name: &'static str,
    /// AWS KMS key spec.
    pub key_spec: &'static str,
    /// AWS KMS signing algorithm.
    pub signing_algorithm: &'static str,
    /// Digest length in bytes when `message_type` is `DIGEST`.
    pub digest_len: usize,
    /// Public-key encoding returned by generic key creation.
    pub public_key_encoding: &'static str,
    /// Signature encoding returned by generic sign.
    pub signature_encoding: &'static str,
    /// Whether create / sign / verify are enabled.
    pub enabled: bool,
    /// Extra notes, including backend gaps.
    pub notes: &'static str,
}

impl SigningProfile {
    /// Default chain profile.
    #[must_use]
    pub const fn default_chain() -> Self {
        Self::Secp256k1
    }

    /// Client-facing profile name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Secp256k1 => PROFILE_SECP256K1,
            Self::P521 => PROFILE_P521,
            Self::MlDsa65 => PROFILE_ML_DSA_65,
        }
    }

    /// AWS KMS key spec string.
    #[must_use]
    pub const fn key_spec(self) -> &'static str {
        match self {
            Self::Secp256k1 => "ECC_SECG_P256K1",
            Self::P521 => "ECC_NIST_P521",
            Self::MlDsa65 => "ML_DSA_65",
        }
    }

    /// AWS KMS signing algorithm string.
    #[must_use]
    pub const fn signing_algorithm(self) -> &'static str {
        match self {
            Self::Secp256k1 => "ECDSA_SHA_256",
            Self::P521 => "ECDSA_SHA_512",
            Self::MlDsa65 => "ML_DSA_SHAKE_256",
        }
    }

    /// Required digest length for `DIGEST` messages.
    #[must_use]
    pub const fn digest_len(self) -> usize {
        match self {
            Self::Secp256k1 => 32,
            Self::P521 | Self::MlDsa65 => 64,
        }
    }

    /// Whether this profile can be created and used.
    #[must_use]
    pub const fn is_enabled(self) -> bool {
        matches!(self, Self::Secp256k1 | Self::P521)
    }

    /// Whether chain adapters may use this profile.
    #[must_use]
    pub const fn allowed_for_chain(self) -> bool {
        matches!(self, Self::Secp256k1)
    }

    /// Parse a client profile name or KMS key spec / algorithm alias.
    ///
    /// # Errors
    ///
    /// Returns [`KmsError::UnsupportedProfile`] when the name is not allowlisted.
    pub fn parse(name: &str) -> crate::Result<Self> {
        match name.trim() {
            "" | PROFILE_SECP256K1 | "ECC_SECG_P256K1" | "ecdsa-sha-256" | "ECDSA_SHA_256" => {
                Ok(Self::Secp256k1)
            }
            PROFILE_P521 | "p-521" | "ECC_NIST_P521" | "ecdsa-sha-512" | "ECDSA_SHA_512" => {
                Ok(Self::P521)
            }
            PROFILE_ML_DSA_65 | "ml_dsa_65" | "ML_DSA_65" | "ML_DSA_SHAKE_256" => Ok(Self::MlDsa65),
            other => Err(KmsError::UnsupportedProfile {
                profile: other.to_string(),
                reason: "profile is not on the allowlist (secp256k1, p521; ml-dsa-65 is recognized but disabled)".into(),
            }),
        }
    }

    /// Resolve a profile from an AWS KMS key spec string.
    ///
    /// # Errors
    ///
    /// Returns [`KmsError::UnsupportedProfile`] when the spec is not allowlisted.
    pub fn from_key_spec(key_spec: &str) -> crate::Result<Self> {
        match key_spec {
            "ECC_SECG_P256K1" => Ok(Self::Secp256k1),
            "ECC_NIST_P521" => Ok(Self::P521),
            "ML_DSA_65" => Ok(Self::MlDsa65),
            other => Err(KmsError::UnsupportedProfile {
                profile: other.to_string(),
                reason: "key spec is not an allowlisted signing profile".into(),
            }),
        }
    }

    /// Reject disabled profiles before create or sign.
    ///
    /// # Errors
    ///
    /// Returns [`KmsError::UnsupportedProfile`] when the profile is disabled.
    pub fn ensure_enabled(self) -> crate::Result<Self> {
        if self.is_enabled() {
            Ok(self)
        } else {
            Err(KmsError::UnsupportedProfile {
                profile: self.as_str().to_string(),
                reason: ML_DSA_65_UNSUPPORTED_REASON.into(),
            })
        }
    }

    /// Reject a client-supplied profile that does not match key metadata.
    ///
    /// # Errors
    ///
    /// Returns [`KmsError::ProfileMismatch`] when `requested` differs from `self`.
    pub fn ensure_matches(self, requested: Option<&str>) -> crate::Result<()> {
        let Some(requested) = requested.map(str::trim).filter(|s| !s.is_empty()) else {
            return Ok(());
        };
        let requested_profile = Self::parse(requested)?;
        if requested_profile == self {
            Ok(())
        } else {
            Err(KmsError::ProfileMismatch {
                expected: self.as_str().to_string(),
                requested: requested_profile.as_str().to_string(),
            })
        }
    }

    /// Chain adapters only accept secp256k1 keys.
    ///
    /// # Errors
    ///
    /// Returns [`KmsError::ChainProfileRejected`] for any other profile.
    pub fn ensure_chain_compatible(self) -> crate::Result<()> {
        if self.allowed_for_chain() {
            Ok(())
        } else {
            Err(KmsError::ChainProfileRejected {
                profile: self.as_str().to_string(),
            })
        }
    }

    /// Validate RAW or DIGEST bytes for this profile.
    ///
    /// # Errors
    ///
    /// Returns [`KmsError::InvalidSigningInput`] when a digest has the wrong length
    /// or the message is empty.
    pub fn validate_message(
        self,
        message: &[u8],
        message_type: GenericMessageType,
    ) -> crate::Result<()> {
        if message.is_empty() {
            return Err(KmsError::InvalidSigningInput(
                "message must not be empty".into(),
            ));
        }
        if message_type == GenericMessageType::Digest && message.len() != self.digest_len() {
            return Err(KmsError::InvalidSigningInput(format!(
                "{} DIGEST must be {} bytes, got {}",
                self.as_str(),
                self.digest_len(),
                message.len()
            )));
        }
        Ok(())
    }

    /// Catalog entry for this profile.
    #[must_use]
    pub const fn info(self) -> SigningProfileInfo {
        match self {
            Self::Secp256k1 => SigningProfileInfo {
                name: PROFILE_SECP256K1,
                key_spec: "ECC_SECG_P256K1",
                signing_algorithm: "ECDSA_SHA_256",
                digest_len: 32,
                public_key_encoding: "spki-der-base64",
                signature_encoding: "der-base64",
                enabled: true,
                notes: "Default chain profile. Legacy endpoints keep the 32-byte transaction-digest contract.",
            },
            Self::P521 => SigningProfileInfo {
                name: PROFILE_P521,
                key_spec: "ECC_NIST_P521",
                signing_algorithm: "ECDSA_SHA_512",
                digest_len: 64,
                public_key_encoding: "spki-der-base64",
                signature_encoding: "der-base64",
                enabled: true,
                notes: "Opt-in generic profile. RAW uses SHA-512; DIGEST must be 64 bytes.",
            },
            Self::MlDsa65 => SigningProfileInfo {
                name: PROFILE_ML_DSA_65,
                key_spec: "ML_DSA_65",
                signing_algorithm: "ML_DSA_SHAKE_256",
                digest_len: 64,
                public_key_encoding: "spki-der-base64",
                signature_encoding: "raw-base64",
                enabled: false,
                notes: ML_DSA_65_UNSUPPORTED_REASON,
            },
        }
    }
}

/// Allowlisted profiles, including the disabled ML-DSA-65 extension point.
#[must_use]
pub fn catalog() -> Vec<SigningProfileInfo> {
    vec![
        SigningProfile::Secp256k1.info(),
        SigningProfile::P521.info(),
        SigningProfile::MlDsa65.info(),
    ]
}

/// True when `key` looks like a KMS key id (UUID) rather than an alias.
#[must_use]
pub fn looks_like_key_id(key: &str) -> bool {
    let bytes = key.as_bytes();
    bytes.len() == 36
        && bytes[8] == b'-'
        && bytes[13] == b'-'
        && bytes[18] == b'-'
        && bytes[23] == b'-'
        && key.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Alias prefix used for generic (non-chain) keys.
pub const GENERIC_ALIAS_PREFIX: &str = "generic/";

/// Build the generic alias for a key id.
#[must_use]
pub fn generic_alias(key_id: &str) -> String {
    format!("{GENERIC_ALIAS_PREFIX}{key_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_aliases_and_default() {
        assert_eq!(
            SigningProfile::parse("").unwrap(),
            SigningProfile::Secp256k1
        );
        assert_eq!(
            SigningProfile::parse("secp256k1").unwrap(),
            SigningProfile::Secp256k1
        );
        assert_eq!(
            SigningProfile::parse("ECC_NIST_P521").unwrap(),
            SigningProfile::P521
        );
        assert_eq!(
            SigningProfile::parse("ml-dsa-65").unwrap(),
            SigningProfile::MlDsa65
        );
        assert!(SigningProfile::parse("rsa-2048").is_err());
    }

    #[test]
    fn ml_dsa_is_recognized_but_disabled() {
        let err = SigningProfile::MlDsa65.ensure_enabled().unwrap_err();
        assert!(err.to_string().contains("LocalStack 4.14.0"));
    }

    #[test]
    fn mismatch_is_rejected() {
        let err = SigningProfile::P521
            .ensure_matches(Some("secp256k1"))
            .unwrap_err();
        assert!(matches!(err, KmsError::ProfileMismatch { .. }));
    }

    #[test]
    fn digest_length_is_profile_specific() {
        assert!(
            SigningProfile::P521
                .validate_message(&[0u8; 64], GenericMessageType::Digest)
                .is_ok()
        );
        assert!(
            SigningProfile::P521
                .validate_message(&[0u8; 32], GenericMessageType::Digest)
                .is_err()
        );
        assert!(
            SigningProfile::Secp256k1
                .validate_message(&[0u8; 32], GenericMessageType::Digest)
                .is_ok()
        );
    }

    #[test]
    fn key_id_shape() {
        assert!(looks_like_key_id("123e4567-e89b-12d3-a456-426614174000"));
        assert!(!looks_like_key_id("generic/abc"));
    }
}
