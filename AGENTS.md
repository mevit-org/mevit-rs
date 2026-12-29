# AGENTS.md

## Repo shape

- Rust workspace (edition 2024, resolver 3) with one library crate, `crates/mevit`: a JSON-RPC client for MEV builder endpoints (`eth_sendBundle`, `eth_sendBlobs`, private tx methods, bundle stats, etc.).
- Root `Cargo.toml` is workspace-only (no `[package]`); members are `crates/*`. There are no binaries, so `cargo run` fails. Runnable examples live in `crates/mevit/examples/`.
- No README. CI (`.github/workflows/ci.yml`) is the source of truth for verification: fmt check, `cargo check --workspace --all-targets --no-default-features`, clippy with `-D warnings --all-features`, tests with no default features, each feature individually, and all features. `Cargo.lock` is gitignored and untracked.

## Features and examples

- Builder modules are opt-in features named after the module: `titan`, `quasar`, `eureka`, `bombora`. Default features are empty; modules are gated in `lib.rs` via `#[cfg(feature = "...")]`.
- Tests in builder modules only compile/run when their feature is enabled.
- `builder_stats` requires all four features (`required-features`), so run it with `--all-features`:
  `cargo run -p mevit --all-features --example builder_stats`.
  Other examples (`send_bundle`, `send_blobs`, `send_private_transaction`) need no features; required env vars are documented at the top of each example file.

## Architecture and conventions

- `Client` (`client.rs`) holds a `url::Url` and a `jsonrpsee` HTTP client, built via `bon`: `Client::builder().url(url).build()`, with optional `.signer(PrivateKeySigner)`.
- Signing is a tower HTTP middleware (`SigningLayer`) that adds `x-flashbots-signature: <address>:<signature>` when a signer is configured: EIP-191 `sign_message_sync` over the UTF-8 bytes of the `{:#x}`-formatted keccak256 of the exact serialized request body. Unsigned clients omit the header.
- RPC methods live in `impl Client` blocks split by domain: `bundle.rs`, `transactions.rs`, `blobs.rs`, plus builder-specific `titan.rs`, `quasar.rs`, `eureka.rs`, `bombora.rs`. Add methods to the matching module.
- Methods call `self.http.request("<rpc_method>", (params,)).await?` and return `jsonrpsee::core::client::Error` directly; there is no crate-local error wrapper.
- Use focused `alloy_rpc_types_mev::*` / `alloy_primitives` types rather than the full `alloy` meta crate.
- Builder stats modules intentionally define module-local `BundleStats`/`BundleStatus` serde types; duplicate names across modules are expected. Preserve each module's wire keys/attributes and decoding behavior:
  - Titan/Bombora/Eureka use camelCase `bundleHash` param; Quasar uniquely uses snake_case `bundle_hash`.
  - Quasar normalizes statuses (ignores `_`/`-`, case-insensitive) and rejects unknown values.
  - Eureka maps unknown statuses to `Received` and unknown `FailureReason` values to `Other`.
  - Bombora defines `PammStatus` with camelCase wire values.

## Tests

- Tests are inline `#[cfg(test)]` modules using `tokio::test` and `client::test_utils::mock_server`, an axum-backed local mock JSON-RPC server capturing each request's JSON, headers, and raw body (`server.url()`, `server.next_request().await`, `request.header(name)`). No network/external RPC needed.
- `client::test_utils` is `#[cfg(test)]` and `pub(crate)`, so tests must live inside the crate (no `tests/` integration tests importing it). `mock_server(result)` returns the same `result` for every request.
- Tests assert method names, param shapes, and (for signing) the signature header and recovered signer. Update wire-shape assertions when changing RPC types or serde attributes.

## Commands

Run from the workspace root:

- Build: `cargo build --workspace --all-features`
- Test all: `cargo test --workspace --all-features`
- Test default features: `cargo test --workspace --no-default-features`
- Test one feature: `cargo test -p mevit --no-default-features --features titan`
- Single test: `cargo test -p mevit --all-features <test_name>`
- Lint: `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- Format: `cargo fmt --all` (CI checks with `--check`)

Shared dependency versions and features live in root `[workspace.dependencies]`; member manifests use `.workspace = true`. `tokio` and `axum` are dev-dependencies of `mevit` (`axum` backs the mock server).
