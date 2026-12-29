use alloy::rpc::types::mev::{
    EthBundleHash, EthCallBundle, EthCallBundleResponse, EthCancelBundle, EthSendBundle,
    EthSendEndOfBlockBundle, MevSendBundle, SimBundleResponse,
};
use jsonrpsee::core::client::ClientT;

use crate::{Client, Error};

impl Client {
    /// Submits a bundle to the builder via `eth_sendBundle`.
    pub async fn send_bundle(&self, bundle: EthSendBundle) -> Result<EthBundleHash, Error> {
        Ok(self.http.request("eth_sendBundle", (bundle,)).await?)
    }

    /// Submits an end-of-block bundle via `eth_sendEndOfBlockBundle`.
    pub async fn send_end_of_block_bundle(
        &self,
        bundle: EthSendEndOfBlockBundle,
    ) -> Result<(), Error> {
        let () = self
            .http
            .request("eth_sendEndOfBlockBundle", (bundle,))
            .await?;

        Ok(())
    }

    /// Submits a MEV-Share bundle via `mev_sendBundle`.
    pub async fn send_mev_bundle(&self, bundle: MevSendBundle) -> Result<EthBundleHash, Error> {
        Ok(self.http.request("mev_sendBundle", (bundle,)).await?)
    }

    /// Simulates a matched MEV-Share bundle via `mev_simBundle`.
    pub async fn sim_mev_bundle(&self, bundle: MevSendBundle) -> Result<SimBundleResponse, Error> {
        Ok(self.http.request("mev_simBundle", (bundle,)).await?)
    }

    /// Cancels a previously submitted bundle via `eth_cancelBundle`.
    pub async fn cancel_bundle(&self, bundle: EthCancelBundle) -> Result<(), Error> {
        let () = self.http.request("eth_cancelBundle", (bundle,)).await?;

        Ok(())
    }

    /// Simulates a bundle against a block via `eth_callBundle`.
    pub async fn call_bundle(&self, bundle: EthCallBundle) -> Result<EthCallBundleResponse, Error> {
        Ok(self.http.request("eth_callBundle", (bundle,)).await?)
    }
}

#[cfg(test)]
mod tests {
    use alloy::{
        primitives::{Address, address, b256, bytes, keccak256},
        rpc::types::mev::{
            BundleItem, EthSendBundle, EthSendEndOfBlockBundle, MevSendBundle, ProtocolVersion,
        },
        signers::local::PrivateKeySigner,
    };

    use super::*;
    use crate::client::test_utils::mock_server;

    #[tokio::test]
    async fn send_bundle_returns_bundle_hash() {
        let hash = b256!("0x1111111111111111111111111111111111111111111111111111111111111111");
        let mut server = mock_server(serde_json::json!({
            "bundleHash": format!("{hash:#x}"),
        }))
        .await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let bundle = EthSendBundle {
            txs: vec![bytes!("0x1234")],
            block_number: 1,
            ..Default::default()
        };

        let response = client.send_bundle(bundle).await.unwrap();

        assert_eq!(response.bundle_hash, hash);
        let request = server.next_request().await;
        assert_eq!(request.json["method"], "eth_sendBundle");
        assert_eq!(request.json["params"][0]["blockNumber"], "0x1");
        assert_eq!(request.json["params"][0]["txs"][0], "0x1234");
    }

    #[tokio::test]
    async fn send_end_of_block_bundle_sends_bundle() {
        let mut server = mock_server(serde_json::Value::Null).await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let pool = address!("0x1111111111111111111111111111111111111111");
        let bundle = EthSendEndOfBlockBundle {
            txs: vec![bytes!("0x1234")],
            block_number: Some(10),
            reverting_tx_hashes: Vec::new(),
            target_pools: vec![pool],
        };

        client.send_end_of_block_bundle(bundle).await.unwrap();

        let request = server.next_request().await;
        assert_eq!(request.json["method"], "eth_sendEndOfBlockBundle");
        assert_eq!(request.json["params"][0]["txs"][0], "0x1234");
        assert_eq!(request.json["params"][0]["blockNumber"], "0xa");
        assert_eq!(
            request.json["params"][0]["targetPools"][0],
            format!("{pool:#x}")
        );
    }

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

    #[tokio::test]
    async fn signed_client_attaches_flashbots_signature_to_requests() {
        let signer: PrivateKeySigner =
            "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80"
                .parse()
                .unwrap();
        let expected_address = signer.address();
        let hash = b256!("0x1111111111111111111111111111111111111111111111111111111111111111");
        let mut server = mock_server(serde_json::json!({
            "bundleHash": format!("{hash:#x}"),
        }))
        .await;
        let client = Client::builder()
            .url(server.url())
            .signer(signer)
            .build()
            .unwrap();
        let bundle = EthSendBundle {
            txs: vec![bytes!("0x1234")],
            block_number: 1,
            ..Default::default()
        };

        client.send_bundle(bundle).await.unwrap();

        let request = server.next_request().await;
        assert_eq!(request.json["method"], "eth_sendBundle");
        let header = request
            .header("x-flashbots-signature")
            .expect("missing X-Flashbots-Signature header");
        let (address, signature) = header.split_once(':').unwrap();
        assert_eq!(address.parse::<Address>().unwrap(), expected_address);
        let signature: alloy::primitives::Signature = signature.parse().unwrap();
        let hash_hex = format!("{:#x}", keccak256(&request.body));
        assert_eq!(
            signature
                .recover_address_from_msg(hash_hex.as_bytes())
                .unwrap(),
            expected_address
        );
    }

    #[tokio::test]
    async fn unsigned_client_omits_flashbots_signature() {
        let mut server = mock_server(serde_json::json!({
            "bundleHash": format!("{:#x}", b256!("0x1111111111111111111111111111111111111111111111111111111111111111")),
        }))
        .await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let bundle = EthSendBundle {
            txs: vec![bytes!("0x1234")],
            block_number: 1,
            ..Default::default()
        };

        client.send_bundle(bundle).await.unwrap();

        let request = server.next_request().await;
        assert!(request.header("x-flashbots-signature").is_none());
    }

    #[tokio::test]
    async fn cancel_bundle_sends_replacement_uuid() {
        let mut server = mock_server(serde_json::Value::Null).await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let bundle = EthCancelBundle {
            replacement_uuid: "bundle-uuid".to_owned(),
        };

        client.cancel_bundle(bundle).await.unwrap();

        let request = server.next_request().await;
        assert_eq!(request.json["method"], "eth_cancelBundle");
        assert_eq!(request.json["params"][0]["replacementUuid"], "bundle-uuid");
    }
}
