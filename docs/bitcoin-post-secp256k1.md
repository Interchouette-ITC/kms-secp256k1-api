# Bitcoin after secp256k1: tracking notes for a future adapter

Status: research only. This repository does not implement a Bitcoin adapter, SHRINCS, or P-521 signing today. The production signer is AWS KMS `ECC_SECG_P256K1` with `ECDSA_SHA_256`.

This note tracks the December 2026 Bitcoin cryptography-upgrade discussion, records what AWS KMS can sign today, and lists custody options and the signals that would justify implementation work. It closes the tracking scope of [#109](https://github.com/Interchouette-ITC/kms-secp256k1-api/issues/109).

Related work that is **not** implemented here:

- [#107](https://github.com/Interchouette-ITC/kms-secp256k1-api/issues/107) — provider tests for P-521 and ML-DSA on AWS KMS and pinned LocalStack.
- [#108](https://github.com/Interchouette-ITC/kms-secp256k1-api/issues/108) — planned algorithm-aware signing, starting with P-521 if #107 confirms provider behavior. Treat that as in-progress; this document does not add the profile.
- [#110](https://github.com/Interchouette-ITC/kms-secp256k1-api/issues/110) — operator runbook for retiring secp256k1 keys on the chains this API already serves. See [`secp256k1-retirement-runbook.md`](secp256k1-retirement-runbook.md).

Sources below were retrieved on **26 December 2026**. Draft BIPs and Delving threads change quickly; re-read them before any prototype.

## 1. What this API is today

| Surface | Current behavior |
| --- | --- |
| Chains | Casper, Ethereum, Cosmos. No Bitcoin, no P2MR, no tapscript. |
| KMS key spec | Hard-coded `KeySpec::EccSecgP256K1` in `src/services/aws_kms_client_service.rs`. |
| Sign / verify | `SigningAlgorithmSpec::EcdsaSha256`, `MessageType::Digest`. |
| Digest handling | Casper and Cosmos: SHA-256 of the 32-byte transaction hash, then KMS signs that digest. Ethereum: the caller-supplied Keccak-256 hash is signed as a digest. |
| Public keys | WASM helpers convert KMS SPKI to compressed secp256k1 hex. |
| Signatures | WASM `convert` turns KMS DER into 64-byte `r\|\|s` hex. Ethereum appends recovery `v`. Casper prefixes `02`. |
| HTTP / MCP | `/createKey`, `/signTransactionHash`, `/signTransaction`, `/verifySignature`. MCP tools wrap the same secp256k1 contract (`mcp/src/tool_args.rs`, `mcp/src/server.rs`). |

A Bitcoin adapter would be a new chain mode, new digest and encoding rules, and a custody backend that can produce the encodings Bitcoin actually verifies. P-521 ECDSA from KMS is not that encoding.

## 2. Proposal timeline

Bitcoin has not activated a replacement for secp256k1. The public record as of 26 December 2026 is a set of competing drafts.

| Date | Source | What it says |
| --- | --- | --- |
| 7 Dec 2026 | [Design for a Bitcoin cryptography upgrade](https://delvingbitcoin.org/t/design-for-a-bitcoin-cryptography-upgrade/3338) (AntoineP) | New P2MR-like output. PQC leaves: SHRINCS, SHRINCS+P-521, or SHRINCS+P-521+secp256k1. ECC leaves: P-521 or P-521+secp256k1. ECC leaves may later be disabled; wallets **must** keep a SHRINCS spend path. Tripwire to disable P-521. |
| 8 Dec 2026 | Same thread, edit note | Hybrid secp256k1 added to both leaf versions. |
| 10 Dec 2026 | [BIP 363 draft PR #2407](https://github.com/bitcoin/bips/pull/2407) | SHRINCS submitted to the BIPs repository. Number assigned 15 Dec 2026. Status: Draft, version 0.2.0. |
| 17 Dec 2026 | [Waystone](https://delvingbitcoin.org/t/waystone-bitcoin-cryptography-upgrade-proposal/3789) (sipa) | Revision of the 7 Dec design. Tripwire and mandatory SHRINCS backup dropped. One P2MR leaf type. Public-key prefix selects secp256k1, secp521r1, SHRINCS, or hybrids. Standalone secp256k1 is excluded. P-521 is Schnorr, 66-byte keys, 131-byte signatures. |
| undated draft, retrieved 26 Dec 2026 | [Hashstone `bip-tapscript-c2.md`](https://github.com/bitcoin-hashstone/bips/blob/hashstone/bip-tapscript-c2.md) and [`bip-p521-schnorr.md`](https://github.com/bitcoin-hashstone/bips/blob/hashstone/bip-p521-schnorr.md) | Competing tapscript leaf `0xc2`. Key type selected by length: 32 / 48 / 66 bytes. P-521 Schnorr signatures are **132** bytes. Standalone secp256k1 remains allowed. |
| 26 Dec 2026 | [Earlier version write-up](https://ellipticcurve.net/proposals/cryptography-upgrade) | Describes Waystone and Hashstone as the two leading proposals after the 17 Dec revision. |

Issue #109 asked specifically about the 7 Dec design and its 8 Dec hybrid-secp256k1 revision. Those texts are historical. Waystone is the authors’ later revision of that design. Hashstone is a separate draft family. Neither is a consensus rule.

### 2.1 Common building blocks

**P2MR (BIP 360).** Draft consensus soft fork. Commits to a Merkle root of scripts and removes the Taproot key-path spend. Assigned 18 Dec 2024. Status Draft. [BIP 360](https://github.com/bitcoin/bips/blob/master/bip-0360.mediawiki), [bitcoin.org copy](https://bitcoin.org/bip/360/). P2MR itself adds no new signature scheme.

**SHRINCS (BIP 363).** Draft specification, version 0.2.0 (10 Dec 2026). Hash-based, SHA-256 only, NIST category 1. Public key 48 bytes: `pk_seed \|\| sl_root \|\| sf_root`. Stateful signatures 548–4615 bytes. Stateless signatures 5777 bytes. Either component verifies. The stateless component is SLH-DSA (FIPS 205) with a **non-standard** parameter set (signature budget 2^40, not the standardized 2^64). [Draft text](https://raw.githubusercontent.com/SHRINCS/bips/shrincs-bip/bip-0363.md), [PR](https://github.com/bitcoin/bips/pull/2407).

BIP 363 signs a caller-supplied message plus a context string. Hashstone’s leaf `0xc2` sets that context to the 17 ASCII bytes `bitcoin/tapscript` and uses the BIP 342 tapscript sighash, with `tapleaf_hash` computed under leaf version `0xc2`. The 32-byte TapSighash is the message. Waystone has not published an equivalent assigned BIP in this survey.

**P-521.** Both Waystone and Hashstone specify **Schnorr** over secp521r1, not ECDSA. Hashstone’s draft uses 66-byte packed points and 132-byte signatures (`r` is a 66-byte point, `s` is 66 bytes). Waystone’s 17 Dec post says 66-byte keys and **131-byte** signatures. Those encodings are not interchangeable until a single specification wins. AWS KMS P-521 is ECDSA with DER signatures (see §3).

### 2.2 Spending rules still in flux

| Topic | 7 Dec design | Waystone (17 Dec) | Hashstone leaf 0xc2 |
| --- | --- | --- | --- |
| Output | P2MR-like Merkle root | P2MR as in BIP 360 | P2TR or P2MR |
| Key typing | Two leaf versions (PQC vs ECC) | Prefix byte on every public key | Public-key length |
| Standalone secp256k1 | Originally excluded; 8 Dec added hybrids | Hybrid only | Allowed (32-byte keys) |
| P-521 alone | ECC leaf | Allowed | Allowed (66-byte keys) |
| SHRINCS backup | Required | Optional | Wallet policy |
| Tripwire / expected P-521 disable | Yes | Dropped | Not part of the leaf spec |
| Stack item limit | Not fully specified in the design post | Raised for some opcodes | 6,000 bytes in 0xc2 |
| Sighash | Not specified in the design post | BIP 342 semantics claimed | BIP 342 + `key_version` + leaf 0xc2 |

Until one of these is an assigned, numbered consensus BIP with frozen encodings, this API should not emit Bitcoin signatures.

### 2.3 SHRINCS fallback and state

BIP 363 requires a stateless path whenever stateful counters are missing, rolled back, or exhausted. The 7 Dec design additionally required a SHRINCS spend path so funds stay spendable if P-521 leaves are disabled. Waystone dropped that consensus requirement; wallets can still add a SHRINCS leaf.

Stateful signing is a different custody problem from the stateless path:

- The state counter must increment in durable storage **before** the signature is released, and must never decrement.
- Counters must not be backed up and restored, exported, or held in unprotected storage.
- Concurrent signing is forbidden.
- If correct state is unavailable, the signer must use the stateless path.

BIP 363 also states that comprehensive test vectors covering every algorithm are still TODO and are required to move the draft from Draft to Complete. The published Python reference is demonstration-only and does not manage state.

## 3. What AWS KMS supports today

From the [KMS key spec reference](https://docs.aws.amazon.com/kms/latest/developerguide/symm-asymm-choose-key-spec.html) and [Sign API](https://docs.aws.amazon.com/kms/latest/APIReference/API_Sign.html), retrieved 26 December 2026:

| Need | AWS KMS today |
| --- | --- |
| secp256k1 ECDSA | `ECC_SECG_P256K1` + `ECDSA_SHA_256`. This API uses it. |
| P-521 ECDSA | `ECC_NIST_P521` + `ECDSA_SHA_512`. Documented. DER signature per ANSI X9.62 / RFC 3279. `DIGEST` length must match SHA-512 (64 bytes). `RAW` hashes the message with SHA-512 inside KMS. |
| P-521 Schnorr | **Not a KMS signing algorithm.** Sign `SigningAlgorithm` values are RSA, ECDSA, SM2DSA, `ML_DSA_SHAKE_256`, Ed25519. |
| ML-DSA | `ML_DSA_44` / `65` / `87` + `ML_DSA_SHAKE_256`. [Post-quantum keys](https://docs.aws.amazon.com/kms/latest/developerguide/pqkeys.html). Separate from SHRINCS. Interop is #107. |
| SLH-DSA | **No KMS key spec.** AWS lists SLH-DSA as an acceptable signature algorithm in [prescriptive guidance](https://docs.aws.amazon.com/prescriptive-guidance/latest/encryption-best-practices/aws-cryptography-services.html); that is not a KMS key type. |
| SHRINCS | **No KMS key spec.** SHRINCS is not FIPS 205 SLH-DSA with a standard parameter set, and it adds a stateful FXMSS component. |

Key specs are fixed at `CreateKey`. Changing algorithm means a new key. See the [retirement runbook](secp256k1-retirement-runbook.md).

### 3.1 Can the proposed P-521 profile be expressed through KMS?

**ECDSA P-521, yes, with caveats.** #107 recorded a 9 December 2026 LocalStack 4.14.0 smoke test: `ECC_NIST_P521` CreateKey / GetPublicKey / Sign / Verify passed for RAW and 64-byte DIGEST with `ECDSA_SHA_512`. The AWS sandbox round trip was still open on that issue. #108 is the planned API profile for that KMS behavior. It would produce DER ECDSA signatures and SPKI public keys, which is what KMS returns.

**Bitcoin P-521 Schnorr, no.** Neither Waystone nor Hashstone verifies KMS `ECDSA_SHA_512` signatures. A KMS P-521 key cannot emit 131- or 132-byte Schnorr signatures, 66-byte packed points, or SHAKE256 challenges. Using KMS for the classical Bitcoin option would require either:

1. Bitcoin adopting P-521 **ECDSA** (Waystone explicitly considered ECDSA and set it aside), or
2. A different signer that implements the chosen Schnorr profile, with KMS unused for that path.

Message semantics if someone later mapped a 32-byte TapSighash onto KMS ECDSA: KMS `DIGEST` for `ECDSA_SHA_512` wants 64 bytes. A 32-byte sighash would have to be passed as `RAW` (KMS would SHA-512 it) or padded/hashed to 64 bytes by a rule Bitcoin does not currently specify. That mapping is undefined. Do not invent it in this API.

### 3.2 LocalStack

This repo pins `localstack/localstack:4.14.0` (`docker/Dockerfile-localstack`). #107 found secp256k1 and P-521 signing worked on that image, and `ML_DSA_65` CreateKey failed with `UnsupportedOperationException`. LocalStack’s [KMS docs](https://docs.localstack.cloud/aws/services/kms/) list Sign, Verify, GetPublicKey, DisableKey, and ScheduleKeyDeletion as implemented. They do not document SHRINCS or SLH-DSA. LocalStack success is evidence about the emulator, not about AWS production. #107 still lists the AWS sandbox round trip as open.

## 4. Custody backends for a future adapter

Evaluate backends against **published interoperability vectors**, not against a successful KMS Sign call.

### 4.1 Stateless SHRINCS

This is the path BIP 363 requires when state is missing, and the path a custodian can reason about without rollback-resistant counters.

| Backend | Fit | Gap |
| --- | --- | --- |
| AWS KMS | None today | No SHRINCS or SLH-DSA key spec. |
| AWS CloudHSM | None documented for SHRINCS | [PKCS #11 key types](https://docs.aws.amazon.com/cloudhsm/latest/userguide/pkcs11-key-types.html) (retrieved 26 Dec 2026) list EC (including secp256k1 and P-521) and ML-DSA. SLH-DSA and SHRINCS are absent. |
| Software signer using the BIP 363 reference | Useful for vectors only | Spec says the Python implementation is not for production, does not protect seeds, and does not manage state. |
| Future HSM with custom SLH-DSA parameters | Possible later | SHRINCS stateless signing matches FIPS 205 algorithms with a non-standard parameter set. A device that only offers standardized SLH-DSA parameter sets still cannot produce SHRINCS signatures. |
| ML-DSA on KMS or CloudHSM | Wrong algorithm | Different public keys, signatures, and security assumptions. Bitcoin drafts currently reject ML-DSA as the first PQ scheme. |

A custody adapter for stateless SHRINCS needs: 48-byte public keys, 5777-byte signatures, the Bitcoin context string once a tapscript BIP freezes it, and verification against independent vectors. Until BIP 363 publishes those vectors, interoperability cannot be claimed.

### 4.2 Stateful SHRINCS (separate evaluation)

Do not treat this as a configuration flag on the stateless path. A stateful signer must prove:

- Durable, rollback-resistant counter storage.
- Counter increment persisted before the signature is returned.
- Single-flight signing per key (no concurrent use of one counter).
- Backup and restore that **cannot** rewind the counter; restore falls back to stateless signing.
- Exhaustion handling that switches to the stateless path.
- Multi-instance deployments that cannot share a key without a linearizable counter.

AWS KMS has no primitive for this. An HSM-backed design would still need an external counter store that meets the BIP 363 rules, or HSM firmware that owns the counter.

### 4.3 P-521 classical option

| Profile | KMS | Bitcoin drafts |
| --- | --- | --- |
| P-521 ECDSA (`ECC_NIST_P521` / `ECDSA_SHA_512`) | Yes | Not what Waystone or Hashstone verify |
| P-521 Schnorr (66-byte keys, 131- or 132-byte signatures) | No | Proposed; encoding still disagrees across drafts |

#108’s planned P-521 profile is the KMS ECDSA profile. It is useful for generic signing and for #107 evidence. It is not a Bitcoin spend path.

Hybrid constructions (P-521+SHRINCS, and those plus secp256k1) need both component signatures. This API can only contribute secp256k1 ECDSA today. A hybrid spend would still need a Schnorr or SHRINCS signer beside it.

## 5. Compatibility gaps

1. No Bitcoin chain mode, address type, or sighash in this repository.
2. KMS cannot produce P-521 Schnorr or SHRINCS signatures.
3. P-521 signature length is not agreed (Waystone 131 bytes vs Hashstone 132 bytes).
4. Key typing is not agreed (prefix byte vs key length; standalone secp256k1 allowed or not).
5. BIP 363 test vectors are incomplete.
6. BIP 360 and BIP 363 are Draft. Hashstone BIPs have no assigned numbers. Waystone is a Delving post, not a BIP.
7. WASM helpers (`public_key`, `convert`, `verify`, `address_eth`, `address_cosmos`, `recover_v`) assume secp256k1 encodings.
8. HTTP and MCP assume a 32-byte transaction hash and secp256k1 keys.
9. LocalStack 4.14.0 does not stand in for an AWS sandbox, and #107 has not finished that sandbox check.
10. ML-DSA on KMS does not satisfy the current Bitcoin drafts.

## 6. When to implement

Do not start a Bitcoin adapter, SHRINCS signer, or P-521 Schnorr path until **all** of the following are true:

1. A single spending-rule set is written as an assigned BIP (or an equivalent frozen spec) with sighash, public-key encoding, signature encoding, leaf version, and stack limits.
2. That spec’s P-521 profile is identified as Schnorr or ECDSA, with one signature length.
3. Reference code and complete test vectors exist for every algorithm the adapter would call, including invalid cases.
4. A custody backend can produce those exact encodings, and independent verification of the vectors succeeds.
5. For any stateful SHRINCS path: a written state-management design covering durability, concurrency, rollback, and backup restore, reviewed separately from the stateless path.
6. Product intent: this service is asked to custody Bitcoin keys, not only to watch the discussion.

A **regtest prototype** is justified only after items 1–4. Until then, keep this note updated and keep #107 / #108 on the KMS P-521 ECDSA track.

Signals that should trigger a documentation refresh, without yet triggering implementation:

- BIP 363 advances past Draft or publishes complete vectors.
- Waystone or Hashstone is assigned BIP numbers.
- AWS adds an SLH-DSA or other hash-based KMS key spec.
- A public HSM documents SHRINCS or the BIP 363 parameter set.
- #108 lands a P-521 ECDSA profile (update §3.1; still not a Bitcoin spend path).

## 7. Source list

| Source | Retrieved | URL |
| --- | --- | --- |
| Delving: Design for a Bitcoin cryptography upgrade | 26 Dec 2026 | https://delvingbitcoin.org/t/design-for-a-bitcoin-cryptography-upgrade/3338 |
| Delving: Waystone | 26 Dec 2026 | https://delvingbitcoin.org/t/waystone-bitcoin-cryptography-upgrade-proposal/3789 |
| BIP 360 P2MR | 26 Dec 2026 | https://github.com/bitcoin/bips/blob/master/bip-0360.mediawiki |
| BIP 363 SHRINCS draft 0.2.0 | 26 Dec 2026 | https://raw.githubusercontent.com/SHRINCS/bips/shrincs-bip/bip-0363.md |
| BIP 363 PR #2407 | 26 Dec 2026 | https://github.com/bitcoin/bips/pull/2407 |
| Hashstone tapscript 0xc2 draft | 26 Dec 2026 | https://github.com/bitcoin-hashstone/bips/blob/hashstone/bip-tapscript-c2.md |
| Hashstone P-521 Schnorr draft | 26 Dec 2026 | https://github.com/bitcoin-hashstone/bips/blob/hashstone/bip-p521-schnorr.md |
| AWS KMS key specs | 26 Dec 2026 | https://docs.aws.amazon.com/kms/latest/developerguide/symm-asymm-choose-key-spec.html |
| AWS KMS Sign | 26 Dec 2026 | https://docs.aws.amazon.com/kms/latest/APIReference/API_Sign.html |
| AWS KMS post-quantum keys | 26 Dec 2026 | https://docs.aws.amazon.com/kms/latest/developerguide/pqkeys.html |
| AWS CloudHSM PKCS #11 key types | 26 Dec 2026 | https://docs.aws.amazon.com/cloudhsm/latest/userguide/pkcs11-key-types.html |
| LocalStack KMS | 26 Dec 2026 | https://docs.localstack.cloud/aws/services/kms/ |
