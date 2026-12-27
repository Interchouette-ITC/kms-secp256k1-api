use kms_secp256k1_api::services::generic_crypto::verify_local;
use kms_secp256k1_api::services::generic_signing_service::{
    GenericKeyResponse, GenericSignResponse,
};
use kms_secp256k1_api::services::signing_profile::{GenericMessageType, SigningProfile};
use serial_test::serial;

fn decode_b64(value: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD
        .decode(value)
        .expect("base64")
}

#[tokio::test]
#[serial]
async fn localstack_or_mock_p521_raw_digest_and_negatives() {
    let builder = kms_secp256k1_api::config::ConfigBuilder::new()
        .with_list_mode(true)
        .with_delete_mode(true)
        .with_casper_mode();
    let config = if crate::common::is_localstack() {
        crate::common::apply_backend(builder.with_testing_mode(false).with_aws_mode(true)).build()
    } else {
        builder.with_testing_mode(true).build()
    };
    let (server_handle, base) = crate::common::start_test_server(config).await;
    let client = reqwest::Client::new();

    let created: GenericKeyResponse = client
        .post(format!("{base}/keys"))
        .json(&serde_json::json!({ "algorithm": "p521" }))
        .send()
        .await
        .expect("create p521")
        .error_for_status()
        .expect("create status")
        .json()
        .await
        .expect("create json");
    assert_eq!(created.algorithm, "p521");
    assert_eq!(created.key_spec, "ECC_NIST_P521");

    let raw = hex::encode(b"localstack-p521-raw");
    let signed: GenericSignResponse = client
        .post(format!("{base}/sign"))
        .json(&serde_json::json!({
            "key": created.alias,
            "message": raw,
            "message_type": "RAW"
        }))
        .send()
        .await
        .expect("sign raw")
        .error_for_status()
        .expect("sign raw status")
        .json()
        .await
        .expect("sign raw json");

    let verified: serde_json::Value = client
        .post(format!("{base}/verify"))
        .json(&serde_json::json!({
            "key": created.key_id,
            "message": raw,
            "signature": signed.signature,
            "message_type": "RAW",
            "via_kms": true
        }))
        .send()
        .await
        .expect("verify raw")
        .json()
        .await
        .expect("verify raw json");
    assert_eq!(verified["valid"], true);

    if crate::common::is_localstack() {
        let spki = decode_b64(&created.public_key);
        let sig = decode_b64(&signed.signature);
        let independent = verify_local(
            SigningProfile::P521,
            &spki,
            b"localstack-p521-raw",
            GenericMessageType::Raw,
            &sig,
        )
        .expect("independent verify");
        assert!(independent, "independent P-521 RAW verification failed");
        assert_eq!(
            spki.len(),
            158,
            "expected 158-byte P-521 SPKI, got {}",
            spki.len()
        );
    }

    let digest = hex::encode([0x5au8; 64]);
    let signed_digest: GenericSignResponse = client
        .post(format!("{base}/sign"))
        .json(&serde_json::json!({
            "key": created.alias,
            "message": digest,
            "message_type": "DIGEST"
        }))
        .send()
        .await
        .expect("sign digest")
        .error_for_status()
        .expect("sign digest status")
        .json()
        .await
        .expect("sign digest json");

    let verified_digest: serde_json::Value = client
        .post(format!("{base}/verify"))
        .json(&serde_json::json!({
            "key": created.alias,
            "message": digest,
            "signature": signed_digest.signature,
            "message_type": "DIGEST",
            "via_kms": crate::common::is_localstack()
        }))
        .send()
        .await
        .expect("verify digest")
        .json()
        .await
        .expect("verify digest json");
    assert_eq!(verified_digest["valid"], true);

    let altered: serde_json::Value = client
        .post(format!("{base}/verify"))
        .json(&serde_json::json!({
            "key": created.alias,
            "message": hex::encode(b"altered-message"),
            "signature": signed.signature,
            "message_type": "RAW"
        }))
        .send()
        .await
        .expect("verify altered")
        .json()
        .await
        .expect("verify altered json");
    assert_eq!(altered["valid"], false);

    let other: GenericKeyResponse = client
        .post(format!("{base}/keys"))
        .json(&serde_json::json!({ "algorithm": "p521" }))
        .send()
        .await
        .expect("create second")
        .error_for_status()
        .expect("create second status")
        .json()
        .await
        .expect("create second json");

    let wrong_key: serde_json::Value = client
        .post(format!("{base}/verify"))
        .json(&serde_json::json!({
            "key": other.alias,
            "message": raw,
            "signature": signed.signature,
            "message_type": "RAW"
        }))
        .send()
        .await
        .expect("verify wrong key")
        .json()
        .await
        .expect("verify wrong key json");
    assert_eq!(wrong_key["valid"], false);

    let mismatch = client
        .post(format!("{base}/sign"))
        .json(&serde_json::json!({
            "key": created.alias,
            "message": raw,
            "algorithm": "secp256k1"
        }))
        .send()
        .await
        .expect("mismatch");
    assert_eq!(mismatch.status(), reqwest::StatusCode::BAD_REQUEST);

    let ml_dsa = client
        .post(format!("{base}/keys"))
        .json(&serde_json::json!({ "algorithm": "ml-dsa-65" }))
        .send()
        .await
        .expect("ml-dsa");
    assert_eq!(ml_dsa.status(), reqwest::StatusCode::BAD_REQUEST);

    let _ = client
        .delete(format!("{base}/keys?key={}", created.alias))
        .send()
        .await;
    let _ = client
        .delete(format!("{base}/keys?key={}", other.alias))
        .send()
        .await;

    server_handle.abort();
}

#[tokio::test]
#[serial]
async fn generic_delete_rejects_chain_key() {
    let builder = kms_secp256k1_api::config::ConfigBuilder::new()
        .with_list_mode(true)
        .with_delete_mode(true)
        .with_casper_mode();
    let config = if crate::common::is_localstack() {
        crate::common::apply_backend(builder.with_testing_mode(false).with_aws_mode(true)).build()
    } else {
        builder.with_testing_mode(true).build()
    };
    let (server_handle, base) = crate::common::start_test_server(config).await;
    let client = reqwest::Client::new();

    let chain: kms_secp256k1_api::routes::CreateKeyResponse = client
        .post(format!("{base}/createKey"))
        .send()
        .await
        .expect("create chain key")
        .error_for_status()
        .expect("create chain status")
        .json()
        .await
        .expect("create chain json");

    let deleted = client
        .delete(format!("{base}/keys?key={}", chain.address))
        .send()
        .await
        .expect("generic delete chain alias");
    assert_eq!(
        deleted.status(),
        reqwest::StatusCode::BAD_REQUEST,
        "generic delete must reject a chain-key alias"
    );

    let listed: serde_json::Value = client
        .get(format!("{base}/listKeys"))
        .send()
        .await
        .expect("list chain keys")
        .error_for_status()
        .expect("list status")
        .json()
        .await
        .expect("list json");
    let keys = listed["keys"].as_array().expect("keys array");
    assert!(
        keys.iter().any(|entry| entry["address"] == chain.address),
        "chain key must remain after a rejected generic delete"
    );

    let _ = client
        .delete(format!("{base}/deleteKey?key={}", chain.address))
        .send()
        .await;
    server_handle.abort();
}

#[tokio::test]
#[serial]
async fn legacy_create_key_stays_secp256k1() {
    let config = crate::common::config_builder().with_casper_mode().build();
    let (server_handle, base) = crate::common::start_test_server(config).await;
    let parsed: kms_secp256k1_api::routes::CreateKeyResponse = reqwest::Client::new()
        .post(format!("{base}/createKey"))
        .send()
        .await
        .expect("createKey")
        .error_for_status()
        .expect("status")
        .json()
        .await
        .expect("json");
    assert!(parsed.address.starts_with("02") || parsed.public_key.starts_with("02"));
    server_handle.abort();
}
