# AGENTS.md

## Repo state

- Rust workspace with one library crate, `crates/mevit`: a JSON-RPC client for MEV builder endpoints (`eth_sendBundle`, `eth_sendBlobs`, private tx methods, bundle stats, etc.).
- Root `Cargo.toml` is workspace-only (no `[package]`); members use the `crates/*` glob. No binaries exist, so `cargo run` fails.
- No README or CI config; `Cargo.lock` is present locally but gitignored.

## Architecture and conventions

- `Client` (`client.rs`) holds a `url::Url` and a `jsonrpsee` HTTP client. It is constructed through `bon`: `Client::builder().url(url).build()`, with optional `.signer(PrivateKeySigner)`.
- Signing uses a tower HTTP middleware (`SigningLayer`) to add `X-Flashbots-Signature` to every request: EIP-191 `personal_sign` over the UTF-8 bytes of the `0x`-prefixed keccak256 of the exact serialized request body. Some builder calls require it; others accept unsigned requests.
- RPC methods live in `impl Client` blocks split by domain: `bundle.rs`, `transactions.rs`, `blobs.rs`, and builder-specific modules `titan.rs`, `quasar.rs`, `eureka.rs`, `bombora.rs`. Add new methods to the matching module (or a new module wired into `lib.rs`).
- Use alloy's existing `alloy::rpc::types::mev::*` types where available. Builder stats modules intentionally define their own module-local `BundleStats`/`BundleStatus` serde types and deserialization rules; duplicate type names across modules are expected. Preserve each module's wire keys/attributes (e.g. `bundleHash` vs Quasar's `bundle_hash`).
- Methods call `self.http.request("<rpc_method>", (params,)).await?`; `?` converts `jsonrpsee::core::client::Error` into `Error::Rpc` in `error.rs`.

## Tests

- Tests are inline `#[cfg(test)]` modules using `tokio::test` and `client::test_utils::mock_server`, an axum-backed local mock JSON-RPC server that captures each request's JSON, headers, and raw body. Use `server.url()`, `server.next_request().await`, and `request.header(name)`; no external RPC or network access is needed.
- Tests assert serialized method names, param shapes, and (for signing) the `X-Flashbots-Signature` header and recovered signer address. Update/add wire-shape assertions when changing RPC types or serde attributes.

## Commands

Run from the workspace root:

- Build: `cargo build --workspace`
- Test all: `cargo test --workspace`; single crate: `cargo test -p mevit`; single test: `cargo test -p mevit <test_name>`
- Lint: `cargo clippy --workspace --all-targets`
- Format: `cargo fmt --all`

Edition is 2024 with resolver 3 (verified with Rust 1.101).

## Dependency conventions

- Shared versions live in root `[workspace.dependencies]`: `alloy` (full + `rpc-types-mev`), `thiserror`, `serde` (derive), `serde_json`, `tokio` (full), `bon`, `jsonrpsee` (`http-client`), `tower`, `url`, `axum`.
- Member manifests inherit package metadata with `.workspace = true` and reference shared deps via `dep.workspace = true`. `tokio` and `axum` are currently dev-dependencies of `mevit` (`axum` backs the test mock server).
