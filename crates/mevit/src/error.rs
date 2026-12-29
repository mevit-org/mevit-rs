/// Errors returned by [`crate::Client`].
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A JSON-RPC request failed or its response could not be decoded.
    #[error("MEV RPC error: {0}")]
    Rpc(#[from] jsonrpsee::core::client::Error),
}
