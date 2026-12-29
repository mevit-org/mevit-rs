# AGENTS.md

## Repo state

- Rust workspace with one library crate, `crates/mevit`: a JSON-RPC client for MEV builder endpoints (`eth_sendBundle`, `eth_sendBlobs`, private tx methods, etc.).
- Root `Cargo.toml` is workspace-only (no `[package]`); members use the `crates/*` glob. No binaries exist yet, so `cargo run` fails.
- No README or CI config; `Cargo.lock` is present locally but gitignored.

## Architecture and conventions

- `Client` (`client.rs`) wraps a `url::Url` and a `jsonrpsee` HTTP client, constructed with `bon`: `Client::builder().url(url).build()`.
- RPC methods are `impl Client` blocks split by domain: `bundle.rs`, `transactions.rs`, `blobs.rs`, and builder-specific modules such as `titan.rs`, `quasar.rs`, `eureka.rs`, and `bombora.rs`. They accept `alloy::rpc::types::mev::*` (or module-local serde types) and call `self.http.request("<rpc_method>", (params,))`; errors unwrap into `Error::Rpc` from `jsonrpsee`.
- Add new RPC methods to the matching module (or a new module wired into `lib.rs`) and use alloy's existing MEV RPC types rather than redefining structs.
- Tests are inline `#[cfg(test)]` modules using `tokio::test` and `client::test_utils::mock_server`, a local TCP mock JSON-RPC server. They assert serialized method names and param shapes; no external RPC or network access is needed.

## Commands

Run from the workspace root:

- Build: `cargo build --workspace`
- Test all: `cargo test --workspace`; single crate: `cargo test -p mevit`; single test: `cargo test -p mevit <test_name>`
- Lint: `cargo clippy --workspace --all-targets`
- Format: `cargo fmt --all`

Edition is 2024 with resolver 3 (verified with Rust 1.101).

## Dependency conventions

- Shared versions live in root `[workspace.dependencies]`: `alloy` (full + `rpc-types-mev`), `thiserror`, `serde` (derive), `serde_json`, `tokio` (full), `bon`, `jsonrpsee` (`http-client`), `url`.
- Member manifests inherit package metadata with `.workspace = true` and reference shared deps via `dep.workspace = true`. `tokio` is currently a dev-dependency of `mevit`.
