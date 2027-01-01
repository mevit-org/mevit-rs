/// Error returned when building a [`Client`](crate::Client).
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A supplied endpoint URL could not be parsed.
    #[error("invalid {name}: {source}")]
    InvalidUrl {
        name: &'static str,
        #[source]
        source: url::ParseError,
    },
    /// The underlying JSON-RPC HTTP client could not be constructed.
    #[error(transparent)]
    JsonRpc(#[from] jsonrpsee::core::client::Error),
}
