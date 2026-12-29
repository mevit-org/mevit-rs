use alloy::primitives::B256;
use jsonrpsee::core::client::ClientT;
use serde::{Deserialize, Serialize};

use crate::{Client, Error};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GetBundleStatsParams {
    bundle_hash: B256,
}

/// Status of a bundle submitted to Bombora, as reported by `bombora_getBundleStats`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum BundleStatus {
    NotFound,
    Pending,
    Received,
    SimulationFail,
    SimulationPass,
    IncludedInBlock,
    Submitted,
}

/// A bundle's interaction with a PropAMM maker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PammStatus {
    /// Simulation saw the bundle swap through a PropAMM maker's pool.
    SwappedThroughPamm,
    /// Bombora paired the bundle with a maker's quote update and submitted it in a block.
    MatchedWithQuote,
}

/// Tracing information for a bundle submitted to Bombora.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleStats {
    pub status: BundleStatus,
    pub builder_payment: String,
    pub builder_payment_when_included: String,
    pub error: String,
    #[serde(default)]
    pub pamm_status: Option<PammStatus>,
}

impl Client {
    /// Fetches bundle tracing stats from Bombora via `bombora_getBundleStats`.
    ///
    /// Stats are served from `stats.bombora.build` and become available four
    /// blocks (~48 seconds) after submission. Earlier calls return
    /// [`BundleStatus::Pending`]. Requests are limited to 5 per second.
    pub async fn bombora_get_bundle_stats(&self, bundle_hash: B256) -> Result<BundleStats, Error> {
        let params = GetBundleStatsParams { bundle_hash };

        Ok(self
            .http
            .request("bombora_getBundleStats", (params,))
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use alloy::primitives::b256;

    use super::*;
    use crate::client::test_utils::mock_server;

    #[tokio::test]
    async fn bombora_get_bundle_stats_returns_bundle_stats() {
        let mut server = mock_server(serde_json::json!({
            "status": "IncludedInBlock",
            "builderPayment": "13618000000000",
            "builderPaymentWhenIncluded": "13618000000000",
            "error": "",
            "pammStatus": null,
        }))
        .await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let bundle_hash =
            b256!("0x3333333333333333333333333333333333333333333333333333333333333333");

        let stats = client.bombora_get_bundle_stats(bundle_hash).await.unwrap();

        assert_eq!(stats.status, BundleStatus::IncludedInBlock);
        assert_eq!(stats.builder_payment, "13618000000000");
        assert_eq!(stats.builder_payment_when_included, "13618000000000");
        assert_eq!(stats.error, "");
        assert_eq!(stats.pamm_status, None);
        let request = server.next_request().await;
        assert_eq!(request.json["method"], "bombora_getBundleStats");
        assert_eq!(
            request.json["params"][0]["bundleHash"],
            format!("{bundle_hash:#x}")
        );
    }

    #[tokio::test]
    async fn bombora_get_bundle_stats_decodes_pamm_status() {
        let mut server = mock_server(serde_json::json!({
            "status": "Submitted",
            "builderPayment": "0",
            "builderPaymentWhenIncluded": "0",
            "error": "",
            "pammStatus": "matchedWithQuote",
        }))
        .await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let bundle_hash =
            b256!("0x4444444444444444444444444444444444444444444444444444444444444444");

        let stats = client.bombora_get_bundle_stats(bundle_hash).await.unwrap();

        assert_eq!(stats.status, BundleStatus::Submitted);
        assert_eq!(stats.pamm_status, Some(PammStatus::MatchedWithQuote));
        let request = server.next_request().await;
        assert_eq!(request.json["method"], "bombora_getBundleStats");
    }
}
