//! Submit a signed transaction privately via `eth_sendPrivateTransaction`.
//!
//! Required environment variables:
//! - `BUILDER_URL`: builder RPC endpoint
//! - `TX`: hex-encoded signed transaction
//!
//! Optional environment variable:
//! - `MAX_BLOCK_NUMBER`: highest block number for inclusion
//!
//! Run with:
//! `cargo run -p mevit --example send_private_transaction`

use alloy::{
    primitives::Bytes,
    rpc::types::mev::{EthSendPrivateTransaction, PrivateTransactionPreferences},
};
use mevit::Client;
use url::Url;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url: Url = std::env::var("BUILDER_URL")?.parse()?;
    let tx: Bytes = std::env::var("TX")?.parse()?;
    let max_block_number = std::env::var("MAX_BLOCK_NUMBER")
        .ok()
        .map(|value| value.parse::<u64>())
        .transpose()?;

    // Signing is optional; add `.signer(...)` to attach `X-Flashbots-Signature`.
    let client = Client::builder().url(url).build()?;

    let request = EthSendPrivateTransaction {
        tx,
        max_block_number,
        preferences: PrivateTransactionPreferences::default().with_fast_mode(true),
    };

    let tx_hash = client.send_private_transaction(request).await?;
    println!("submitted private transaction: {tx_hash}");
    Ok(())
}
