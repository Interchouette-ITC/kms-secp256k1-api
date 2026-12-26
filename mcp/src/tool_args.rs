//! JSON-schema parameter structs for rmcp `Parameters<T>` tool handlers.

use schemars::JsonSchema;
use serde::Deserialize;

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct FeaturesArgs {
    #[serde(default)]
    pub features: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct ApiStartArgs {
    #[serde(default)]
    pub features: Option<String>,
    #[serde(default)]
    pub port: Option<u32>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct HelloArgs {
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SignTransactionHashArgs {
    pub keys: String,
    pub hash_hex: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct SignTransactionArgs {
    pub keys: String,
    pub tx_json: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct VerifySignatureArgs {
    pub key: String,
    pub transaction_hash: String,
    pub signature: String,
    #[serde(default)]
    pub via_kms: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteKeyArgs {
    pub key: String,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct CreateKeyArgs {
    /// Optional signing profile. Omit for the legacy secp256k1 chain key.
    /// `p521` creates an opt-in generic P-521 key.
    #[serde(default)]
    pub algorithm: Option<String>,
}

#[derive(Debug, Default, Deserialize, JsonSchema)]
pub struct CreateGenericKeyArgs {
    /// `secp256k1` (default) or `p521`. `ml-dsa-65` is rejected.
    #[serde(default)]
    pub algorithm: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GenericSignArgs {
    pub key: String,
    /// Hex-encoded RAW message or DIGEST.
    pub message: String,
    /// `RAW` (default) or `DIGEST`.
    #[serde(default)]
    pub message_type: Option<String>,
    /// Optional profile. Must match the key metadata when present.
    #[serde(default)]
    pub algorithm: Option<String>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct GenericVerifyArgs {
    pub key: String,
    pub message: String,
    /// Base64 DER signature.
    pub signature: String,
    #[serde(default)]
    pub message_type: Option<String>,
    #[serde(default)]
    pub algorithm: Option<String>,
    #[serde(default)]
    pub via_kms: Option<bool>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct DeleteGenericKeyArgs {
    pub key: String,
}
