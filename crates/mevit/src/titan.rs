use alloy::primitives::B256;
use jsonrpsee::core::client::ClientT;
use serde::{Deserialize, Serialize};

use crate::{Client, Error};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GetBundleStatsParams {
    bundle_hash: B256,
}

/// Status of a bundle submitted to Titan, as reported by `titan_getBundleStats`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum BundleStatus {
    Received,
    Invalid,
    SimulationFail,
    SimulationPass,
    IncludedInBlock,
    Submitted,
}

/// Tracing information for a bundle submitted to Titan.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleStats {
    pub status: BundleStatus,
    pub builder_payment: String,
    pub builder_payment_when_included: String,
    #[serde(default)]
    pub error: Option<String>,
}

impl Client {
    /// Fetches bundle tracing stats from Titan via `titan_getBundleStats`.
    ///
    /// Results are typically available about 5 minutes after submission.
    pub async fn titan_get_bundle_stats(&self, bundle_hash: B256) -> Result<BundleStats, Error> {
        let params = GetBundleStatsParams { bundle_hash };

        Ok(self.http.request("titan_getBundleStats", (params,)).await?)
    }
}

#[cfg(test)]
mod tests {
    use alloy::primitives::b256;

    use super::*;
    use crate::client::test_utils::mock_server;

    #[tokio::test]
    async fn titan_get_bundle_stats_returns_bundle_stats() {
        let (url, handle) = mock_server(serde_json::json!({
            "status": "SimulationFail",
            "builderPayment": "0",
            "builderPaymentWhenIncluded": "0",
            "error": "BundleRevert. Reverting Hash: 0x456",
        }))
        .await;
        let client = Client::builder().url(url).build().unwrap();
        let bundle_hash =
            b256!("0x1111111111111111111111111111111111111111111111111111111111111111");

        let stats = client.titan_get_bundle_stats(bundle_hash).await.unwrap();

        assert_eq!(stats.status, BundleStatus::SimulationFail);
        assert_eq!(stats.builder_payment, "0");
        assert_eq!(stats.builder_payment_when_included, "0");
        assert_eq!(
            stats.error.as_deref(),
            Some("BundleRevert. Reverting Hash: 0x456")
        );
        let request = handle.await.unwrap();
        assert_eq!(request["method"], "titan_getBundleStats");
        assert_eq!(
            request["params"][0]["bundleHash"],
            format!("{bundle_hash:#x}")
        );
    }
}
