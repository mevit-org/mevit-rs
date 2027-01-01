//! Query bundle statistics from a builder stats endpoint.
//!
//! Required environment variables:
//! - `STATS_URL`: builder stats RPC endpoint (for example, Titan's or Quasar's stats host)
//! - `BUNDLE_HASH`: hex-encoded bundle hash
//!
//! Optional environment variable:
//! - `BUILDER`: one of `titan` (default), `quasar`, `eureka`, or `bombora`
//!
//! Run with:
//! `cargo run -p mevit --features stats --example builder_stats`

use alloy_primitives::B256;
use mevit::Client;
use url::Url;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let url: Url = std::env::var("STATS_URL")?.parse()?;
    let bundle_hash: B256 = std::env::var("BUNDLE_HASH")?.parse()?;
    let builder = std::env::var("BUILDER").unwrap_or_else(|_| "titan".to_owned());

    let client = Client::builder().url(url).build()?;

    match builder.as_str() {
        "titan" => {
            let stats = client.titan_get_bundle_stats(bundle_hash).await?;
            println!(
                "titan status: {:?}, payment: {}",
                stats.status, stats.builder_payment
            );
        }
        "quasar" => {
            let stats = client.quasar_get_bundle_stats(bundle_hash).await?;
            println!(
                "quasar status: {:?}, payment: {}",
                stats.status, stats.builder_payment
            );
        }
        "eureka" => {
            let stats = client.eureka_get_bundle_stats(bundle_hash).await?;
            println!(
                "eureka status: {:?}, payment: {}",
                stats.status, stats.builder_payment
            );
        }
        "bombora" => {
            let stats = client.bombora_get_bundle_stats(bundle_hash).await?;
            println!(
                "bombora status: {:?}, payment: {}",
                stats.status, stats.builder_payment
            );
        }
        other => {
            return Err(format!(
                "unsupported builder {other:?}; expected titan, quasar, eureka, or bombora"
            )
            .into());
        }
    }

    Ok(())
}
