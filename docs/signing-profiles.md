# Signing profiles

The API keeps the legacy secp256k1 chain contract and adds opt-in generic signing.

## Allowlist

| Profile | Key spec | Signing algorithm | DIGEST length | Status |
| --- | --- | --- | --- | --- |
| `secp256k1` (default) | `ECC_SECG_P256K1` | `ECDSA_SHA_256` | 32 bytes | Enabled. Used by `/createKey`, `/signTransaction`, `/signTransactionHash`, `/verifySignature`. |
| `p521` | `ECC_NIST_P521` | `ECDSA_SHA_512` | 64 bytes | Enabled. Opt-in via `algorithm=p521` or `POST /keys`. |
| `ml-dsa-65` | `ML_DSA_65` | `ML_DSA_SHAKE_256` | n/a | Recognized and rejected. Extension point only. |

Sign and verify resolve the profile from KMS key metadata (`DescribeKey` / key spec). A client `algorithm` is accepted only when it matches that metadata.

## Compatibility matrix (#107)

Pinned LocalStack: `localstack/localstack:4.14.0` (`docker/Dockerfile-localstack`), region `eu-west-3`. There is no AWS test account; a pass on this pinned image is the accepted evidence for AWS KMS behaviour.

| Key spec | CreateKey / GetPublicKey | Sign / Verify | Independent verification |
| --- | --- | --- | --- |
| `ECC_SECG_P256K1` | Pass | Pass for RAW and 32-byte DIGEST | Existing chain suite |
| `ECC_NIST_P521` | Pass, 158-byte SPKI | Pass for RAW and 64-byte DIGEST | Local P-521 verify of the returned SPKI and DER signature |
| `ML_DSA_65` | LocalStack `CreateKey` returns `UnsupportedOperationException` | Blocked at key creation | Not applicable |

ML-DSA-65 stays behind `SigningProfile::MlDsa65`. Enable it only after a backend accepts `ML_DSA_65` / `ML_DSA_SHAKE_256`. RAW is the first message mode to add; `EXTERNAL_MU` can follow.

## HTTP

Legacy routes and response shapes are unchanged when `algorithm` is omitted.

| Route | Role |
| --- | --- |
| `GET /signingProfiles` | Catalog, including the disabled ML-DSA-65 entry |
| `POST /createKey?algorithm=p521` | Opt-in generic P-521 key. Empty `POST /createKey` still returns `{ public_key, address }` |
| `POST /keys` | Generic key creation (`{ "algorithm": "p521" }`) |
| `POST /sign` | `{ key, message, message_type?, algorithm? }` → DER base64 signature |
| `POST /verify` | Same fields plus `signature`; optional `via_kms` |
| `GET /keys` | Generic keys (`LIST_MODE=true`) |
| `DELETE /keys?key=` | Generic key deletion (`DELETE_MODE=true`) |

Generic keys use alias `generic/{key_id}`. Chain `/listKeys` continues to return secp256k1 keys only.

Chain adapters reject non-secp256k1 keys.

## Message semantics

- Legacy chain signing keeps the 32-byte transaction-digest contract.
- Generic `RAW`: KMS hashes with the profile digest (SHA-256 or SHA-512).
- Generic `DIGEST`: caller supplies exactly 32 bytes (secp256k1) or 64 bytes (P-521).
