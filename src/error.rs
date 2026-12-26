//! Domain errors for KMS API services and HTTP handlers.
//!
//! Library / service boundary uses [`KmsError`] (`thiserror`). HTTP handlers map
//! variants to status via [`KmsError::status`] and `Display` into JSON `{"error": ...}`.

use hyper::StatusCode;
use thiserror::Error;

/// Crate result alias for service and KMS client code.
pub type Result<T> = std::result::Result<T, KmsError>;

/// Typed failures from key ops, signing, verification, AWS KMS, and crypto/WASM.
///
/// `# Errors` rustdoc on `pub` APIs should name the relevant variants / conditions.
#[derive(Debug, Error)]
pub enum KmsError {
    /// Wrong blockchain / feature mode for the requested operation.
    #[error("Only {mode} mode is supported")]
    ModeMismatch {
        /// Expected mode name (e.g. `Ethereum`, `Casper`, `Cosmos`).
        mode: &'static str,
    },

    /// Production path requires a supported mode (or testing).
    #[error("Unsupported KMS mode and not in testing")]
    UnsupportedMode,

    /// Alias / address / public key lookup failed in local store or KMS.
    #[error("Key not found")]
    KeyNotFound,

    /// Public key missing from keystore entry.
    #[error("Public key not found")]
    PublicKeyNotFound,

    /// AWS alias metadata missing.
    #[error("KeyMetadata not found for alias {alias}")]
    AliasNotFound {
        /// Alias that was looked up.
        alias: String,
    },

    /// KMS response lacked a key id.
    #[error("No KeyId found")]
    MissingKeyId,

    /// Key creation produced an empty public key.
    #[error("No public key generated")]
    EmptyPublicKey,

    /// Hex decode / format failure.
    #[error("Invalid hex: {0}")]
    InvalidHex(String),

    /// Transaction hash hex is invalid.
    #[error("Invalid transaction hash hex: {0}")]
    InvalidTxHashHex(String),

    /// Transaction hash is not 32 bytes.
    #[error("Transaction hash must be 32 bytes")]
    TxHashWrongLength,

    /// Signature bytes failed hex decode.
    #[error("Invalid hex in signature")]
    InvalidSignatureHex,

    /// Signature length is not the expected size.
    #[error("Invalid signature length (expected {expected} bytes)")]
    InvalidSignatureLength {
        /// Expected byte length.
        expected: usize,
    },

    /// Request or intermediate JSON failed to parse.
    #[error("Failed to parse input JSON: {0}")]
    ParseJson(String),

    /// Transaction body / params parse failure (chain-specific wording preserved in message).
    #[error("{0}")]
    ParseTransaction(String),

    /// Transaction shape is not supported.
    #[error("Unsupported transaction format")]
    UnsupportedTxFormat,

    /// Signing failed after inputs were accepted.
    #[error("Signing failed: {0}")]
    SigningFailed(String),

    /// Local or WASM verification returned false / failed.
    #[error("Signature verification failed")]
    VerificationFailed,

    /// Verification failed with detail.
    #[error("Signature verification failed: {0}")]
    VerificationFailedDetail(String),

    /// Fresh signature failed self-check.
    #[error("Generated signature failed verification")]
    PostSignVerifyFailed,

    /// AWS KMS (or mock client) operation failed.
    #[error("{0}")]
    Kms(String),

    /// Crypto / WASM helper failure.
    #[error("{0}")]
    Crypto(String),

    /// Cosmos REST / account / proto pipeline failure.
    #[error("{0}")]
    Cosmos(String),

    /// Catch-all for remaining stringly errors; prefer a named variant when touching call sites.
    #[error("{0}")]
    Msg(String),

    /// Client asked for a signing profile that is unknown or not enabled.
    #[error("Unsupported signing profile '{profile}': {reason}")]
    UnsupportedProfile {
        /// Requested profile name.
        profile: String,
        /// Why the profile cannot be used.
        reason: String,
    },

    /// Client algorithm does not match the key's authoritative profile.
    #[error("Signing profile mismatch: key uses {expected}, request asked for {requested}")]
    ProfileMismatch {
        /// Profile resolved from key metadata.
        expected: String,
        /// Profile supplied by the client.
        requested: String,
    },

    /// Chain adapters only accept secp256k1 keys.
    #[error("Key profile '{profile}' cannot be used with chain signing endpoints")]
    ChainProfileRejected {
        /// Profile resolved from key metadata.
        profile: String,
    },

    /// Generic message or digest failed profile length / encoding checks.
    #[error("Invalid signing input: {0}")]
    InvalidSigningInput(String),

    /// Generic delete refused a chain key or a key without a real `generic/` alias.
    #[error("Key '{key}' is not a generic key")]
    NotGenericKey {
        /// Alias or key id that was rejected.
        key: String,
    },
}

impl KmsError {
    /// Build [`KmsError::Msg`] from any displayable value.
    #[must_use]
    pub fn msg(s: impl Into<String>) -> Self {
        Self::Msg(s.into())
    }

    /// Map a displayable failure into [`KmsError::Crypto`].
    #[must_use]
    pub fn from_dyn(err: impl std::fmt::Display) -> Self {
        Self::Crypto(err.to_string())
    }

    /// HTTP status for this failure (client vs server).
    #[must_use]
    pub const fn status(&self) -> StatusCode {
        match self {
            Self::KeyNotFound | Self::PublicKeyNotFound | Self::AliasNotFound { .. } => {
                StatusCode::NOT_FOUND
            }
            Self::ModeMismatch { .. }
            | Self::UnsupportedMode
            | Self::InvalidHex(_)
            | Self::InvalidTxHashHex(_)
            | Self::TxHashWrongLength
            | Self::InvalidSignatureHex
            | Self::InvalidSignatureLength { .. }
            | Self::ParseJson(_)
            | Self::ParseTransaction(_)
            | Self::UnsupportedTxFormat
            | Self::VerificationFailed
            | Self::VerificationFailedDetail(_)
            | Self::UnsupportedProfile { .. }
            | Self::ProfileMismatch { .. }
            | Self::ChainProfileRejected { .. }
            | Self::InvalidSigningInput(_)
            | Self::NotGenericKey { .. } => StatusCode::BAD_REQUEST,
            Self::MissingKeyId
            | Self::EmptyPublicKey
            | Self::SigningFailed(_)
            | Self::PostSignVerifyFailed
            | Self::Kms(_)
            | Self::Crypto(_)
            | Self::Cosmos(_)
            | Self::Msg(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

impl From<String> for KmsError {
    fn from(value: String) -> Self {
        Self::Msg(value)
    }
}

impl From<&str> for KmsError {
    fn from(value: &str) -> Self {
        Self::Msg(value.to_string())
    }
}

impl From<wasmtime::Error> for KmsError {
    fn from(value: wasmtime::Error) -> Self {
        Self::Crypto(value.to_string())
    }
}

impl From<std::str::Utf8Error> for KmsError {
    fn from(value: std::str::Utf8Error) -> Self {
        Self::Crypto(value.to_string())
    }
}

impl From<std::num::TryFromIntError> for KmsError {
    fn from(value: std::num::TryFromIntError) -> Self {
        Self::Crypto(value.to_string())
    }
}
