# kms-secp256k1-api

<p align="center">
  <img src="images/logo.png" alt="kms-secp256k1-api logo: blue elephant wearing a KMS blanket with a keyhole" width="320" />
</p>

AWS KMS-backed HTTP API for secp256k1 key operations (Ethereum, Cosmos, Casper) and Docker deployment.

Canonical repo: [Interchouette-ITC/kms-secp256k1-api](https://github.com/Interchouette-ITC/kms-secp256k1-api).

## Docs

| Doc | Description |
| --- | --- |
| [`OVERVIEW.md`](OVERVIEW.md) | Product overview, API, Docker, env |
| [`signing-profiles.md`](signing-profiles.md) | secp256k1 default, opt-in P-521, ML-DSA-65 extension point |
| [`Tutorial.md`](Tutorial.md) | Tutorial |
| [`mcp.md`](mcp.md) | MCP sidecar (Make/LocalStack + HTTP tools) |
| [`bitcoin-post-secp256k1.md`](bitcoin-post-secp256k1.md) | Bitcoin SHRINCS / P-521 tracking and custody gaps (#109) |
| [`secp256k1-retirement-runbook.md`](secp256k1-retirement-runbook.md) | Operator runbook: retire secp256k1 keys and migrate (#110) |
| [`CHANGELOG.md`](CHANGELOG.md) | Semver notes |
| [`docker/README.md`](../docker/README.md) | Image tags and registries |
| `make doc` → rustdoc | [GitHub Pages](https://interchouette-itc.github.io/kms-secp256k1-api/kms_secp256k1_api) |

## Quick start

```bash
make build
make test
make docker-build
make docker-run-test
```

MCP (agents / Cursor):

```bash
make run-mcp          # stdio
make run-mcp-http     # http://127.0.0.1:7790/mcp (host)
make mcp-http         # same URL via Docker sidecar image
```

See [`mcp.md`](mcp.md) and [`mcp/README.md`](../mcp/README.md).

Swagger UI (when running): `http://localhost:<APP_PORT>/docs/`

## Docker images

| Registry | Image |
| --- | --- |
| Docker Hub | `interchouette/kms-secp256k1-api`, `interchouette/kms-localstack`, `interchouette/kms-secp256k1-api-mcp` |
| Personal GHCR | `ghcr.io/groussac/kms-secp256k1-api`, `…/kms-localstack`, `…/kms-secp256k1-api-mcp` |
| Org GHCR | `ghcr.io/interchouette-itc/kms-secp256k1-api`, `…/kms-localstack`, `…/kms-secp256k1-api-mcp` |

```bash
docker pull interchouette/kms-secp256k1-api:dev
make docker-build-dev && make docker-push-dev
```

Details: [`docker/README.md`](../docker/README.md).

Not published to crates.io.

## License

MIT. See [`LICENSE`](../LICENSE).
