//! Opt-in generic key creation, signing, and verification.

use crate::KmsError;
use crate::config::Config;
use crate::services::aws_kms_client_service::AWSKmsClientService;
use crate::services::generic_crypto::verify_local;
use crate::services::kms_client_service::KmsClientService;
use crate::services::mocks::mock_generic_kms::MockGenericKms;
use crate::services::signing_profile::{
    GenericMessageType, SigningProfile, SigningProfileInfo, catalog,
};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

/// Generic key record returned by create / list.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GenericKeyResponse {
    /// KMS key id.
    pub key_id: String,
    /// Alias used for later sign / verify calls.
    pub alias: String,
    /// Allowlisted profile name.
    pub algorithm: String,
    /// AWS KMS key spec.
    pub key_spec: String,
    /// AWS KMS signing algorithm.
    pub signing_algorithm: String,
    /// SPKI DER public key, base64.
    pub public_key: String,
    /// Public-key encoding label.
    pub public_key_encoding: String,
}

/// Generic signature record.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GenericSignResponse {
    /// KMS key id.
    pub key_id: String,
    /// Profile resolved from key metadata.
    pub algorithm: String,
    /// AWS KMS signing algorithm.
    pub signing_algorithm: String,
    /// `RAW` or `DIGEST`.
    pub message_type: String,
    /// DER signature, base64.
    pub signature: String,
    /// Signature encoding label.
    pub signature_encoding: String,
}

/// Generic verify result.
#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct GenericVerifyResponse {
    /// Whether the signature is valid.
    pub valid: bool,
    /// KMS key id.
    pub key_id: String,
    /// Profile resolved from key metadata.
    pub algorithm: String,
    /// AWS KMS signing algorithm.
    pub signing_algorithm: String,
}

enum GenericBackend {
    Aws(AWSKmsClientService),
    Mock(MockGenericKms),
}

/// Service that honours each key's metadata profile.
pub struct GenericSigningService {
    backend: GenericBackend,
}

impl GenericSigningService {
    /// Build the generic service for the current config.
    ///
    /// # Errors
    ///
    /// Returns an error if the AWS KMS client cannot be initialized.
    pub async fn new(config: &Config) -> crate::Result<Self> {
        if config.is_testing_mode() || !config.is_aws_mode() {
            return Ok(Self {
                backend: GenericBackend::Mock(MockGenericKms::new()),
            });
        }
        let client = AWSKmsClientService::new(config.get_aws_config()).await?;
        Ok(Self {
            backend: GenericBackend::Aws(client),
        })
    }

    /// In-memory mock backend for unit tests.
    #[must_use]
    pub fn testing() -> Self {
        Self {
            backend: GenericBackend::Mock(MockGenericKms::new()),
        }
    }

    /// Allowlisted profile catalog.
    #[must_use]
    pub fn profiles() -> Vec<SigningProfileInfo> {
        catalog()
    }

    /// Create a generic key for an enabled profile.
    ///
    /// # Errors
    ///
    /// Returns unsupported-profile or backend errors.
    pub async fn create_key(&self, algorithm: Option<&str>) -> crate::Result<GenericKeyResponse> {
        let profile = match algorithm.map(str::trim).filter(|s| !s.is_empty()) {
            Some(name) => SigningProfile::parse(name)?,
            None => SigningProfile::Secp256k1,
        }
        .ensure_enabled()?;

        match &self.backend {
            GenericBackend::Mock(mock) => {
                let created = mock.create_key(profile).await?;
                Ok(key_response(
                    created.key_id,
                    created.alias,
                    created.profile,
                    STANDARD.encode(created.public_key_spki),
                ))
            }
            GenericBackend::Aws(aws) => {
                let (key_id, alias, public_key) = aws.create_generic_key(profile).await?;
                Ok(key_response(key_id, alias, profile, public_key))
            }
        }
    }

    /// Sign using the key metadata profile.
    ///
    /// # Errors
    ///
    /// Returns lookup, mismatch, or signing errors.
    pub async fn sign(
        &self,
        key: &str,
        message_hex: &str,
        message_type: GenericMessageType,
        algorithm: Option<&str>,
    ) -> crate::Result<GenericSignResponse> {
        let message = decode_hex(message_hex)?;
        match &self.backend {
            GenericBackend::Mock(mock) => {
                let (resolved, signature) =
                    mock.sign(key, &message, message_type, algorithm).await?;
                Ok(GenericSignResponse {
                    key_id: resolved.key_id,
                    algorithm: resolved.profile.as_str().to_string(),
                    signing_algorithm: resolved.profile.signing_algorithm().to_string(),
                    message_type: message_type_name(message_type).to_string(),
                    signature: STANDARD.encode(signature),
                    signature_encoding: "der-base64".into(),
                })
            }
            GenericBackend::Aws(aws) => {
                let (key_id, profile, signature) = aws
                    .sign_generic(key, &message, message_type, algorithm)
                    .await?;
                Ok(GenericSignResponse {
                    key_id,
                    algorithm: profile.as_str().to_string(),
                    signing_algorithm: profile.signing_algorithm().to_string(),
                    message_type: message_type_name(message_type).to_string(),
                    signature,
                    signature_encoding: "der-base64".into(),
                })
            }
        }
    }

    /// Verify using the key metadata profile.
    ///
    /// When `via_kms` is false, verification is local against the returned SPKI.
    /// When `via_kms` is true, KMS Verify is used (mock verifies locally).
    ///
    /// # Errors
    ///
    /// Returns lookup, mismatch, or verification errors.
    pub async fn verify(
        &self,
        key: &str,
        message_hex: &str,
        signature_b64: &str,
        message_type: GenericMessageType,
        algorithm: Option<&str>,
        via_kms: bool,
    ) -> crate::Result<GenericVerifyResponse> {
        let message = decode_hex(message_hex)?;
        let signature = STANDARD.decode(signature_b64).map_err(|e| {
            KmsError::InvalidSigningInput(format!("signature must be base64 DER: {e}"))
        })?;

        match &self.backend {
            GenericBackend::Mock(mock) => {
                let (resolved, valid) = mock
                    .verify(key, &message, message_type, &signature, algorithm)
                    .await?;
                Ok(GenericVerifyResponse {
                    valid,
                    key_id: resolved.key_id,
                    algorithm: resolved.profile.as_str().to_string(),
                    signing_algorithm: resolved.profile.signing_algorithm().to_string(),
                })
            }
            GenericBackend::Aws(aws) => {
                let (key_id, _alias, profile, public_key_b64) =
                    aws.resolve_generic_key(key).await?;
                profile.ensure_enabled()?;
                profile.ensure_matches(algorithm)?;
                let valid = if via_kms {
                    aws.verify_generic(key, &message, message_type, &signature, algorithm)
                        .await?
                        .2
                } else {
                    let spki = STANDARD.decode(public_key_b64).map_err(|e| {
                        KmsError::InvalidSigningInput(format!("public key base64: {e}"))
                    })?;
                    verify_local(profile, &spki, &message, message_type, &signature)?
                };
                Ok(GenericVerifyResponse {
                    valid,
                    key_id,
                    algorithm: profile.as_str().to_string(),
                    signing_algorithm: profile.signing_algorithm().to_string(),
                })
            }
        }
    }

    /// List generic keys.
    ///
    /// # Errors
    ///
    /// Returns backend list errors.
    pub async fn list_keys(&self) -> crate::Result<Vec<GenericKeyResponse>> {
        match &self.backend {
            GenericBackend::Mock(mock) => Ok(mock
                .list_keys()
                .await
                .into_iter()
                .map(|k| {
                    key_response(
                        k.key_id,
                        k.alias,
                        k.profile,
                        STANDARD.encode(k.public_key_spki),
                    )
                })
                .collect()),
            GenericBackend::Aws(aws) => {
                let keys = aws.list_generic_keys().await?;
                Ok(keys
                    .into_iter()
                    .map(|(key_id, alias, profile, public_key)| {
                        key_response(key_id, alias, profile, public_key)
                    })
                    .collect())
            }
        }
    }

    /// Delete a generic key when delete mode is enabled.
    ///
    /// # Errors
    ///
    /// Returns backend delete errors.
    pub async fn delete_key(&self, key: &str) -> crate::Result<bool> {
        match &self.backend {
            GenericBackend::Mock(mock) => mock.delete_key(key).await,
            GenericBackend::Aws(aws) => {
                let (_key_id, alias, _profile, _pk) = aws.resolve_generic_key(key).await?;
                aws.delete_key(&alias).await
            }
        }
    }
}

fn key_response(
    key_id: String,
    alias: String,
    profile: SigningProfile,
    public_key: String,
) -> GenericKeyResponse {
    GenericKeyResponse {
        key_id,
        alias,
        algorithm: profile.as_str().to_string(),
        key_spec: profile.key_spec().to_string(),
        signing_algorithm: profile.signing_algorithm().to_string(),
        public_key,
        public_key_encoding: "spki-der-base64".into(),
    }
}

fn decode_hex(value: &str) -> crate::Result<Vec<u8>> {
    let trimmed = value.trim().trim_start_matches("0x");
    hex::decode(trimmed).map_err(|e| KmsError::InvalidHex(e.to_string()))
}

const fn message_type_name(message_type: GenericMessageType) -> &'static str {
    match message_type {
        GenericMessageType::Raw => "RAW",
        GenericMessageType::Digest => "DIGEST",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mock_p521_sign_verify_and_wrong_algorithm() {
        let service = GenericSigningService::testing();
        let key = service.create_key(Some("p521")).await.unwrap();
        assert_eq!(key.algorithm, "p521");
        assert_eq!(key.key_spec, "ECC_NIST_P521");

        let message = hex::encode(b"hello-p521");
        let signed = service
            .sign(&key.alias, &message, GenericMessageType::Raw, None)
            .await
            .unwrap();
        let verified = service
            .verify(
                &key.key_id,
                &message,
                &signed.signature,
                GenericMessageType::Raw,
                None,
                false,
            )
            .await
            .unwrap();
        assert!(verified.valid);

        let mismatch = service
            .sign(
                &key.alias,
                &message,
                GenericMessageType::Raw,
                Some("secp256k1"),
            )
            .await
            .unwrap_err();
        assert!(matches!(mismatch, KmsError::ProfileMismatch { .. }));
    }

    #[tokio::test]
    async fn mock_wrong_key_fails_verify() {
        let service = GenericSigningService::testing();
        let key_a = service.create_key(Some("p521")).await.unwrap();
        let key_b = service.create_key(Some("p521")).await.unwrap();
        let digest = hex::encode([9u8; 64]);
        let signed = service
            .sign(&key_a.alias, &digest, GenericMessageType::Digest, None)
            .await
            .unwrap();
        let verified = service
            .verify(
                &key_b.alias,
                &digest,
                &signed.signature,
                GenericMessageType::Digest,
                None,
                false,
            )
            .await
            .unwrap();
        assert!(!verified.valid);
    }

    #[tokio::test]
    async fn ml_dsa_create_is_rejected() {
        let service = GenericSigningService::testing();
        let err = service.create_key(Some("ml-dsa-65")).await.unwrap_err();
        assert!(err.to_string().contains("ML-DSA-65"));
    }
}
