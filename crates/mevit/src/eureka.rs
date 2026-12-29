use alloy::primitives::{Address, B256};
use jsonrpsee::core::client::ClientT;
use serde::{Deserialize, Deserializer, Serialize};

use crate::{Client, Error};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct GetBundleStatsParams {
    bundle_hash: B256,
}

/// Status of a bundle submitted to Eureka, as reported by `eureka_getBundleStats`.
///
/// Unknown values are treated as [`BundleStatus::Received`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BundleStatus {
    Received,
    FailedToEnterOrderpool,
    EnteredOrderpool,
    FailedToPassToInitialSimulation,
    InitialSimulationFail,
    InitialSimulationPass,
    ExcludedFromBlock,
    IncludedInBlock,
    Submitted,
    Replaced,
    Cancelled,
}

impl<'de> Deserialize<'de> for BundleStatus {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;

        Ok(match value.as_str() {
            "FailedToEnterOrderpool" => Self::FailedToEnterOrderpool,
            "EnteredOrderpool" => Self::EnteredOrderpool,
            "FailedToPassToInitialSimulation" => Self::FailedToPassToInitialSimulation,
            "InitialSimulationFail" => Self::InitialSimulationFail,
            "InitialSimulationPass" => Self::InitialSimulationPass,
            "ExcludedFromBlock" => Self::ExcludedFromBlock,
            "IncludedInBlock" => Self::IncludedInBlock,
            "Submitted" => Self::Submitted,
            "Replaced" => Self::Replaced,
            "Cancelled" => Self::Cancelled,
            _ => Self::Received,
        })
    }
}

/// Last recorded reason an end-of-block bundle failed to be added to a block.
///
/// Unknown values are treated as [`FailureReason::Other`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureReason {
    ExecutionReverted,
    GasLimitReached,
    NonceTooHigh,
    NonceTooLow,
    InsufficientFunds,
    InvalidTransaction,
    Other,
}

impl<'de> Deserialize<'de> for FailureReason {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;

        Ok(match value.as_str() {
            "ExecutionReverted" => Self::ExecutionReverted,
            "GasLimitReached" => Self::GasLimitReached,
            "NonceTooHigh" => Self::NonceTooHigh,
            "NonceTooLow" => Self::NonceTooLow,
            "InsufficientFunds" => Self::InsufficientFunds,
            "InvalidTransaction" => Self::InvalidTransaction,
            _ => Self::Other,
        })
    }
}

/// A transaction in the bundle.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleTx {
    pub tx_hash: B256,
}

/// BEX lifecycle information for BEX requests.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bex {
    pub status: String,
    pub last_update_at: u64,
}

/// Tracing information for a bundle submitted to Eureka.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BundleStats {
    pub bundle_hash: B256,
    pub status: BundleStatus,
    #[serde(default)]
    pub replacement_uuid: Option<String>,
    pub submitted_at: String,
    pub builder_payment: String,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub failure_reason: Option<FailureReason>,
    pub timeline: Vec<serde_json::Value>,
    #[serde(default)]
    pub target_block: Option<u64>,
    #[serde(default)]
    pub bundle_txs: Option<Vec<BundleTx>>,
    #[serde(default)]
    pub orderflow_source: Option<String>,
    #[serde(default)]
    pub submission_channel: Option<String>,
    #[serde(default)]
    pub refund_recipient: Option<Address>,
    #[serde(default)]
    pub flashbots_signer: Option<Address>,
    #[serde(default)]
    pub initial_estimated_value: Option<String>,
    #[serde(default)]
    pub gas_used: Option<u64>,
    #[serde(default)]
    pub landed_value: Option<String>,
    #[serde(default)]
    pub bex: Option<Bex>,
}

impl Client {
    /// Fetches bundle tracing stats from Eureka via `eureka_getBundleStats`.
    ///
    /// Stats remain queryable for about 30 days. The endpoint is rate limited
    /// to 50 requests/sec per builder.
    pub async fn eureka_get_bundle_stats(&self, bundle_hash: B256) -> Result<BundleStats, Error> {
        let params = GetBundleStatsParams { bundle_hash };

        Ok(self
            .http
            .request("eureka_getBundleStats", (params,))
            .await?)
    }
}

#[cfg(test)]
mod tests {
    use alloy::primitives::{address, b256};

    use super::*;
    use crate::client::test_utils::mock_server;

    #[tokio::test]
    async fn eureka_get_bundle_stats_returns_bundle_stats() {
        let mut server = mock_server(serde_json::json!({
            "bundleHash": "0xabcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890",
            "status": "Submitted",
            "replacementUuid": "550e8400-e29b-41d4-a716-446655440000",
            "submittedAt": "2026-01-15T12:00:00Z",
            "builderPayment": "15000000000000000",
            "timeline": [],
            "targetBlock": 20000000,
            "bundleTxs": [
                { "txHash": "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef" }
            ],
            "orderflowSource": "bundle_unknown_signer",
            "submissionChannel": "regular",
            "flashbotsSigner": "0x1111111111111111111111111111111111111111",
            "initialEstimatedValue": "15000000000000000",
            "gasUsed": 210000,
        }))
        .await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let bundle_hash =
            b256!("0xabcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890");

        let stats = client.eureka_get_bundle_stats(bundle_hash).await.unwrap();

        assert_eq!(stats.bundle_hash, bundle_hash);
        assert_eq!(stats.status, BundleStatus::Submitted);
        assert_eq!(
            stats.replacement_uuid.as_deref(),
            Some("550e8400-e29b-41d4-a716-446655440000")
        );
        assert_eq!(stats.submitted_at, "2026-01-15T12:00:00Z");
        assert_eq!(stats.builder_payment, "15000000000000000");
        assert_eq!(stats.target_block, Some(20_000_000));
        assert_eq!(
            stats.bundle_txs.as_deref(),
            Some(
                &[BundleTx {
                    tx_hash: b256!(
                        "0x1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef"
                    ),
                }][..]
            )
        );
        assert_eq!(
            stats.flashbots_signer,
            Some(address!("0x1111111111111111111111111111111111111111"))
        );
        assert_eq!(stats.gas_used, Some(210_000));
        let request = server.next_request().await;
        assert_eq!(request.json["method"], "eureka_getBundleStats");
        assert_eq!(
            request.json["params"][0]["bundleHash"],
            format!("{bundle_hash:#x}")
        );
    }

    #[tokio::test]
    async fn eureka_get_bundle_stats_handles_failure_and_unknown_status() {
        let mut server = mock_server(serde_json::json!({
            "bundleHash": "0xabcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890",
            "status": "SomeFutureStatus",
            "submittedAt": "2026-01-15T12:00:00Z",
            "builderPayment": "0",
            "error": "deadline_reached",
            "failureReason": "ExecutionReverted",
            "timeline": [],
        }))
        .await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let bundle_hash =
            b256!("0xabcdef1234567890abcdef1234567890abcdef1234567890abcdef1234567890");

        let stats = client.eureka_get_bundle_stats(bundle_hash).await.unwrap();

        assert_eq!(stats.status, BundleStatus::Received);
        assert_eq!(stats.error.as_deref(), Some("deadline_reached"));
        assert_eq!(stats.failure_reason, Some(FailureReason::ExecutionReverted));
        assert_eq!(stats.target_block, None);
        let request = server.next_request().await;
        assert_eq!(request.json["method"], "eureka_getBundleStats");
    }
}
