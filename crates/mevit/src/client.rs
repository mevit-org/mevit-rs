use std::{
    fmt,
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};

use alloy::{
    primitives::keccak256,
    signers::{SignerSync, local::PrivateKeySigner},
};
use bon::bon;
use jsonrpsee::{
    core::http_helpers::{self, HttpError},
    http_client::{
        HeaderValue, HttpClient, HttpClientBuilder, HttpRequest, transport::Error as TransportError,
    },
};
use tower::{Layer, Service};
use url::Url;

use crate::error::Error;

#[derive(Clone)]
pub(crate) struct SigningLayer {
    signer: Option<PrivateKeySigner>,
}

impl fmt::Debug for SigningLayer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SigningLayer")
            .field("enabled", &self.signer.is_some())
            .finish()
    }
}

impl<S> Layer<S> for SigningLayer {
    type Service = SigningService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        SigningService {
            inner,
            signer: self.signer.clone(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct SigningService<S> {
    inner: S,
    signer: Option<PrivateKeySigner>,
}

impl<S: fmt::Debug> fmt::Debug for SigningService<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SigningService")
            .field("inner", &self.inner)
            .field("signing_enabled", &self.signer.is_some())
            .finish()
    }
}

impl<S> Service<HttpRequest> for SigningService<S>
where
    S: Service<HttpRequest, Error = TransportError> + Clone + Send + 'static,
    S::Future: Send + 'static,
    S::Response: Send + 'static,
{
    type Response = S::Response;
    type Error = TransportError;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: HttpRequest) -> Self::Future {
        let signer = self.signer.clone();
        let clone = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, clone);

        Box::pin(async move {
            let (mut parts, body) = req.into_parts();
            let (body_bytes, _) = http_helpers::read_body(&parts.headers, body, u32::MAX).await?;

            if let Some(signer) = signer {
                let hash = keccak256(&body_bytes);
                let hash_hex = format!("{hash:#x}");
                let signature = signer
                    .sign_message_sync(hash_hex.as_bytes())
                    .map_err(|err| {
                        TransportError::Http(HttpError::Stream(Box::new(std::io::Error::other(
                            format!("failed to sign request: {err}"),
                        ))))
                    })?;
                let header_value = format!("{}:{}", signer.address(), signature);
                let header_value = HeaderValue::from_str(&header_value).map_err(|err| {
                    TransportError::Http(HttpError::Stream(Box::new(std::io::Error::other(
                        format!("invalid X-Flashbots-Signature header: {err}"),
                    ))))
                })?;
                parts.headers.insert("x-flashbots-signature", header_value);
            }

            let req = HttpRequest::from_parts(parts, body_bytes.into());
            inner.call(req).await
        })
    }
}

type SigningHttpClient = HttpClient<
    jsonrpsee::core::middleware::layer::RpcLogger<
        jsonrpsee::http_client::RpcService<SigningService<jsonrpsee::http_client::HttpBackend>>,
    >,
>;

/// JSON-RPC client for submitting bundles to an MEV builder.
#[derive(Debug, Clone)]
pub struct Client {
    /// The endpoint requests are sent to.
    pub url: Url,
    pub(crate) http: SigningHttpClient,
}

#[bon]
impl Client {
    /// Creates a client for the given builder URL.
    ///
    /// When `signer` is provided, every JSON-RPC request is signed with the
    /// Flashbots `X-Flashbots-Signature` header.
    #[builder]
    pub fn new(url: Url, signer: Option<PrivateKeySigner>) -> Result<Self, Error> {
        let http = HttpClientBuilder::default()
            .set_http_middleware(tower::ServiceBuilder::new().layer(SigningLayer { signer }))
            .build(url.as_str())?;

        Ok(Self { url, http })
    }
}

#[cfg(test)]
pub(crate) mod test_utils {
    use std::collections::HashMap;

    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        task::JoinHandle,
    };

    use super::*;

    pub(crate) async fn mock_server(
        result: serde_json::Value,
    ) -> (Url, JoinHandle<serde_json::Value>) {
        let (url, handle) = mock_server_with_headers(result).await;
        let handle = tokio::spawn(async move { handle.await.unwrap().0 });

        (url, handle)
    }

    pub(crate) async fn mock_server_with_headers(
        result: serde_json::Value,
    ) -> (
        Url,
        JoinHandle<(serde_json::Value, HashMap<String, String>, Vec<u8>)>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let handle = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buf = Vec::new();
            let header_end = loop {
                let mut chunk = [0u8; 1024];
                let n = socket.read(&mut chunk).await.unwrap();
                assert!(n > 0);
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    break pos + 4;
                }
            };

            let headers = std::str::from_utf8(&buf[..header_end]).unwrap();
            let headers: HashMap<String, String> = headers
                .lines()
                .filter_map(|line| line.split_once(':'))
                .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
                .collect();
            let content_length = headers
                .get("content-length")
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(0);

            while buf.len() < header_end + content_length {
                let mut chunk = [0u8; 1024];
                let n = socket.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
            }

            let body_bytes = buf[header_end..header_end + content_length].to_vec();
            let request: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
            let response = serde_json::json!({
                "jsonrpc": "2.0",
                "id": request["id"],
                "result": result,
            });
            let body = response.to_string();
            let http = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(http.as_bytes()).await.unwrap();
            socket.shutdown().await.unwrap();

            (request, headers, body_bytes)
        });

        (Url::parse(&format!("http://{addr}")).unwrap(), handle)
    }
}
