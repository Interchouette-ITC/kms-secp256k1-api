#[cfg(test)]
mod tests {
    use crate::create_app;
    use crate::routes::CreateKeyResponse;
    use crate::services::generic_signing_service::{
        GenericKeyResponse, GenericSignResponse, GenericVerifyResponse,
    };
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use http_body_util::BodyExt;
    use serde_json::json;
    use tower::ServiceExt;

    async fn json_body(response: axum::http::Response<Body>) -> (StatusCode, serde_json::Value) {
        let status = response.status();
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let value = serde_json::from_slice(&body).unwrap_or(json!({}));
        (status, value)
    }

    #[tokio::test]
    async fn create_key_without_algorithm_stays_secp256k1() {
        let config = crate::config::ConfigBuilder::new()
            .with_testing_mode(true)
            .build();
        let app = create_app(config).await.expect("create_app");
        let response = app
            .oneshot(Request::post("/createKey").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let parsed: CreateKeyResponse = serde_json::from_slice(&body).unwrap();
        assert_ne!(parsed.public_key, "");
        assert_ne!(parsed.address, "");
    }

    #[tokio::test]
    async fn signing_profiles_lists_p521_and_disabled_ml_dsa() {
        let config = crate::config::ConfigBuilder::new()
            .with_testing_mode(true)
            .build();
        let app = create_app(config).await.expect("create_app");
        let response = app
            .oneshot(
                Request::get("/signingProfiles")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let (status, body) = json_body(response).await;
        assert_eq!(status, StatusCode::OK);
        let profiles = body["profiles"].as_array().unwrap();
        assert!(
            profiles
                .iter()
                .any(|p| p["name"] == "p521" && p["enabled"] == true)
        );
        assert!(
            profiles
                .iter()
                .any(|p| p["name"] == "ml-dsa-65" && p["enabled"] == false)
        );
    }

    #[tokio::test]
    #[allow(clippy::too_many_lines)]
    async fn generic_p521_raw_and_digest_roundtrip() {
        let config = crate::config::ConfigBuilder::new()
            .with_testing_mode(true)
            .with_list_mode(true)
            .with_delete_mode(true)
            .build();
        let app = create_app(config).await.expect("create_app");

        let created = app
            .clone()
            .oneshot(
                Request::post("/keys")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"algorithm":"p521"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let (status, body) = json_body(created).await;
        assert_eq!(status, StatusCode::CREATED);
        let key: GenericKeyResponse = serde_json::from_value(body).unwrap();
        assert_eq!(key.algorithm, "p521");
        assert_eq!(key.signing_algorithm, "ECDSA_SHA_512");

        let raw_message = hex::encode(b"generic-p521-raw");
        let signed = app
            .clone()
            .oneshot(
                Request::post("/sign")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "key": key.alias,
                            "message": raw_message,
                            "message_type": "RAW"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let (status, body) = json_body(signed).await;
        assert_eq!(status, StatusCode::OK);
        let signature: GenericSignResponse = serde_json::from_value(body).unwrap();
        assert_eq!(signature.algorithm, "p521");

        let verified = app
            .clone()
            .oneshot(
                Request::post("/verify")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "key": key.key_id,
                            "message": raw_message,
                            "signature": signature.signature,
                            "message_type": "RAW"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let (status, body) = json_body(verified).await;
        assert_eq!(status, StatusCode::OK);
        let result: GenericVerifyResponse = serde_json::from_value(body).unwrap();
        assert!(result.valid);

        let digest = hex::encode([0x11u8; 64]);
        let signed_digest = app
            .clone()
            .oneshot(
                Request::post("/sign")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "key": key.alias,
                            "message": digest,
                            "message_type": "DIGEST"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let (status, body) = json_body(signed_digest).await;
        assert_eq!(status, StatusCode::OK);
        let digest_sig: GenericSignResponse = serde_json::from_value(body).unwrap();

        let verified_digest = app
            .clone()
            .oneshot(
                Request::post("/verify")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "key": key.alias,
                            "message": digest,
                            "signature": digest_sig.signature,
                            "message_type": "DIGEST"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let (_, body) = json_body(verified_digest).await;
        assert_eq!(body["valid"], true);
    }

    #[tokio::test]
    async fn wrong_algorithm_and_wrong_key_are_rejected() {
        let config = crate::config::ConfigBuilder::new()
            .with_testing_mode(true)
            .build();
        let app = create_app(config).await.expect("create_app");

        let key_a = {
            let created = app
                .clone()
                .oneshot(
                    Request::post("/createKey?algorithm=p521")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            let (status, body) = json_body(created).await;
            assert_eq!(status, StatusCode::CREATED);
            serde_json::from_value::<GenericKeyResponse>(body).unwrap()
        };
        let key_b = {
            let created = app
                .clone()
                .oneshot(
                    Request::post("/keys")
                        .header("content-type", "application/json")
                        .body(Body::from(r#"{"algorithm":"p521"}"#))
                        .unwrap(),
                )
                .await
                .unwrap();
            let (_, body) = json_body(created).await;
            serde_json::from_value::<GenericKeyResponse>(body).unwrap()
        };

        let message = hex::encode(b"mismatch");
        let mismatch = app
            .clone()
            .oneshot(
                Request::post("/sign")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "key": key_a.alias,
                            "message": message,
                            "algorithm": "secp256k1"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(mismatch.status(), StatusCode::BAD_REQUEST);

        let signed = app
            .clone()
            .oneshot(
                Request::post("/sign")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "key": key_a.alias,
                            "message": message
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let (_, body) = json_body(signed).await;
        let signature = body["signature"].as_str().unwrap().to_string();

        let wrong_key = app
            .oneshot(
                Request::post("/verify")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "key": key_b.alias,
                            "message": message,
                            "signature": signature
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        let (status, body) = json_body(wrong_key).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["valid"], false);
    }

    #[tokio::test]
    async fn ml_dsa_and_short_digest_are_rejected() {
        let config = crate::config::ConfigBuilder::new()
            .with_testing_mode(true)
            .build();
        let app = create_app(config).await.expect("create_app");

        let ml_dsa = app
            .clone()
            .oneshot(
                Request::post("/keys")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"algorithm":"ml-dsa-65"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(ml_dsa.status(), StatusCode::BAD_REQUEST);

        let created = app
            .clone()
            .oneshot(
                Request::post("/keys")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"algorithm":"p521"}"#))
                    .unwrap(),
            )
            .await
            .unwrap();
        let (_, body) = json_body(created).await;
        let key: GenericKeyResponse = serde_json::from_value(body).unwrap();

        let short = app
            .oneshot(
                Request::post("/sign")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        json!({
                            "key": key.alias,
                            "message": hex::encode([1u8; 32]),
                            "message_type": "DIGEST"
                        })
                        .to_string(),
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(short.status(), StatusCode::BAD_REQUEST);
    }
}
