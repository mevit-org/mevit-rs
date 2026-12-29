use std::{
    fmt,
    future::Future,
    pin::Pin,
    task::{Context, Poll},
};

use alloy_primitives::keccak256;
use alloy_signer::SignerSync;
use alloy_signer_local::PrivateKeySigner;
use bon::bon;
use jsonrpsee::{
    core::{
        client::Error,
        http_helpers::{self, HttpError},
    },
    http_client::{
        HeaderValue, HttpClient, HttpClientBuilder, HttpRequest, transport::Error as TransportError,
    },
};
use tower::{Layer, Service};
use url::Url;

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
    use std::sync::Arc;

    use axum::{
        Json, Router,
        body::Bytes,
        extract::{DefaultBodyLimit, State},
        http::{HeaderMap, StatusCode},
        response::IntoResponse,
        routing::post,
    };
    use serde_json::{Value, json};
    use tokio::{net::TcpListener, sync::mpsc, task::JoinHandle};

    use super::*;

    pub(crate) struct CapturedRequest {
        pub(crate) json: Value,
        pub(crate) headers: HeaderMap,
        pub(crate) body: Vec<u8>,
    }

    impl CapturedRequest {
        pub(crate) fn header(&self, name: &str) -> Option<&str> {
            self.headers.get(name).and_then(|value| value.to_str().ok())
        }
    }

    pub(crate) struct MockServer {
        url: Url,
        requests: mpsc::UnboundedReceiver<CapturedRequest>,
        handle: JoinHandle<()>,
    }

    impl MockServer {
        pub(crate) fn url(&self) -> Url {
            self.url.clone()
        }

        pub(crate) async fn next_request(&mut self) -> CapturedRequest {
            self.requests
                .recv()
                .await
                .expect("mock server received no request")
        }
    }

    impl Drop for MockServer {
        fn drop(&mut self) {
            self.handle.abort();
        }
    }

    struct MockState {
        result: Value,
        requests: mpsc::UnboundedSender<CapturedRequest>,
    }

    async fn handle_request(
        State(state): State<Arc<MockState>>,
        headers: HeaderMap,
        body: Bytes,
    ) -> impl IntoResponse {
        let request: Value = serde_json::from_slice(&body).unwrap();
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let _ = state.requests.send(CapturedRequest {
            json: request,
            headers,
            body: body.to_vec(),
        });

        (
            StatusCode::OK,
            Json(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": state.result,
            })),
        )
    }

    pub(crate) async fn mock_server(result: Value) -> MockServer {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (requests, receiver) = mpsc::unbounded_channel();
        let state = Arc::new(MockState { result, requests });
        let app = Router::new()
            .route("/", post(handle_request))
            .layer(DefaultBodyLimit::disable())
            .with_state(state);
        let handle = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        MockServer {
            url: Url::parse(&format!("http://{addr}")).unwrap(),
            requests: receiver,
            handle,
        }
    }
}
