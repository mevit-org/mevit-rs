//! Builder bundle statistics methods and response types.
//!
//! Each builder's stats endpoint has its own wire schema and quirks, so the
//! types live in builder-specific submodules while the methods remain on
//! [`Client`](crate::Client).

/// Titan bundle statistics.
pub mod titan {
    use alloy_primitives::B256;
    use jsonrpsee::core::client::Error;
    use serde::{Deserialize, Serialize};

    use crate::Client;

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
        /// Stats are served from Titan's dedicated stats endpoint rather than its
        /// submission RPC endpoint. Configure [`Client::stats_url`] to route this
        /// request separately, or build the client with the stats URL as its `url`.
        /// Results are typically available about 5 minutes after submission.
        pub async fn titan_get_bundle_stats(
            &self,
            bundle_hash: B256,
        ) -> Result<BundleStats, Error> {
            let params = GetBundleStatsParams { bundle_hash };

            self.stats_request("titan_getBundleStats", (params,)).await
        }
    }

    #[cfg(test)]
    mod tests {
        use alloy_primitives::{b256, bytes};
        use alloy_rpc_types_mev::EthSendBundle;
        use alloy_signer_local::PrivateKeySigner;

        use super::*;
        use crate::client::test_utils::mock_server;

        #[tokio::test]
        async fn titan_get_bundle_stats_returns_bundle_stats() {
            let mut server = mock_server(serde_json::json!({
                "status": "SimulationFail",
                "builderPayment": "0",
                "builderPaymentWhenIncluded": "0",
                "error": "BundleRevert. Reverting Hash: 0x456",
            }))
            .await;
            let client = Client::builder().url(server.url()).build().unwrap();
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
            let request = server.next_request().await;
            assert_eq!(request.json["method"], "titan_getBundleStats");
            assert_eq!(
                request.json["params"][0]["bundleHash"],
                format!("{bundle_hash:#x}")
            );
        }

        #[tokio::test]
        async fn signed_client_attaches_signature_to_stats_requests() {
            let signer: PrivateKeySigner =
                "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80"
                    .parse()
                    .unwrap();
            let expected_prefix = format!("{}:", signer.address());
            let mut server = mock_server(serde_json::json!({
                "status": "Submitted",
                "builderPayment": "0",
                "builderPaymentWhenIncluded": "0",
            }))
            .await;
            let client = Client::builder()
                .url(server.url())
                .signer(signer)
                .build()
                .unwrap();
            let bundle_hash =
                b256!("0x1111111111111111111111111111111111111111111111111111111111111111");

            client.titan_get_bundle_stats(bundle_hash).await.unwrap();

            let request = server.next_request().await;
            let header = request
                .header("x-flashbots-signature")
                .expect("missing X-Flashbots-Signature header");
            assert!(header.starts_with(&expected_prefix));
        }

        #[tokio::test]
        async fn stats_requests_use_stats_url_when_configured() {
            let signer: PrivateKeySigner =
                "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80"
                    .parse()
                    .unwrap();
            let expected_prefix = format!("{}:", signer.address());
            let bundle_hash =
                b256!("0x1111111111111111111111111111111111111111111111111111111111111111");
            let mut rpc_server = mock_server(serde_json::json!({
                "bundleHash": format!("{bundle_hash:#x}"),
            }))
            .await;
            let mut stats_server = mock_server(serde_json::json!({
                "status": "Submitted",
                "builderPayment": "0",
                "builderPaymentWhenIncluded": "0",
            }))
            .await;
            let client = Client::builder()
                .url(rpc_server.url())
                .stats_url(stats_server.url())
                .signer(signer)
                .build()
                .unwrap();

            client.titan_get_bundle_stats(bundle_hash).await.unwrap();
            let stats_request = stats_server.next_request().await;
            assert_eq!(stats_request.json["method"], "titan_getBundleStats");
            let header = stats_request
                .header("x-flashbots-signature")
                .expect("missing X-Flashbots-Signature header");
            assert!(header.starts_with(&expected_prefix));

            let bundle = EthSendBundle {
                txs: vec![bytes!("0x1234")],
                block_number: 1,
                ..Default::default()
            };
            client.send_bundle(bundle).await.unwrap();
            let rpc_request = rpc_server.next_request().await;
            assert_eq!(rpc_request.json["method"], "eth_sendBundle");
        }
    }
}

/// Quasar bundle statistics.
pub mod quasar {
    use alloy_primitives::B256;
    use jsonrpsee::core::client::Error;
    use serde::{Deserialize, Deserializer, Serialize};

    use crate::Client;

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
        /// Set [`Client::stats_url`] to route stats requests to the dedicated stats
        /// host, or build the client with the stats URL as its `url`.
        ///
        /// Queries must be sent to `stats.quasar.win`. Results are delayed until at
        /// least 2 slots after the target block and remain available for up to 24 hours.
        pub async fn quasar_get_bundle_stats(
            &self,
            bundle_hash: B256,
        ) -> Result<BundleStats, Error> {
            let params = GetBundleStatsParams { bundle_hash };

            self.stats_request("quasar_getBundleStats", (params,)).await
        }
    }

    #[cfg(test)]
    mod tests {
        use alloy_primitives::b256;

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
}

/// Eureka bundle statistics.
pub mod eureka {
    use alloy_primitives::{Address, B256};
    use jsonrpsee::core::client::Error;
    use serde::{Deserialize, Deserializer, Serialize};

    use crate::Client;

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
        /// Set [`Client::stats_url`] to route stats requests to the dedicated stats
        /// host, or build the client with the stats URL as its `url`.
        ///
        /// Stats remain queryable for about 30 days. The endpoint is rate limited
        /// to 50 requests/sec per builder.
        pub async fn eureka_get_bundle_stats(
            &self,
            bundle_hash: B256,
        ) -> Result<BundleStats, Error> {
            let params = GetBundleStatsParams { bundle_hash };

            self.stats_request("eureka_getBundleStats", (params,)).await
        }
    }

    #[cfg(test)]
    mod tests {
        use alloy_primitives::{address, b256};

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
}

/// Bombora bundle statistics.
pub mod bombora {
    use alloy_primitives::B256;
    use jsonrpsee::core::client::Error;
    use serde::{Deserialize, Serialize};

    use crate::Client;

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
        /// Set [`Client::stats_url`] to route stats requests to the dedicated stats
        /// host, or build the client with the stats URL as its `url`.
        ///
        /// Stats are served from `stats.bombora.build` and become available four
        /// blocks (~48 seconds) after submission. Earlier calls return
        /// [`BundleStatus::Pending`]. Requests are limited to 5 per second.
        pub async fn bombora_get_bundle_stats(
            &self,
            bundle_hash: B256,
        ) -> Result<BundleStats, Error> {
            let params = GetBundleStatsParams { bundle_hash };

            self.stats_request("bombora_getBundleStats", (params,))
                .await
        }
    }

    #[cfg(test)]
    mod tests {
        use alloy_primitives::b256;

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
}
