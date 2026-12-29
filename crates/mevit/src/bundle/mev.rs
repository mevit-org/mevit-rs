use alloy_rpc_types_mev::{EthBundleHash, MevSendBundle, SimBundleResponse};
use jsonrpsee::core::client::{ClientT, Error};

use crate::Client;

impl Client {
    /// Submits a MEV-Share bundle via `mev_sendBundle`.
    pub async fn send_mev_bundle(&self, bundle: MevSendBundle) -> Result<EthBundleHash, Error> {
        self.http.request("mev_sendBundle", (bundle,)).await
    }

    /// Simulates a matched MEV-Share bundle via `mev_simBundle`.
    pub async fn sim_mev_bundle(&self, bundle: MevSendBundle) -> Result<SimBundleResponse, Error> {
        self.http.request("mev_simBundle", (bundle,)).await
    }
}

#[cfg(test)]
mod tests {
    use alloy_primitives::{b256, bytes};
    use alloy_rpc_types_mev::{BundleItem, MevSendBundle, ProtocolVersion};

    use super::*;
    use crate::client::test_utils::mock_server;

    #[tokio::test]
    async fn send_mev_bundle_returns_bundle_hash() {
        let hash = b256!("0x3333333333333333333333333333333333333333333333333333333333333333");
        let mut server = mock_server(serde_json::json!({
            "bundleHash": format!("{hash:#x}"),
        }))
        .await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let bundle = MevSendBundle::new(
            10,
            Some(12),
            ProtocolVersion::V0_1,
            vec![BundleItem::Tx {
                tx: bytes!("0x1234"),
                can_revert: false,
            }],
        );

        let response = client.send_mev_bundle(bundle).await.unwrap();

        assert_eq!(response.bundle_hash, hash);
        let request = server.next_request().await;
        assert_eq!(request.json["method"], "mev_sendBundle");
        assert_eq!(request.json["params"][0]["version"], "v0.1");
        assert_eq!(request.json["params"][0]["inclusion"]["block"], "0xa");
        assert_eq!(request.json["params"][0]["inclusion"]["maxBlock"], "0xc");
        assert_eq!(request.json["params"][0]["body"][0]["tx"], "0x1234");
    }

    #[tokio::test]
    async fn sim_mev_bundle_returns_simulation_result() {
        let mut server = mock_server(serde_json::json!({
            "success": true,
            "stateBlock": "0xa",
            "mevGasPrice": "0x10",
            "profit": "0x20",
            "refundableValue": "0x30",
            "gasUsed": "0x64",
        }))
        .await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let bundle = MevSendBundle::new(
            10,
            Some(12),
            ProtocolVersion::V0_1,
            vec![BundleItem::Tx {
                tx: bytes!("0x1234"),
                can_revert: false,
            }],
        );

        let response = client.sim_mev_bundle(bundle).await.unwrap();

        assert!(response.success);
        assert_eq!(response.state_block, 10);
        assert_eq!(response.gas_used, 100);
        let request = server.next_request().await;
        assert_eq!(request.json["method"], "mev_simBundle");
        assert_eq!(request.json["params"][0]["version"], "v0.1");
        assert_eq!(request.json["params"][0]["body"][0]["tx"], "0x1234");
    }
}
