use alloy_primitives::{Bytes, TxHash};
use alloy_rpc_types_mev::{
    EthCancelPrivateTransaction, EthSendPrivateTransaction, PrivateTransactionPreferences,
};
use jsonrpsee::core::client::Error;

use crate::Client;

impl Client {
    /// Submits a single signed transaction via `eth_sendRawTransaction`.
    ///
    /// The transaction is an RLP-encoded, signed transaction; it is sent as a
    /// single `0x`-prefixed hex string parameter.
    pub async fn send_raw_transaction(&self, transaction: Bytes) -> Result<TxHash, Error> {
        self.request("eth_sendRawTransaction", (transaction,)).await
    }

    /// Submits a raw signed private transaction via `eth_sendPrivateRawTransaction`.
    pub async fn send_private_raw_transaction(
        &self,
        transaction: Bytes,
        preferences: Option<PrivateTransactionPreferences>,
    ) -> Result<TxHash, Error> {
        self.request("eth_sendPrivateRawTransaction", (transaction, preferences))
            .await
    }

    /// Submits a private transaction via `eth_sendPrivateTransaction`.
    pub async fn send_private_transaction(
        &self,
        transaction: EthSendPrivateTransaction,
    ) -> Result<TxHash, Error> {
        self.request("eth_sendPrivateTransaction", (transaction,))
            .await
    }

    /// Cancels a private transaction via `eth_cancelPrivateTransaction`.
    pub async fn cancel_private_transaction(
        &self,
        transaction: EthCancelPrivateTransaction,
    ) -> Result<bool, Error> {
        self.request("eth_cancelPrivateTransaction", (transaction,))
            .await
    }
}

#[cfg(test)]
mod tests {
    use alloy_primitives::{b256, bytes};

    use super::*;
    use crate::client::test_utils::{mock_error_server, mock_server};

    #[tokio::test]
    async fn send_private_raw_transaction_returns_tx_hash() {
        let hash = b256!("0x4444444444444444444444444444444444444444444444444444444444444444");
        let mut server = mock_server(serde_json::json!(format!("{hash:#x}"))).await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let preferences = PrivateTransactionPreferences {
            fast: Some(true),
            ..Default::default()
        };

        let response = client
            .send_private_raw_transaction(bytes!("0x02f8a4"), Some(preferences))
            .await
            .unwrap();

        assert_eq!(response, hash);
        let request = server.next_request().await;
        assert_eq!(request.json["method"], "eth_sendPrivateRawTransaction");
        assert_eq!(request.json["params"][0], "0x02f8a4");
        assert_eq!(request.json["params"][1]["fast"], true);
    }

    #[tokio::test]
    async fn send_raw_transaction_returns_tx_hash() {
        let hash = b256!("0x2222222222222222222222222222222222222222222222222222222222222222");
        let mut server = mock_server(serde_json::json!(format!("{hash:#x}"))).await;
        let client = Client::builder().url(server.url()).build().unwrap();

        let response = client
            .send_raw_transaction(bytes!("0x02f8a4"))
            .await
            .unwrap();

        assert_eq!(response, hash);
        let request = server.next_request().await;
        assert_eq!(request.json["method"], "eth_sendRawTransaction");
        assert_eq!(request.json["params"][0], "0x02f8a4");
    }

    #[tokio::test]
    async fn send_private_transaction_sends_transaction() {
        let hash = b256!("0x6666666666666666666666666666666666666666666666666666666666666666");
        let mut server = mock_server(serde_json::json!(format!("{hash:#x}"))).await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let transaction = EthSendPrivateTransaction {
            tx: bytes!("0x02f8a4"),
            max_block_number: Some(10),
            preferences: PrivateTransactionPreferences {
                fast: Some(true),
                ..Default::default()
            },
        };

        let response = client.send_private_transaction(transaction).await.unwrap();

        assert_eq!(response, hash);
        let request = server.next_request().await;
        assert_eq!(request.json["method"], "eth_sendPrivateTransaction");
        assert_eq!(request.json["params"][0]["tx"], "0x02f8a4");
        assert_eq!(request.json["params"][0]["maxBlockNumber"], "0xa");
        assert_eq!(request.json["params"][0]["preferences"]["fast"], true);
    }

    #[tokio::test]
    async fn cancel_private_transaction_sends_tx_hash() {
        let hash = b256!("0x7777777777777777777777777777777777777777777777777777777777777777");
        let mut server = mock_server(serde_json::json!(true)).await;
        let client = Client::builder().url(server.url()).build().unwrap();
        let transaction = EthCancelPrivateTransaction { tx_hash: hash };

        let response = client
            .cancel_private_transaction(transaction)
            .await
            .unwrap();

        assert!(response);
        let request = server.next_request().await;
        assert_eq!(request.json["method"], "eth_cancelPrivateTransaction");
        assert_eq!(request.json["params"][0]["txHash"], format!("{hash:#x}"));
    }

    #[tokio::test]
    async fn rpc_error_response_is_returned_to_caller() {
        let server = mock_error_server(-32000, "transaction rejected").await;
        let client = Client::builder().url(server.url()).build().unwrap();

        let err = client
            .send_raw_transaction(bytes!("0x02f8a4"))
            .await
            .unwrap_err();

        match err {
            Error::Call(err) => {
                assert_eq!(err.code(), -32000);
                assert_eq!(err.message(), "transaction rejected");
            }
            other => panic!("expected JSON-RPC call error, got {other:?}"),
        }
    }
}
