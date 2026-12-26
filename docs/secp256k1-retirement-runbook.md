# secp256k1 retirement and key-migration runbook

Operator procedure for two events:

1. A chain this API serves stops accepting secp256k1 signatures, or
2. AWS KMS (or a replacement custody backend) stops allowing `ECC_SECG_P256K1` keys to sign.

This runbook matches the code on `dev` as of API **1.2.5**. It does not add a new signing profile. [#108](https://github.com/Interchouette-ITC/kms-secp256k1-api/issues/108) is planned work to add algorithm-aware signing, starting with P-521 if [#107](https://github.com/Interchouette-ITC/kms-secp256k1-api/issues/107) confirms provider behavior. Until that lands, this service can only create and use secp256k1 KMS keys.

Bitcoin’s proposed post-secp256k1 direction is tracked separately in [`bitcoin-post-secp256k1.md`](bitcoin-post-secp256k1.md). This API has no Bitcoin mode.

Issue: [#110](https://github.com/Interchouette-ITC/kms-secp256k1-api/issues/110).

## 1. Facts that constrain every migration

- AWS KMS **key spec is fixed at creation**. You cannot convert an `ECC_SECG_P256K1` key into another algorithm. Create a new key. [Key spec reference](https://docs.aws.amazon.com/kms/latest/developerguide/symm-asymm-choose-key-spec.html) (retrieved 26 Dec 2026).
- Asymmetric KMS keys have **no automatic rotation**. Rotation is “create a new key and move callers.”
- This API’s `CreateKey` always requests `ECC_SECG_P256K1`, `SIGN_VERIFY`, origin `AWS_KMS` (`src/services/aws_kms_client_service.rs`).
- Sign and verify always use `ECDSA_SHA_256` and `MessageType::Digest`.
- `POST /createKey` returns `public_key` and `address` only. It does **not** return the KMS key id. Record the key id from AWS (`DescribeKey` / console). `GET /listKeys` can show key ids for enabled keys only.
- Aliases are the chain address or Casper public key: `alias/<address-or-pubkey>`. Signing resolves `alias/{key}`.
- `DELETE /deleteKey` requires `DELETE_MODE=true`. It deletes the alias, then calls `ScheduleKeyDeletion` with a **7-day** pending window. AWS allows 7–30 days; the default outside this API is 30. A key pending deletion cannot sign. Deletion can be cancelled until the window ends. After that the key material is gone. [Delete an AWS KMS key](https://docs.aws.amazon.com/kms/latest/developerguide/deleting-keys.html) (retrieved 26 Dec 2026).
- Prefer **disable** over delete while any funds, pending transactions, or rollback needs remain. This API has no disable endpoint; use the AWS console, CLI, or IAM.
- On-chain control moves only by each chain’s authorization rules. A new KMS key is a new public key and, on these three chains, a new account identifier unless the chain offers an in-place rekey.

## 2. Inventory of secp256k1 dependencies

### 2.1 Shared stack

| Component | Location | secp256k1 assumption |
| --- | --- | --- |
| KMS client | `src/services/aws_kms_client_service.rs` | Creates `ECC_SECG_P256K1`; signs with `ECDSA_SHA_256`. |
| Shared keys service | `src/services/keys_service.rs` | Converts DER signatures and SPKI public keys through WASM; Ethereum verify maps the public key to an address alias. |
| WASM helpers | `wasm/wasm.wasm`, `src/wasm_loader.rs`, `src/services/crypto_service.rs` | Exports `public_key`, `convert`, `unconvert`, `verify`, `verify_eip155`, `recover_v`, `address_eth`, `address_cosmos`. All of these are secp256k1 encodings. Source of the WASM module is not in this repo. |
| HTTP | `src/routes.rs` | `/createKey`, `/signTransactionHash`, `/signTransaction`, `/verifySignature`, optional `/listKeys` and `/deleteKey`. |
| MCP sidecar | `mcp/src/server.rs`, `mcp/src/tool_args.rs`, `mcp/src/client.rs` | Tools call the same HTTP routes. `kms_create_key` is documented as “create secp256k1 key”. Args are `keys` + 32-byte-style `hash_hex` / `transaction_hash`. No algorithm field. |
| Feature flags | `Cargo.toml` | `casper` (default), `ethereum`, `cosmos`, `all`. `BLOCKCHAIN_MODE` selects one mode per process. |
| LocalStack | `docker/Dockerfile-localstack`, `make test-localstack` | Image `localstack/localstack:4.14.0`, KMS only, region `eu-west-3`. |

Hash handling before KMS (`HashType` in `src/config.rs`):

- Casper and Cosmos: SHA-256 the 32-byte transaction hash, then KMS signs that digest.
- Ethereum: the Keccak-256 transaction hash is sent as the digest; KMS does not hash it again.

### 2.2 Ethereum

Code: `src/services/ethereum_keys_service.rs`.

| Item | Behavior in this API |
| --- | --- |
| Public key | Compressed secp256k1, 66 hex chars (`ETH_SECP_LEN`). |
| Alias / address | WASM `address_eth` → `0x` + 20-byte address. Alias is that address. |
| Transaction hash | 32-byte Keccak-256 (`H256`). |
| Signature | 64-byte `r\|\|s`, plus recovery `v` from WASM `recover_v` and `ETH_CHAIN_ID` (default `1`). |
| Verify | Local `verify_eip155`, then optional KMS verify after stripping `v`. |

**How control moves today.** An Ethereum EOA address is derived from the secp256k1 public key. This API cannot change that mapping. Practical options:

- **Move assets** to a new address controlled by a replacement key (works on any EVM chain that still accepts secp256k1). Requires a working **legacy** signer for every transfer, approval, and contract call that only the old key can authorize.
- **EIP-7702** (live since Pectra, 7 May 2025) can attach code to the same EOA. The original secp256k1 key **keeps** authority to send transactions and to replace the delegation. It does not retire secp256k1. [ethereum.org EIP-7702](https://ethereum.org/roadmap/pectra/7702/) (retrieved 26 Dec 2026).
- A protocol change that accepts a different curve or signature scheme on Ethereum is **not** live. Drafts such as [EIP-8164](https://eips.ethereum.org/EIPS/eip-8164) are not deployment instructions.

If Ethereum itself retired secp256k1 without a migration transaction type, EOAs that had not already moved assets would be stuck unless a successor rule existed. Watch Ethereum All Core Devs notes; do not assume a date.

**Legacy signer required for:** native and token transfers, `approve` / permit flows, contract admin calls, EIP-7702 authorization, and any off-chain signature (`personal_sign`, EIP-712) that counterparties still check with `ecrecover`.

### 2.3 Cosmos

Code: `src/services/cosmos_keys_service.rs`.

| Item | Behavior in this API |
| --- | --- |
| Public key | Compressed secp256k1, 66 hex chars. On-chain type written as `/cosmos.crypto.secp256k1.PubKey`. |
| Alias / address | WASM `address_cosmos` with `COSMOS_HRP` (default `cosmos`). |
| Transaction hash | 32-byte SHA-256 of the `SignDoc`. |
| Signature | 64-byte `r\|\|s`. |
| Account data | Fetches `account_number` and `sequence` from `COSMOS_REST_URL`. If the fetch fails, the service currently falls back to account number 0 / sequence 0. Do not migrate against that fallback. |

**How control moves today.** Cosmos SDK accounts are bound to the address derived from the public key. Typical SDK chains do **not** let this API rotate the secp256k1 key in place. [ADR-034](https://docs.cosmos.network/sdk/latest/reference/architecture/adr-034-account-rekeying) describes rekeying, but it is not a deployed guarantee on `cosmoshub-4` or on a random app-chain. Confirm the target chain.

Practical options:

- Create a new account from a new key and send bank balances, then handle staking, vesting, authz, and feegrant with the chain’s own messages. Each of those messages needs a working **legacy** signer until the last one lands.
- If the chain publishes a migration module (some EVM conversions do), follow **that** chain’s procedure. Do not invent a generic `Msg` here.

If the chain disabled secp256k1 verification, unsigned legacy accounts could not move funds unless a governance migration existed.

**Legacy signer required for:** `MsgSend` and every other authz-bearing message, staking withdraw/redelegate/undelegate, and any IBC transfer sourced from the old account.

### 2.4 Casper

Code: `src/services/casper_keys_service.rs`.

| Item | Behavior in this API |
| --- | --- |
| Public key | Compressed secp256k1 with Casper prefix `02` (68 hex chars, `CASPER_SECP_LEN`). |
| Alias | That prefixed public key. This API does **not** use the `account-hash-…` form as the alias. |
| Transaction hash | Casper transaction hash; KMS signs SHA-256 of that hash. |
| Signature | `02` \|\| 64-byte `r\|\|s`. |
| Other Casper key type | Casper also supports Ed25519 (`01` prefix). **This API cannot create or sign Ed25519 keys.** [Casper accounts and keys](https://docs.casper.network/concepts/accounts-and-keys) (updated 23 Dec 2026). |

**How control moves today.** A Casper account hash is derived from the creating public key. Associated keys and weights can authorize later transactions, including key-management actions, if thresholds allow. That is the in-place path: add a new associated key, raise its weight, then remove the secp256k1 key. Adding an Ed25519 associated key does not require a signature from the new key; the existing authorized key signs the key-management transaction. A separate Ed25519 signer is needed only for later transactions authorized solely by that key.

If Casper retired secp256k1 and the account’s only associated key was that secp256k1 key, the account could not authorize the key-management transaction. Add the replacement associated key **while secp256k1 signing still works**.

**Legacy signer required for:** the deploy/transaction that adds the new associated key, any spend before that change is final, and removal of the old key.

### 2.5 What this inventory does not cover

- Counterparties, exchanges, and allowlists that key off the old address.
- Off-chain systems that store `public_key` / `address` from `/createKey`.
- IAM policies that allow `kms:Sign` on `ECC_SECG_P256K1` only.
- Multi-region replicas (this API does not create them).

## 3. Decision criteria

Start a migration when any of these is true:

| Signal | Action |
| --- | --- |
| Chain governance or a scheduled upgrade disables secp256k1 verification, or announces a deadline | Migrate accounts on that chain before the deadline. Keep the legacy signer until the last on-chain change is final. |
| AWS announces deprecation, disablement, or a quota/policy block on `ECC_SECG_P256K1` | Stop creating new secp256k1 keys. Move signing to a backend that still offers secp256k1, or to a chain-accepted replacement algorithm once this API supports it. |
| Internal policy: no new secp256k1 keys | Gate `CreateKey` with IAM `kms:KeySpec` deny, and stop calling `/createKey` on this API. |
| Suspected secp256k1 weakness with funds still on old keys | Treat as an incident: inventory, stop new issuance, migrate assets while signing still works. Do not delete keys. |

Do **not** start deletion because a blog post or an unactivated BIP exists. Bitcoin drafts in [`bitcoin-post-secp256k1.md`](bitcoin-post-secp256k1.md) do not change Ethereum, Cosmos, or Casper rules.

Replacement algorithm:

- If the chain still requires secp256k1, the replacement key must still be secp256k1. The migration is custody or address rotation, not a curve change.
- If the chain accepts a new algorithm, wait until this API (or another approved signer) can produce that chain’s encoding. #108’s P-521 profile, when it lands, is KMS ECDSA P-521. That is not automatically valid on Ethereum, Cosmos, or Casper.

## 4. Operator actions

### 4.1 Stop new secp256k1 key creation

1. Stop calling `POST /createKey` and MCP `kms_create_key`.
2. In IAM, deny `kms:CreateKey` when `kms:KeySpec` is `ECC_SECG_P256K1` for the create principal (`KMS_CREATE_*` or the task role).
3. Leave sign credentials working. Migration spends need the legacy signer.
4. Record the time creation stopped. Any key created after that is an exception.

This API has no config flag that disables `/createKey` while leaving sign enabled. Enforce it outside the process (IAM, reverse proxy, or operator procedure).

### 4.2 Restrict legacy signing during migration

1. Allow `kms:Sign` only for the inventory of legacy key ids / aliases that still hold value or pending work.
2. Keep `DELETE_MODE=false` and `LIST_MODE=false` in production unless a named operator needs them.
3. Log every legacy sign. Reconcile against the migration ledger (§5.4).
4. Do not disable the last key that can authorize a Casper key-management transaction or an Ethereum/Cosmos sweep.

### 4.3 Disable legacy signing when required

Use this when the chain has already moved, or when policy forbids further secp256k1 signatures, **and** no remaining funds or pending transactions need the key.

1. Confirm §5.5 verification.
2. Disable the KMS key (`DisableKey`). Signing fails immediately (subject to KMS eventual consistency). The key can be re-enabled.
3. Remove or tighten IAM `kms:Sign` on that key.
4. Leave the key disabled through a monitoring window before any deletion decision (§6).

### 4.4 If signing is already unavailable

1. Stop retries that could double-spend if signing later returns.
2. `DescribeKey`: `Disabled`, `PendingDeletion`, `Unavailable`, or IAM deny.
3. If `PendingDeletion`, cancel deletion immediately if any asset or rollback still needs the key.
4. If the key is gone, funds on that secp256k1 account cannot be moved by this API. Recovery is a chain-specific governance or legal process, not a KMS restore. AWS does not restore deleted key material.
5. If only this API is down and KMS still signs, restore the API or sign with a break-glass KMS principal. Do not create replacement keys until you know whether the old signatures can still be produced.

## 5. Migration steps

Use disposable keys and worthless assets until §7 rehearsal has passed.

### 5.1 Inventory

For each chain mode this deployment runs:

1. Use AWS `ListAliases` (or an equivalent AWS-side inventory) to enumerate all aliases. `/listKeys` is only an enabled-asymmetric-key view and is insufficient for a complete migration inventory. Skip `alias/aws/`.
2. For each alias record: alias, KMS key id, key spec, key state, public key, chain address, account-hash (Casper), balances, staking, allowances, pending nonces/sequences, and owners.
3. Mark keys that must keep signing until a named on-chain transaction is final.

`/createKey` does not return `key_id`. Fill that column from KMS, not from the create response.

### 5.2 Provision replacement keys

Today this API can only mint another secp256k1 key. That is the correct replacement when the chain still requires secp256k1.

1. `POST /createKey` on a process in the target `BLOCKCHAIN_MODE`.
2. Store `public_key`, `address`, and the KMS key id from AWS.
3. Confirm `DescribeKey` shows `ECC_SECG_P256K1`, `SIGN_VERIFY`, `Enabled`.
4. Confirm the alias equals the chain identifier this API uses (`0x…`, bech32, or `02` + compressed key).
5. Fund the new account only after the alias resolves and a test signature verifies.

When #108 lands, a P-521 (or other) profile will be a **new** key spec. Do not point Ethereum, Cosmos, or Casper aliases at a non-secp256k1 key unless that chain verifies that profile.

### 5.3 Alias handling

- Aliases are unique per region. Creating `alias/<new-address>` does not move the old alias.
- Do **not** `UpdateAlias` the old address onto the new key. Callers and this API treat the alias as the chain identity. Pointing the old address alias at a new key makes `/signTransactionHash?keys=<old-address>` sign with the wrong key.
- Keep the old alias until the old key is retired. Then delete the alias as part of `deleteKey`, or delete the alias in AWS if you disabled the key without calling this API.
- Never reuse an alias string for a different chain mode in the same KMS account.

### 5.4 Dual-sign period and in-flight transactions

1. Freeze new business on the old address except migration transactions.
2. Record the last nonce (Ethereum), sequence (Cosmos), and pending Casper transactions.
3. Dual-sign window: old key still signs migration and residual traffic; new key signs only test traffic on the new account.
4. Reconcile:
   - Ethereum: pending nonce vs mined nonce; replace or wait out stuck transactions **before** sweeping.
   - Cosmos: sequence from a live REST node, not the API fallback of 0. Wait for inclusion.
   - Casper: pending deploys/transactions; wait for execution.
5. Sweep remaining value with the **legacy** signer.
6. Point application config at the new address / public key.
7. End the dual-sign window only when the old account’s relevant balances are zero (or intentionally abandoned and recorded).

### 5.5 On-chain migration by chain

**Ethereum**

1. From the old EOA, transfer native balance and tokens; revoke or replace allowances that should not survive.
2. Wait for the chain’s finality rule you operate under (at least enough confirmations that a reorg cannot revive the old balance).
3. On-chain change is final when those transfers are final **and** no remaining allowance or contract role still depends on the old key.
4. EIP-7702 delegation is optional UX, not retirement. The old key remains a root.

**Cosmos**

1. Use a live `COSMOS_REST_URL`. Confirm `account_number` and `sequence`.
2. Withdraw rewards, unbond or redelegate, move bank balances, revoke authz/feegrant as required.
3. On-chain change is final when those messages are committed and the old account cannot still move residual stake or vesting.
4. If the chain offers a dedicated migration message, use it and keep both signatures until the claim is committed.

**Casper**

1. If the account should keep its account hash: while the secp256k1 key can still sign, submit the key-management transaction that adds the replacement associated key and sets weights/thresholds. The existing secp256k1 key signs that transaction. The new associated key is a public-key payload and does not need to sign the add-key transaction. If the replacement key is Ed25519, a separate Ed25519-capable signer is needed only for later transactions authorized solely by that key.
2. If moving to a new account: transfer the main purse (and other purses) to the new public key.
3. On-chain change is final when the key-management or transfer transaction is executed and the old key’s weight is zero or the old purse is empty.
4. Do not remove the last key that meets the key-management threshold.

### 5.6 Verify before retiring the legacy key

All of the following must be true:

- [ ] Replacement key id, alias, public key, and address recorded.
- [ ] Test signature from the replacement key verified locally and, if used, via KMS.
- [ ] Old account balances and roles reconciled to zero or to an accepted remainder.
- [ ] No pending nonce, sequence, or Casper transaction on the old key.
- [ ] Application config, MCP clients, and allowlists updated.
- [ ] Dual-sign window closed.
- [ ] Disable-vs-delete decision recorded (§6).

### 5.7 Retire the legacy key

1. Disable the key. Confirm `Sign` fails.
2. Monitor for a defined window (at least several days; longer if unbonding or vesting remains).
3. Only after the separate deletion decision: enable `DELETE_MODE` for the operator, call `DELETE /deleteKey?key=<alias>`, or schedule deletion in AWS.
4. This API uses a 7-day pending window. During that window, cancel deletion if anything still needs the key.
5. After AWS deletes the key, the alias is gone and signatures cannot be produced again.

## 6. Distinct decision before any key deletion

Deletion is a separate approval from migration and from disable.

Approve deletion only when:

- The key is already disabled.
- §5.6 is complete.
- No rollback scenario in §8 still needs the key.
- The pending window is acceptable (this API: 7 days).
- An operator who can call `CancelKeyDeletion` is on call for that window.

If any box is unchecked, leave the key disabled and do not schedule deletion.

## 7. Rehearsal

Rehearse with disposable keys. Do not use production aliases.

### 7.1 LocalStack (KMS lifecycle)

LocalStack exercises KMS create / sign / disable / schedule-delete. It does **not** prove chain finality.

```bash
make docker-build-localstack
make docker-run-localstack   # http://localhost:4566
# API against LocalStack, one chain mode at a time:
TESTING_MODE=false AWS_MODE=true AWS_ENDPOINT=http://localhost:4566 \
  BLOCKCHAIN_MODE=ethereum \
  KMS_CREATE_ID=test KMS_CREATE_KEY=test \
  KMS_SIGN_ID=test KMS_SIGN_KEY=test \
  KMS_DELETE_ID=test KMS_DELETE_KEY=test \
  KMS_LIST_ID=test KMS_LIST_KEY=test \
  DELETE_MODE=true LIST_MODE=true \
  cargo run --features ethereum
```

Repeat with `BLOCKCHAIN_MODE=casper` and `BLOCKCHAIN_MODE=cosmos`. Cosmos signing still needs a reachable `COSMOS_REST_URL` if you sign full transactions.

Checklist:

- [ ] `POST /createKey` returns address and public key; KMS `DescribeKey` shows `ECC_SECG_P256K1`.
- [ ] Sign and verify a hash with the new key.
- [ ] Create a second key; confirm aliases differ; confirm you did **not** retarget the first alias.
- [ ] Disable the first key in LocalStack; confirm sign fails.
- [ ] Re-enable; confirm sign works (rollback of disable).
- [ ] `DELETE /deleteKey` schedules deletion; confirm sign fails; cancel deletion if the LocalStack/API path you use supports `CancelKeyDeletion`.
- [ ] `make test-localstack` still passes on the pinned image.

#107 found P-521 create/sign working on LocalStack 4.14.0 and ML-DSA create failing. That does not change this secp256k1 rehearsal. LocalStack is not an AWS sandbox.

### 7.2 Devnet / testnet (chain rules)

| Chain | Where to rehearse | What LocalStack cannot show |
| --- | --- | --- |
| Ethereum | A public testnet or a local devnet that accepts EIP-155 transactions | Nonce replacement, token allowances, finality |
| Cosmos | The target chain’s testnet, with a real REST endpoint | Sequence, staking, authz |
| Casper | Casper testnet | Associated-key weights, account-hash identity |

Chain-compatibility checklist:

- [ ] Replacement address format matches what this API emits for that mode.
- [ ] A transfer signed by the legacy key is accepted.
- [ ] After the sweep, the old account cannot move the migrated assets.
- [ ] Casper: associated-key update executed, or purse transfer executed.
- [ ] Cosmos: sequence advanced; REST was live.
- [ ] Ethereum: nonce gap closed.
- [ ] Application and MCP clients use the new identifier.

### 7.3 MCP

If operators use the sidecar, repeat create / sign / verify / delete through `kms_create_key`, `kms_sign_transaction_hash`, `kms_verify_signature`, and `kms_delete_key`. The sidecar has no extra algorithm support; it inherits the HTTP contract.

## 8. Rollback

| Stage | Rollback |
| --- | --- |
| Creation stopped, no keys moved | Re-enable `CreateKey` / IAM. No chain change. |
| Replacement key created, no funds moved | Abandon the unused key (disable, then delete only after §6). Keep the old key. |
| Dual-sign window, partial sweep | Stop sweeping. Old key still controls residual funds. Do not disable the old key. |
| Sweep complete, old key still enabled | Point config back only if funds can return; otherwise keep the new address and leave the old key enabled until the monitoring window ends. |
| Old key disabled | `EnableKey`. Confirm sign. Resume only if the chain still accepts secp256k1. |
| Deletion scheduled, window open | `CancelKeyDeletion`. Confirm `Enabled` or `Disabled` as intended. |
| Deletion finished | No KMS rollback. Chain funds that still needed that key are unrecoverable through this API. |

Never roll back by pointing the old alias at the new key.

## 9. Related documents

- [`OVERVIEW.md`](OVERVIEW.md) — API, env, LocalStack.
- [`mcp.md`](mcp.md) — MCP tools and LocalStack stack.
- [`bitcoin-post-secp256k1.md`](bitcoin-post-secp256k1.md) — Bitcoin draft tracking; not an operator migration for the chains this API serves.
- [#107](https://github.com/Interchouette-ITC/kms-secp256k1-api/issues/107), [#108](https://github.com/Interchouette-ITC/kms-secp256k1-api/issues/108) — P-521 / ML-DSA provider tests and the planned signing-profile work.
