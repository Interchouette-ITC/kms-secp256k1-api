//! In-memory KMS stand-in for generic signing in `TESTING_MODE`.

use crate::KmsError;
use crate::services::generic_crypto::{
    p521_spki, secp256k1_spki, sign_p521, sign_secp256k1, verify_local,
};
use crate::services::signing_profile::{
    GENERIC_ALIAS_PREFIX, GenericMessageType, SigningProfile, generic_alias,
};
use k256::elliptic_curve::Generate;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::Mutex;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone)]
enum MockSecret {
    Secp256k1(k256::ecdsa::SigningKey),
    P521(p521::ecdsa::SigningKey),
}

#[derive(Clone)]
struct MockGenericKey {
    key_id: String,
    alias: String,
    profile: SigningProfile,
    secret: MockSecret,
    public_key_spki: Vec<u8>,
}

/// Resolved generic key metadata.
#[derive(Debug, Clone)]
pub struct ResolvedGenericKey {
    /// KMS key id.
    pub key_id: String,
    /// Alias without the `alias/` prefix.
    pub alias: String,
    /// Profile from stored key metadata.
    pub profile: SigningProfile,
    /// SPKI DER public key.
    pub public_key_spki: Vec<u8>,
}

/// Process-local mock used when the API is not talking to AWS KMS.
#[derive(Clone, Default)]
pub struct MockGenericKms {
    keys: Arc<Mutex<HashMap<String, MockGenericKey>>>,
}

impl MockGenericKms {
    /// Create an empty mock store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn next_key_id() -> String {
        let n = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        format!("00000000-0000-4000-8000-{n:012x}")
    }

    /// Create a generic key for an enabled profile.
    ///
    /// # Errors
    ///
    /// Returns [`KmsError::UnsupportedProfile`] for disabled profiles.
    pub async fn create_key(&self, profile: SigningProfile) -> crate::Result<ResolvedGenericKey> {
        let profile = profile.ensure_enabled()?;
        let (secret, public_key_spki) = match profile {
            SigningProfile::Secp256k1 => {
                let secret = k256::ecdsa::SigningKey::generate();
                let spki = secp256k1_spki(&secret)?;
                (MockSecret::Secp256k1(secret), spki)
            }
            SigningProfile::P521 => {
                let secret =
                    p521::ecdsa::SigningKey::random(&mut p521::elliptic_curve::rand_core::OsRng);
                let spki = p521_spki(&secret)?;
                (MockSecret::P521(secret), spki)
            }
            SigningProfile::MlDsa65 => {
                return Err(KmsError::UnsupportedProfile {
                    profile: profile.as_str().to_string(),
                    reason: crate::services::signing_profile::ML_DSA_65_UNSUPPORTED_REASON.into(),
                });
            }
        };

        let key_id = Self::next_key_id();
        let alias = generic_alias(&key_id);
        let stored = MockGenericKey {
            key_id: key_id.clone(),
            alias: alias.clone(),
            profile,
            secret,
            public_key_spki: public_key_spki.clone(),
        };

        {
            let mut keys = self.keys.lock().await;
            keys.insert(key_id.clone(), stored.clone());
            keys.insert(alias.clone(), stored);
        }

        Ok(ResolvedGenericKey {
            key_id,
            alias,
            profile,
            public_key_spki,
        })
    }

    /// Resolve a key by id or alias and return its metadata profile.
    ///
    /// # Errors
    ///
    /// Returns [`KmsError::KeyNotFound`] when the key is unknown.
    pub async fn resolve(&self, key: &str) -> crate::Result<ResolvedGenericKey> {
        let lookup = normalize_lookup(key);
        let stored = {
            let keys = self.keys.lock().await;
            keys.get(&lookup)
                .or_else(|| keys.get(key))
                .cloned()
                .ok_or(KmsError::KeyNotFound)?
        };
        Ok(ResolvedGenericKey {
            key_id: stored.key_id,
            alias: stored.alias,
            profile: stored.profile,
            public_key_spki: stored.public_key_spki,
        })
    }

    /// Sign with the stored profile.
    ///
    /// # Errors
    ///
    /// Returns key, profile, or input errors.
    pub async fn sign(
        &self,
        key: &str,
        message: &[u8],
        message_type: GenericMessageType,
        requested_algorithm: Option<&str>,
    ) -> crate::Result<(ResolvedGenericKey, Vec<u8>)> {
        let resolved = self.resolve(key).await?;
        resolved.profile.ensure_enabled()?;
        resolved.profile.ensure_matches(requested_algorithm)?;
        resolved.profile.validate_message(message, message_type)?;

        let secret = {
            let keys = self.keys.lock().await;
            keys.get(&resolved.key_id)
                .map(|stored| stored.secret.clone())
                .ok_or(KmsError::KeyNotFound)?
        };
        let signature = match &secret {
            MockSecret::Secp256k1(secret) => sign_secp256k1(secret, message, message_type)?,
            MockSecret::P521(secret) => sign_p521(secret, message, message_type)?,
        };
        Ok((resolved, signature))
    }

    /// Verify with the stored profile.
    ///
    /// # Errors
    ///
    /// Returns key, profile, or input errors.
    pub async fn verify(
        &self,
        key: &str,
        message: &[u8],
        message_type: GenericMessageType,
        signature: &[u8],
        requested_algorithm: Option<&str>,
    ) -> crate::Result<(ResolvedGenericKey, bool)> {
        let resolved = self.resolve(key).await?;
        resolved.profile.ensure_enabled()?;
        resolved.profile.ensure_matches(requested_algorithm)?;
        let valid = verify_local(
            resolved.profile,
            &resolved.public_key_spki,
            message,
            message_type,
            signature,
        )?;
        Ok((resolved, valid))
    }

    /// List generic keys.
    pub async fn list_keys(&self) -> Vec<ResolvedGenericKey> {
        let snapshot: Vec<MockGenericKey> = {
            let keys = self.keys.lock().await;
            keys.values().cloned().collect()
        };
        let mut out = Vec::new();
        for stored in snapshot {
            if stored.alias.starts_with(GENERIC_ALIAS_PREFIX)
                && !out
                    .iter()
                    .any(|k: &ResolvedGenericKey| k.key_id == stored.key_id)
            {
                out.push(ResolvedGenericKey {
                    key_id: stored.key_id,
                    alias: stored.alias,
                    profile: stored.profile,
                    public_key_spki: stored.public_key_spki,
                });
            }
        }
        out
    }

    /// Delete a generic key from the mock store.
    ///
    /// # Errors
    ///
    /// Returns [`KmsError::NotGenericKey`] for non-generic aliases, or lookup errors
    /// other than a missing key.
    pub async fn delete_key(&self, key: &str) -> crate::Result<bool> {
        let requested = normalize_lookup(key);
        if !requested.starts_with(GENERIC_ALIAS_PREFIX)
            && !crate::services::signing_profile::looks_like_key_id(&requested)
        {
            return Err(KmsError::NotGenericKey { key: requested });
        }
        let resolved = match self.resolve(key).await {
            Ok(resolved) => resolved,
            Err(KmsError::KeyNotFound) => return Ok(false),
            Err(err) => return Err(err),
        };
        if !resolved.alias.starts_with(GENERIC_ALIAS_PREFIX) {
            return Err(KmsError::NotGenericKey { key: requested });
        }
        let mut keys = self.keys.lock().await;
        keys.remove(&resolved.key_id);
        keys.remove(&resolved.alias);
        drop(keys);
        Ok(true)
    }
}

fn normalize_lookup(key: &str) -> String {
    key.trim().trim_start_matches("alias/").to_string()
}
