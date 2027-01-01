# AGENTS.md

## Repo shape

- Rust workspace (edition 2024, resolver 3) with one library crate, `crates/mevit`: a JSON-RPC client for MEV builder endpoints (`eth_sendBundle`, `eth_sendBlobs`, private tx methods, bundle stats, etc.).
- Root `Cargo.toml` is workspace-only (no `[package]`); members are `crates/*`. There are no binaries, so `cargo run` fails. Runnable examples live in `crates/mevit/examples/`.
- `README.md` documents the public API and usage. CI (`.github/workflows/ci.yml`) is the source of truth for verification: fmt check, `cargo check --workspace --all-targets --no-default-features`, clippy with `-D warnings --all-features`, tests with no default features, each feature individually, and all features. `Cargo.lock` is gitignored and untracked.

## Features and examples

- There is one opt-in feature, `stats`, which gates `src/stats.rs`. Default features are empty; the module is gated in `lib.rs` via `#[cfg(feature = "stats")]`.
- Tests in `stats` submodules only compile/run when the `stats` feature is enabled.
- `builder_stats` requires the `stats` feature (`required-features = ["stats"]`), so run it with `--features stats` or `--all-features`:
  `cargo run -p mevit --features stats --example builder_stats`.
  Other examples (`send_bundle`, `send_blobs`, `send_private_transaction`) need no features; required env vars are documented at the top of each example file.

## Architecture and conventions

- `Client` (`client.rs`) holds a private `url` field (exposed through `url()`) and, under the `stats` feature, a private `stats_url` field (exposed through `stats_url()`), plus jsonrpsee HTTP clients, built via `bon`: `Client::builder().url(url).build()`, with optional `.signer(PrivateKeySigner)` or `.signer(&PrivateKeySigner)` (both accepted via `SignerInput`), `.request_timeout(Duration)`, and `.connect_timeout(Duration)`. The `.stats_url(url)` builder option, `stats_url()` getter, and stats HTTP client are gated behind the `stats` feature. `url` and `stats_url` accept any string-like input (`&str`, `String`, `url::Url`) via `UrlInput`; parsing and HTTP construction errors are returned from `Client::builder().build()` as `Error` (thiserror), separate from the `jsonrpsee::core::client::Error` returned by RPC methods. Stats methods route through an internal second HTTP client when `stats_url` is set, otherwise they fall back to the main client. Both endpoints share the same signer and timeout settings.
- Signing is a tower HTTP middleware (`SigningLayer`) that adds `x-flashbots-signature: <address>:<signature>` when a signer is configured: EIP-191 `sign_message_sync` over the UTF-8 bytes of the `{:#x}`-formatted keccak256 of the exact serialized request body. Unsigned clients omit the header.
- RPC methods live in `impl Client` blocks split by domain: `bundle/`, `transactions.rs`, `blobs.rs`, plus builder stats in `stats.rs` (with per-builder submodules). Add methods to the matching module.
- Methods call `self.request("<rpc_method>", (params,)).await` (builder stats methods use `self.stats_request("<rpc_method>", (params,)).await`), which dispatches through `send_request` with tracing logs, and return `jsonrpsee::core::client::Error` directly; there is no crate-local error wrapper.
- Use focused `alloy_rpc_types_mev::*` / `alloy_primitives` types rather than the full `alloy` meta crate.
- Builder stats submodules inside `stats.rs` intentionally define module-local `BundleStats`/`BundleStatus` serde types; duplicate names across submodules are expected. Preserve each submodule's wire keys/attributes and decoding behavior:
  - Titan/Bombora/Eureka use camelCase `bundleHash` param; Quasar uniquely uses snake_case `bundle_hash`.
  - Quasar normalizes statuses (ignores `_`/`-`, case-insensitive) and rejects unknown values.
  - Eureka maps unknown statuses to `Received` and unknown `FailureReason` values to `Other`.
  - Bombora defines `PammStatus` with camelCase wire values.

## Tests

- Tests are inline `#[cfg(test)]` modules using `tokio::test` and `client::test_utils::mock_server`, an axum-backed local mock JSON-RPC server capturing each request's JSON, headers, and raw body (`server.url()`, `server.next_request().await`, `request.header(name)`). No network/external RPC needed.
- `client::test_utils` is `#[cfg(test)]` and `pub(crate)`, so tests must live inside the crate (no `tests/` integration tests importing it). `mock_server(result)` returns the same `result` for every request; `mock_error_server(code, message)`, `mock_http_error_server(status)`, and `mock_delayed_server(result, delay)` cover JSON-RPC errors, HTTP errors, and timeouts.
- Tests assert method names, param shapes, and (for signing) the signature header and recovered signer. Update wire-shape assertions when changing RPC types or serde attributes.

## Commands

Run from the workspace root:

- Build: `cargo build --workspace --all-features`
- Test all: `cargo test --workspace --all-features`
- Test default features: `cargo test --workspace --no-default-features`
- Test stats feature: `cargo test -p mevit --no-default-features --features stats`
- Single test: `cargo test -p mevit --all-features <test_name>`
- Lint: `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- Format: `cargo fmt --all` (CI checks with `--check`)

Shared dependency versions and features live in root `[workspace.dependencies]`; member manifests use `.workspace = true`. `tokio` and `axum` are dev-dependencies of `mevit` (`axum` backs the mock server).
