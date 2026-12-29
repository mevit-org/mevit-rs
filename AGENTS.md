# AGENTS.md

## Repo state

- Rust workspace with one library crate, `crates/mevit`: a JSON-RPC client for MEV builder endpoints (`eth_sendBundle`, `eth_sendBlobs`, private tx methods, bundle stats, etc.).
- Root `Cargo.toml` is workspace-only (no `[package]`); members use the `crates/*` glob. No `bin` targets exist, so plain `cargo run` fails; runnable usage examples live in `crates/mevit/examples/` (`cargo run -p mevit --example <name>`).
- No README; `.github/workflows/ci.yml` runs fmt check, clippy with `-D warnings`, and tests for default, each builder feature, and all features on push/PR. `Cargo.lock` is present locally but gitignored (CI does not use `--locked`).

## Architecture and conventions

- `Client` (`client.rs`) holds a `url::Url` and a `jsonrpsee` HTTP client. It is constructed through `bon`: `Client::builder().url(url).build()`, with optional `.signer(PrivateKeySigner)`.
- Signing uses a tower HTTP middleware (`SigningLayer`) to add `X-Flashbots-Signature` to every request: EIP-191 `personal_sign` over the UTF-8 bytes of the `0x`-prefixed keccak256 of the exact serialized request body. Some builder calls require it; others accept unsigned requests.
- RPC methods live in `impl Client` blocks split by domain: `bundle.rs`, `transactions.rs`, `blobs.rs`, and builder-specific modules `titan.rs`, `quasar.rs`, `eureka.rs`, `bombora.rs`. Add new methods to the matching module (or a new module wired into `lib.rs`).
- Builder-specific modules are opt-in Cargo features named after the module (`titan`, `quasar`, `eureka`, `bombora`), off by default and gated in `lib.rs` via `#[cfg(feature = "...")]`. Tests in those modules only compile/run when the feature is enabled; the `builder_stats` example has `required-features` for all four. For rust-analyzer, enable all features (`cargo.features = "all"`); Neovim's rustaceanvim config sets this globally.
- Use `alloy_rpc_types_mev::*` types where available (not the full `alloy` meta crate). Builder stats modules intentionally define their own module-local `BundleStats`/`BundleStatus` serde types and deserialization rules; duplicate type names across modules are expected. Preserve each module's wire keys/attributes and decoding behavior (e.g. `bundleHash` vs Quasar's `bundle_hash`; Quasar normalizes statuses and rejects unknown ones, while Eureka maps unknown status to `Received` and unknown failure reasons to `Other`).
- Methods call `self.http.request("<rpc_method>", (params,)).await?` and return `jsonrpsee::core::client::Error` directly; there is no crate-local error wrapper.

## Tests

- Tests are inline `#[cfg(test)]` modules using `tokio::test` and `client::test_utils::mock_server`, an axum-backed local mock JSON-RPC server that captures each request's JSON, headers, and raw body. Use `server.url()`, `server.next_request().await`, and `request.header(name)`; no external RPC or network access is needed.
- `client::test_utils` is `#[cfg(test)]` and `pub(crate)`, so tests must live inside the crate (no `tests/` integration tests importing it). `mock_server(result)` returns the same `result` for every request.
- Tests assert serialized method names, param shapes, and (for signing) the `X-Flashbots-Signature` header and recovered signer address. Update/add wire-shape assertions when changing RPC types or serde attributes.

## Commands

Run from the workspace root:

- Build: `cargo build --workspace --all-features` (omit `--all-features` for the default feature set)
- Test all: `cargo test --workspace --all-features`; default features only: `cargo test --workspace`; single feature: `cargo test -p mevit --features titan`; single test: `cargo test -p mevit --all-features <test_name>`
- Lint: `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- Format: `cargo fmt --all`

Edition is 2024 with resolver 3 (verified with Rust 1.101).

## Dependency conventions

- Shared versions live in root `[workspace.dependencies]`: `alloy-primitives` (`k256`), `alloy-rpc-types-mev`, `alloy-signer`, `alloy-signer-local`, `serde` (derive), `serde_json`, `tokio` (`macros`, `net`, `rt`, `rt-multi-thread`, `sync`), `bon`, `jsonrpsee` (`http-client`), `tower`, `url`, `axum`. Depend on these focused alloy crates rather than the full `alloy` meta crate; keep dependency features minimal.
- Member manifests inherit package metadata with `.workspace = true` and reference shared deps via `dep.workspace = true`. `tokio` and `axum` are currently dev-dependencies of `mevit` (`axum` backs the test mock server).
