use alloy::rpc::types::mev::EthSendBlobs;
use jsonrpsee::core::client::ClientT;

use crate::{Client, Error};

impl Client {
    /// Submits blob transaction permutations via `eth_sendBlobs`.
    pub async fn send_blobs(&self, blobs: EthSendBlobs) -> Result<(), Error> {
        let () = self.http.request("eth_sendBlobs", (blobs,)).await?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use alloy::primitives::bytes;

    use super::*;
    use crate::client::test_utils::mock_server;

    #[tokio::test]
    async fn send_blobs_sends_blob_transactions() {
        let (url, handle) = mock_server(serde_json::Value::Null).await;
        let client = Client::builder().url(url).build().unwrap();
        let blobs = EthSendBlobs {
            txs: vec![bytes!("0x1234"), bytes!("0x5678")],
            max_block_number: Some(10),
        };

        client.send_blobs(blobs).await.unwrap();

        let request = handle.await.unwrap();
        assert_eq!(request["method"], "eth_sendBlobs");
        assert_eq!(request["params"][0]["txs"][0], "0x1234");
        assert_eq!(request["params"][0]["txs"][1], "0x5678");
        assert_eq!(request["params"][0]["maxBlockNumber"], "0xa");
    }
}
