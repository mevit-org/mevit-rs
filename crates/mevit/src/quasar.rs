use alloy::primitives::B256;
use jsonrpsee::core::client::ClientT;
use serde::{Deserialize, Deserializer, Serialize};

use crate::{Client, Error};

#[derive(Debug, Clone, Serialize)]
struct GetBundleStatsParams {
    bundle_hash: B256,
}

/// Status of a bundle submitted to Quasar, as reported by `quasar_getBundleStats`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BundleStatus {
    Received,
    Invalid,
    SimulationFail,
    SimulationPass,
    ExcludedFromBlock,
    IncludedInBlock,
    Submitted,
    Landed,
}

impl<'de> Deserialize<'de> for BundleStatus {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        let normalized = value
            .chars()
            .filter(|c| *c != '_' && *c != '-')
            .flat_map(char::to_lowercase)
            .collect::<String>();

        match normalized.as_str() {
            "received" => Ok(Self::Received),
            "invalid" => Ok(Self::Invalid),
            "simulationfail" => Ok(Self::SimulationFail),
            "simulationpass" => Ok(Self::SimulationPass),
            "excludedfromblock" => Ok(Self::ExcludedFromBlock),
            "includedinblock" => Ok(Self::IncludedInBlock),
            "submitted" => Ok(Self::Submitted),
            "landed" => Ok(Self::Landed),
            _ => Err(serde::de::Error::unknown_variant(
                &value,
                &[
                    "Received",
                    "Invalid",
                    "SimulationFail",
                    "SimulationPass",
                    "ExcludedFromBlock",
                    "IncludedInBlock",
                    "Submitted",
                    "Landed",
                ],
            )),
        }
    }
}

/// Tracing information for a bundle submitted to Quasar.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleStats {
    pub status: BundleStatus,
    pub builder_payment: String,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub reverting_hash: Option<String>,
    pub received_at: u64,
    #[serde(default)]
    pub simulated_at: Option<u64>,
    #[serde(default)]
    pub submitted_at: Option<u64>,
    #[serde(default)]
    pub block_number: Option<u64>,
    pub target_block: u64,
    #[serde(default)]
    pub min_timestamp: Option<u64>,
    #[serde(default)]
    pub max_timestamp: Option<u64>,
}

impl Client {
    /// Fetches bundle tracing stats from Quasar via `quasar_getBundleStats`.
    ///
    /// Queries must be sent to `stats.quasar.win`. Results are delayed until at
    /// least 2 slots after the target block and remain available for up to 24 hours.
    pub async fn quasar_get_bundle_stats(&self, bundle_hash: B256) -> Result<BundleStats, Error> {
        let params = GetBundleStatsParams { bundle_hash };

        Ok(self
            .http
            .request("quasar_getBundleStats", (params,))
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use alloy::primitives::b256;

    use super::*;
    use crate::client::test_utils::mock_server;

    #[tokio::test]
    async fn quasar_get_bundle_stats_returns_bundle_stats() {
        let mut server = mock_server(serde_json::json!({
            "status": "submitted",
            "builderPayment": "12934799399930",
            "error": null,
            "revertingHash": null,
            "receivedAt": 1753977388,
            "simulatedAt": 1753977388,
            "submittedAt": 1753977409,
            "blockNumber": 23040121,
            "targetBlock": 23040121,
            "minTimestamp": null,
            "maxTimestamp": null,
        }))
        .await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let bundle_hash =
            b256!("0x2222222222222222222222222222222222222222222222222222222222222222");

        let stats = client.quasar_get_bundle_stats(bundle_hash).await.unwrap();

        assert_eq!(stats.status, BundleStatus::Submitted);
        assert_eq!(stats.builder_payment, "12934799399930");
        assert_eq!(stats.error, None);
        assert_eq!(stats.reverting_hash, None);
        assert_eq!(stats.received_at, 1753977388);
        assert_eq!(stats.simulated_at, Some(1753977388));
        assert_eq!(stats.submitted_at, Some(1753977409));
        assert_eq!(stats.block_number, Some(23040121));
        assert_eq!(stats.target_block, 23040121);
        let request = server.next_request().await;
        assert_eq!(request.json["method"], "quasar_getBundleStats");
        assert_eq!(
            request.json["params"][0]["bundle_hash"],
            format!("{bundle_hash:#x}")
        );
    }
}
