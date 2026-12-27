# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Allowlisted signing profiles (`secp256k1` default, opt-in `p521`) resolved from key metadata
- Generic HTTP routes: `/signingProfiles`, `/keys`, `/sign`, `/verify`
- MCP tools for generic create / sign / verify
- LocalStack and mock coverage for P-521 RAW, 64-byte DIGEST, wrong-key, and wrong-algorithm checks
- ML-DSA-65 documented as unsupported on pinned LocalStack 4.14.0, with an extension point
- Docs: Bitcoin post-secp256k1 tracking note ([#109](https://github.com/Interchouette-ITC/kms-secp256k1-api/issues/109))
- Docs: secp256k1 retirement and key-migration runbook ([#110](https://github.com/Interchouette-ITC/kms-secp256k1-api/issues/110))

## [1.2.5] - 2026-12-22

### Changed

- Refresh embedded `wasm/wasm.wasm`
- Casper SDK: `casper-rust-wasm-sdk` 2.2.4, `casper-types` 8, client patch `casper_2.2.4`
- Dependency floor refresh
- MCP sidecar: `rmcp` 3.16

## [1.2.4] - 2026-11-23

Changed

Updated dependencies.

### Fixed

- Replace deprecated MCP server configuration alias to avoid build warnings.
- Isolate MCP tests' environment configuration in subprocesses for Rust 2024 compatibility.

## [1.2.3] - 2026-10-17

### Changed

- Patch release to rebuild Hub and GHCR images from current `dev`
- Dependency floors landed on `dev` since 1.2.2

## [1.2.2] - 2026-09-16

### Changed

- Refresh embedded `wasm/wasm.wasm` from `kms-secp256k1-api-wasm` v1.1.1
- MCP sidecar migrates from mcpkit to rmcp 3.1.2 (stdio + Streamable HTTP)
- Dependency floors and Dependabot / supply-chain hygiene since 1.2.1
- `k256` remains on 0.13.4 (cosmrs / ethers / casper-types require `^0.13`)

## [1.2.1] - 2026-08-05

### Security

- MCP: require `KMS_HOST_ROOT` (absolute host clone) when `KMS_API_ROOT=/workspace`; lifecycle start tools refuse unsafe bind roots that could create host `/workspace` on `/`. Product compose has no host data binds today - this closes the latent sock+/workspace path. See [`docs/mcp.md`](docs/mcp.md).

### Added

- Compose regression tests (product compose stay bind-free; MCP ops never call `docker-compose.mcp.yml`)
- `mcp/mcp.json.example` with `KMS_HOST_ROOT`

## [1.2.0] - 2026-08-02

### Added

- MCP sidecar package [`mcp/`](mcp/) (`kms-secp256k1-api-mcp`): Make/Docker lifecycle + HTTP API tools (stdio / Streamable HTTP on `:7790`); Docker image published to Hub + GHCR (`make mcp-docker-push-*`); transport + create/delete tests; see [`docs/mcp.md`](docs/mcp.md)

## [1.1.0] - 2026-08-01

First public release.

### Added

- HTTP API for secp256k1 key create, sign, verify, list, and delete
- Blockchain modes: Ethereum, Cosmos, and Casper
- AWS KMS backend for production key material, with a local testing mode
- Standalone Linux binary (WASM crypto module included; no sidecar file required)
- Optional on-disk WASM override via `./wasm/wasm.wasm` or `WASM_PATH`
- Docker images for the API and LocalStack-backed testing
- OpenAPI / Swagger UI

### Changed

- Dependency floor refresh to current crates.io max-stable for direct deps (`toml` 1.1.4, `axum-extra` 0.12, `base64` 0.23, AWS SDK floors, `utoipa` 5.5, `serial_test` 4, pinned minors)
- Lockfile refresh

### Notes

- Typed domain errors (`KmsError`) mapped to HTTP status and JSON responses
- Optional Cargo features select chain support (`casper` default; `all` for full image builds)
- `k256` remains on 0.13.4 (cosmrs / ethers / casper-types require `^0.13`)

[Unreleased]: https://github.com/Interchouette-ITC/kms-secp256k1-api/compare/v1.2.5...HEAD
[1.2.5]: https://github.com/Interchouette-ITC/kms-secp256k1-api/compare/v1.2.4...v1.2.5
[1.2.4]: https://github.com/Interchouette-ITC/kms-secp256k1-api/compare/v1.2.3...v1.2.4
[1.2.3]: https://github.com/Interchouette-ITC/kms-secp256k1-api/compare/v1.2.2...v1.2.3
[1.2.2]: https://github.com/Interchouette-ITC/kms-secp256k1-api/compare/v1.2.1...v1.2.2
[1.2.1]: https://github.com/Interchouette-ITC/kms-secp256k1-api/compare/v1.2.0...v1.2.1
[1.2.0]: https://github.com/Interchouette-ITC/kms-secp256k1-api/releases/tag/v1.2.0
[1.1.0]: https://github.com/Interchouette-ITC/kms-secp256k1-api/releases/tag/v1.1.0
