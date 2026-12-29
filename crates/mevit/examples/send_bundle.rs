//! Submit a bundle to an MEV builder via `eth_sendBundle`.
//!
//! Required environment variables:
//! - `BUILDER_URL`: builder RPC endpoint
//! - `SIGNER_KEY`: hex-encoded private key used for `X-Flashbots-Signature`
//! - `TX`: hex-encoded signed transaction
//! - `BLOCK_NUMBER`: target block number
//!
//! Run with:
//! `cargo run -p mevit --example send_bundle`

use alloy::{primitives::Bytes, rpc::types::mev::EthSendBundle, signers::local::PrivateKeySigner};
use mevit::Client;
use url::Url;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url: Url = std::env::var("BUILDER_URL")?.parse()?;
    let signer: PrivateKeySigner = std::env::var("SIGNER_KEY")?.parse()?;
    let tx: Bytes = std::env::var("TX")?.parse()?;
    let block_number: u64 = std::env::var("BLOCK_NUMBER")?.parse()?;

    let client = Client::builder().url(url).signer(signer).build()?;

    let bundle = EthSendBundle {
        txs: vec![tx],
        block_number,
        ..Default::default()
    };

    let response = client.send_bundle(bundle).await?;
    println!("submitted bundle: {}", response.bundle_hash);
    Ok(())
}
