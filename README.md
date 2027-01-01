# mevit

An async Rust client library for submitting transactions, bundles, and blob bundles to Ethereum MEV builders over JSON-RPC.

`mevit` provides a small, typed wrapper around common MEV JSON-RPC methods such as `eth_sendBundle`, `eth_sendBlobs`, private transaction submission, and builder-specific bundle statistics. It uses [`jsonrpsee`](https://docs.rs/jsonrpsee) for transport and [`alloy`](https://docs.rs/alloy-primitives) primitives and MEV request/response types.

## Features

- Typed JSON-RPC client for MEV builder endpoints
- Optional Flashbots-compatible request signing (`X-Flashbots-Signature`)
- Bundle submission, simulation, cancellation, and MEV-Share methods
- Private transaction and raw transaction submission methods
- Blob transaction submission
- Opt-in builder stats modules for Titan, Quasar, Eureka, and Bombora
- Fully local mock-server test suite with request wire-shape assertions

## Installation

Add the crate from [crates.io](https://crates.io/crates/mevit) with Cargo:

```bash
cargo add mevit
```

Or add it manually to `Cargo.toml`:

```toml
[dependencies]
mevit = "0.12.0"
```

To enable builder stats methods, enable the `stats` feature:

```bash
cargo add mevit --features stats
```

Or in `Cargo.toml`:

```toml
[dependencies]
mevit = { version = "0.12.0", features = ["stats"] }
```

### Cargo features

`stats` is disabled by default.

| Feature | Enables                                                     |
| ------- | ----------------------------------------------------------- |
| `stats` | Builder stats methods and types in `mevit::stats`           |

## Quick start

```rust
use alloy_primitives::bytes;
use alloy_rpc_types_mev::EthSendBundle;
use mevit::Client;
use url::Url;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url: Url = "https://example-builder.invalid".parse()?;
    let client = Client::builder().url(url).build()?;

    let bundle = EthSendBundle {
        txs: vec![bytes!("0x1234")],
        block_number: 1,
        ..Default::default()
    };

    let response = client.send_bundle(bundle).await?;
    println!("bundle hash: {}", response.bundle_hash);
    Ok(())
}
```

`Client` is cheaply cloneable and can be shared across tasks.

## Client construction and signing

`Client` is constructed with the [`bon`](https://docs.rs/bon) builder API via `Client::builder()`:

```rust
use alloy_signer_local::PrivateKeySigner;
use mevit::Client;
use url::Url;

let url: Url = "https://example-builder.invalid".parse()?;
let signer: PrivateKeySigner = "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80".parse()?;

let client = Client::builder()
    .url(url)
    .signer(signer)
    .build()?;
```

HTTP timeouts can be configured with `.request_timeout(...)` and `.connect_timeout(...)`:

```rust
use std::time::Duration;

let client = Client::builder()
    .url(url)
    .request_timeout(Duration::from_secs(10))
    .connect_timeout(Duration::from_secs(3))
    .build()?;
```

`request_timeout` applies to the entire HTTP request, including connection setup and reading the response. `connect_timeout` only limits establishing the TCP connection. When unset, jsonrpsee's defaults apply (a 60 second request timeout and no separate connect timeout).

`.signer(...)` is optional and accepts either an owned `PrivateKeySigner` or a reference (`&signer`), so the caller can keep using the signer after building the client. When a signer is provided, every HTTP request gets an `x-flashbots-signature` header containing:

```text
<signer address>:<signature>
```

The signature is produced by signing the UTF-8 bytes of the `0x`-prefixed keccak256 hash of the exact serialized JSON request body with EIP-191 `personal_sign`. This matches the Flashbots builder authentication scheme. When no signer is configured, the header is omitted.

### Separate stats endpoints

Builder stats are usually served from a different host than the bundle submission RPC endpoint (for example, `stats.*` instead of `rpc.*`). The `stats_url` builder option and `Client::stats_url()` getter are only available when the `stats` feature is enabled. Configure `stats_url` on the client to route stats requests separately while keeping normal methods on `url`:

```rust
let client = Client::builder()
    .url("https://rpc.example-builder.invalid")
    .stats_url("https://stats.example-builder.invalid")
    .signer(signer)
    .build()?;
```

Both endpoints use the same signer when configured. If `stats_url` is omitted, stats methods use `url`; alternatively, build a dedicated client whose `url` is the stats endpoint. Use `client.url()` and `client.stats_url()` to inspect the configured endpoints; the URL fields are private so the endpoints cannot drift from the underlying HTTP clients.

All RPC methods return `Result<_, jsonrpsee::core::client::Error>` directly. Client construction returns `mevit::Error`, which distinguishes invalid endpoint URLs from underlying JSON-RPC client build failures.

## Supported RPC methods

### Bundles

Defined in `crates/mevit/src/bundle/` (`eth.rs` for `eth_*` methods, `mev.rs` for `mev_*` methods).

| Rust method                | JSON-RPC method            | Input                     | Output                  |
| -------------------------- | -------------------------- | ------------------------- | ----------------------- |
| `send_bundle`              | `eth_sendBundle`           | `EthSendBundle`           | `EthBundleHash`         |
| `send_end_of_block_bundle` | `eth_sendEndOfBlockBundle` | `EthSendEndOfBlockBundle` | `()`                    |
| `send_mev_bundle`          | `mev_sendBundle`           | `MevSendBundle`           | `EthBundleHash`         |
| `sim_mev_bundle`           | `mev_simBundle`            | `MevSendBundle`           | `SimBundleResponse`     |
| `cancel_bundle`            | `eth_cancelBundle`         | `EthCancelBundle`         | `()`                    |
| `call_bundle`              | `eth_callBundle`           | `EthCallBundle`           | `EthCallBundleResponse` |

### Transactions

Defined in `crates/mevit/src/transactions.rs`.

| Rust method                    | JSON-RPC method                 | Input                                            | Output   |
| ------------------------------ | ------------------------------- | ------------------------------------------------ | -------- |
| `send_raw_transaction`         | `eth_sendRawTransaction`        | `Bytes` (RLP-encoded signed tx)                  | `TxHash` |
| `send_private_raw_transaction` | `eth_sendPrivateRawTransaction` | `Bytes`, `Option<PrivateTransactionPreferences>` | `TxHash` |
| `send_private_transaction`     | `eth_sendPrivateTransaction`    | `EthSendPrivateTransaction`                      | `TxHash` |
| `cancel_private_transaction`   | `eth_cancelPrivateTransaction`  | `EthCancelPrivateTransaction`                    | `bool`   |

### Blobs

Defined in `crates/mevit/src/blobs.rs`.

| Rust method  | JSON-RPC method | Input          | Output |
| ------------ | --------------- | -------------- | ------ |
| `send_blobs` | `eth_sendBlobs` | `EthSendBlobs` | `()`   |

### Builder bundle statistics

Stats methods and types live in `crates/mevit/src/stats.rs`, with builder-specific submodules (`stats::titan`, `stats::quasar`, `stats::eureka`, `stats::bombora`). Each submodule defines its own `BundleStats` and `BundleStatus` types and preserves the builder's wire format. Enable the `stats` feature to use them. Stats methods use `stats_url` when configured, otherwise `url`.

#### Titan (`mevit::stats::titan`)

```rust
let stats = client.titan_get_bundle_stats(bundle_hash).await?;
```

- JSON-RPC method: `titan_getBundleStats`
- Request param: `{ "bundleHash": "0x..." }`
- Results are typically available about 5 minutes after submission.
- `BundleStatus`: `Received`, `Invalid`, `SimulationFail`, `SimulationPass`, `IncludedInBlock`, `Submitted`
- `BundleStats`: `status`, `builder_payment`, `builder_payment_when_included`, `error`

#### Quasar (`mevit::stats::quasar`)

```rust
let stats = client.quasar_get_bundle_stats(bundle_hash).await?;
```

- JSON-RPC method: `quasar_getBundleStats`
- Request param: `{ "bundle_hash": "0x..." }` (snake_case, unlike the other builders)
- Queries must be sent to `stats.quasar.win`.
- Results are delayed until at least 2 slots after the target block and remain available for up to 24 hours.
- `BundleStatus`: `Received`, `Invalid`, `SimulationFail`, `SimulationPass`, `ExcludedFromBlock`, `IncludedInBlock`, `Submitted`, `Landed`
- Status deserialization is case-insensitive and ignores `_` and `-`; unknown statuses are rejected.
- `BundleStats`: `status`, `builder_payment`, `error`, `reverting_hash`, `received_at`, `simulated_at`, `submitted_at`, `block_number`, `target_block`, `min_timestamp`, `max_timestamp`

#### Eureka (`mevit::stats::eureka`)

```rust
let stats = client.eureka_get_bundle_stats(bundle_hash).await?;
```

- JSON-RPC method: `eureka_getBundleStats`
- Request param: `{ "bundleHash": "0x..." }`
- Stats remain queryable for about 30 days and the endpoint is rate-limited to 50 requests/second per builder.
- `BundleStatus`: `Received`, `FailedToEnterOrderpool`, `EnteredOrderpool`, `FailedToPassToInitialSimulation`, `InitialSimulationFail`, `InitialSimulationPass`, `ExcludedFromBlock`, `IncludedInBlock`, `Submitted`, `Replaced`, `Cancelled`
- Unknown statuses map to `Received`.
- `FailureReason`: `ExecutionReverted`, `GasLimitReached`, `NonceTooHigh`, `NonceTooLow`, `InsufficientFunds`, `InvalidTransaction`, `Other`; unknown reasons map to `Other`.
- `BundleStats` includes `bundle_hash`, `status`, `replacement_uuid`, `submitted_at`, `builder_payment`, `error`, `failure_reason`, `timeline`, `target_block`, `bundle_txs`, `orderflow_source`, `submission_channel`, `refund_recipient`, `flashbots_signer`, `initial_estimated_value`, `gas_used`, `landed_value`, and `bex`.

#### Bombora (`mevit::stats::bombora`)

```rust
let stats = client.bombora_get_bundle_stats(bundle_hash).await?;
```

- JSON-RPC method: `bombora_getBundleStats`
- Request param: `{ "bundleHash": "0x..." }`
- Stats are served from `stats.bombora.build` and become available four blocks (~48 seconds) after submission. Earlier calls return `BundleStatus::Pending`.
- Requests are limited to 5 per second.
- `BundleStatus`: `NotFound`, `Pending`, `Received`, `SimulationFail`, `SimulationPass`, `IncludedInBlock`, `Submitted`
- `PammStatus` (camelCase wire values): `SwappedThroughPamm` (`swappedThroughPamm`), `MatchedWithQuote` (`matchedWithQuote`)
- `BundleStats`: `status`, `builder_payment`, `builder_payment_when_included`, `error`, `pamm_status`

## Examples

Runnable examples are in `crates/mevit/examples/`. All examples read configuration from environment variables.

### Submit a bundle

```bash
BUILDER_URL=http://localhost:8545 \
SIGNER_KEY=0x... \
TX=0x... \
BLOCK_NUMBER=12345678 \
cargo run -p mevit --example send_bundle
```

Requires `BUILDER_URL`, `SIGNER_KEY`, `TX`, and `BLOCK_NUMBER`. The client is signed.

### Submit blob transactions

```bash
BUILDER_URL=http://localhost:8545 \
SIGNER_KEY=0x... \
TXS=0x...,0x... \
MAX_BLOCK_NUMBER=12345678 \
cargo run -p mevit --example send_blobs
```

Requires `BUILDER_URL`, `SIGNER_KEY`, and `TXS` (comma-separated signed blob transactions). `MAX_BLOCK_NUMBER` is optional. The client is signed.

### Submit a private transaction

```bash
BUILDER_URL=http://localhost:8545 \
TX=0x... \
MAX_BLOCK_NUMBER=12345678 \
cargo run -p mevit --example send_private_transaction
```

Requires `BUILDER_URL` and `TX`; `MAX_BLOCK_NUMBER` is optional. The example uses fast-mode preferences and does not configure a signer.

### Query builder bundle stats

The `builder_stats` example requires the `stats` feature:

```bash
STATS_URL=https://example-stats.invalid \
BUNDLE_HASH=0x... \
BUILDER=quasar \
cargo run -p mevit --features stats --example builder_stats
```

Requires `STATS_URL` and `BUNDLE_HASH`. `BUILDER` is optional and defaults to `titan`; supported values are `titan`, `quasar`, `eureka`, and `bombora`.

## Development and testing

The workspace contains a single library crate at `crates/mevit`. There are no binary targets, so `cargo run` fails unless an example is specified.

### Commands

Run from the workspace root:

```bash
# Format
cargo fmt --all

# Check formatting as CI does
cargo fmt --all -- --check

# Check with no default features
cargo check --workspace --all-targets --no-default-features

# Lint with warnings denied
cargo clippy --workspace --all-targets --all-features -- -D warnings

# Test default feature set
cargo test --workspace --no-default-features

# Test stats feature
cargo test -p mevit --no-default-features --features stats

# Test everything
cargo test --workspace --all-features

# Run a single test
cargo test -p mevit --all-features <test_name>
```

CI runs formatting checks, a no-default-features check, clippy with `-D warnings` across all features, and tests with no features, the `stats` feature, and all features.

### Test architecture

Tests are inline `#[cfg(test)]` modules that use `client::test_utils::mock_server`, an `axum`-backed local JSON-RPC server. The mock server captures each request's JSON payload, headers, and raw body, allowing tests to assert exact method names, serialized parameter shapes, and signing headers without external network access.

Because `client::test_utils` is `#[cfg(test)]` and `pub(crate)`, tests must live inside the crate; there are no integration tests importing the mock server. `mock_server(result)` returns the same configured result for every request; `mock_error_server(code, message)` returns a JSON-RPC error, `mock_http_error_server(status)` returns a non-200 HTTP response, and `mock_delayed_server(result, delay)` delays the response to test timeouts.

```rust
let mut server = mock_server(serde_json::json!({ "bundleHash": "0x..." })).await;
let client = Client::builder().url(server.url()).build().unwrap();

client.send_bundle(bundle).await.unwrap();

let request = server.next_request().await;
assert_eq!(request.json["method"], "eth_sendBundle");
assert_eq!(request.json["params"][0]["blockNumber"], "0x1");
```

## License

This project is licensed under the MIT License. See [LICENSE](LICENSE) for details.
