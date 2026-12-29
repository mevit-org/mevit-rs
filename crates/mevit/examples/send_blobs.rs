//! Submit blob transaction permutations via `eth_sendBlobs`.
//!
//! Required environment variables:
//! - `BUILDER_URL`: builder RPC endpoint
//! - `SIGNER_KEY`: hex-encoded private key used for `X-Flashbots-Signature`
//! - `TXS`: comma-separated list of hex-encoded signed blob transactions
//!
//! Optional environment variable:
//! - `MAX_BLOCK_NUMBER`: highest block number for inclusion
//!
//! Run with:
//! `cargo run -p mevit --example send_blobs`

use alloy_primitives::Bytes;
use alloy_rpc_types_mev::EthSendBlobs;
use alloy_signer_local::PrivateKeySigner;
use mevit::Client;
use url::Url;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url: Url = std::env::var("BUILDER_URL")?.parse()?;
    let signer: PrivateKeySigner = std::env::var("SIGNER_KEY")?.parse()?;
    let txs = std::env::var("TXS")?
        .split(',')
        .map(|tx| tx.trim().parse::<Bytes>())
        .collect::<Result<Vec<_>, _>>()?;
    let max_block_number = std::env::var("MAX_BLOCK_NUMBER")
        .ok()
        .map(|value| value.parse::<u64>())
        .transpose()?;

    let client = Client::builder().url(url).signer(signer).build()?;

    let blobs = EthSendBlobs {
        txs,
        max_block_number,
    };

    client.send_blobs(blobs).await?;
    println!("submitted blob transactions");
    Ok(())
}
