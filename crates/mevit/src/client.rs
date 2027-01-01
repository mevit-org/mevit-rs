use std::{
    fmt,
    future::Future,
    pin::Pin,
    task::{Context, Poll},
    time::{Duration, Instant},
};

use alloy_primitives::keccak256;
use alloy_signer::SignerSync;
use alloy_signer_local::PrivateKeySigner;
use bon::bon;
use jsonrpsee::{
    core::{
        client::{ClientT, Error as ClientError},
        http_helpers::{self, HttpError},
        traits::ToRpcParams,
    },
    http_client::{
        HeaderValue, HttpBackend, HttpClient, HttpClientBuilder, HttpRequest, RpcLogger,
        RpcService, transport::Error as TransportError,
    },
};
use serde::de::DeserializeOwned;
use tower::{Layer, Service};
use tracing::{debug, trace};
use url::Url;

use crate::Error;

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
                trace!(
                    signer = %signer.address(),
                    body_len = body_bytes.len(),
                    "signing JSON-RPC request"
                );
                let hash = keccak256(&body_bytes);
                let hash_hex = format!("{hash:#x}");
                let signature = signer
                    .sign_message_sync(hash_hex.as_bytes())
                    .map_err(|err| {
                        debug!(error = %err, "failed to sign JSON-RPC request");
                        TransportError::Http(HttpError::Stream(Box::new(std::io::Error::other(
                            format!("failed to sign request: {err}"),
                        ))))
                    })?;
                let header_value = format!("{}:{}", signer.address(), signature);
                let header_value = HeaderValue::from_str(&header_value).map_err(|err| {
                    debug!(error = %err, "invalid X-Flashbots-Signature header");
                    TransportError::Http(HttpError::Stream(Box::new(std::io::Error::other(
                        format!("invalid X-Flashbots-Signature header: {err}"),
                    ))))
                })?;
                parts.headers.insert("x-flashbots-signature", header_value);
            } else {
                trace!(
                    body_len = body_bytes.len(),
                    "sending unsigned JSON-RPC request"
                );
            }

            let req = HttpRequest::from_parts(parts, body_bytes.into());
            inner.call(req).await
        })
    }
}

type SigningHttpClient = HttpClient<RpcLogger<RpcService<SigningService<HttpBackend>>>>;

/// URL input accepted by [`Client::builder()`](Client::builder).
///
/// Any string-like value, including `&str`, `String`, and [`Url`], converts
/// into this type. Parsing happens when building the client.
#[derive(Debug, Clone)]
pub struct UrlInput(String);

impl<T: AsRef<str>> From<T> for UrlInput {
    fn from(value: T) -> Self {
        Self(value.as_ref().to_owned())
    }
}

impl UrlInput {
    fn parse(self, name: &'static str) -> Result<Url, Error> {
        Url::parse(&self.0).map_err(|source| Error::InvalidUrl { name, source })
    }
}

/// Signer input accepted by `Client::builder()`.
///
/// Accepts either an owned [`PrivateKeySigner`] or a reference to one.
/// References are cloned when building the client.
#[derive(Debug, Clone)]
pub struct SignerInput(PrivateKeySigner);

impl From<PrivateKeySigner> for SignerInput {
    fn from(signer: PrivateKeySigner) -> Self {
        Self(signer)
    }
}

impl From<&PrivateKeySigner> for SignerInput {
    fn from(signer: &PrivateKeySigner) -> Self {
        Self(signer.clone())
    }
}

/// JSON-RPC client for submitting bundles to an MEV builder.
#[derive(Debug, Clone)]
pub struct Client {
    url: Url,
    #[cfg(feature = "stats")]
    stats_url: Option<Url>,
    pub(crate) http: SigningHttpClient,
    #[cfg(feature = "stats")]
    pub(crate) stats_http: Option<SigningHttpClient>,
}

impl Client {
    /// Returns the endpoint requests are sent to.
    pub fn url(&self) -> &Url {
        &self.url
    }

    /// Returns the optional endpoint used by builder stats requests.
    ///
    /// Builder stats endpoints are usually hosted separately from the bundle
    /// submission RPC endpoint (for example, `stats.*` instead of `rpc.*`).
    /// When set, stats methods send requests to this URL; otherwise they use
    /// [`Client::url`].
    ///
    /// This method is only available when the `stats` feature is enabled.
    #[cfg(feature = "stats")]
    pub fn stats_url(&self) -> Option<&Url> {
        self.stats_url.as_ref()
    }
}

#[bon]
impl Client {
    /// Creates a client for the given builder URL.
    ///
    /// When `signer` is provided, every JSON-RPC request is signed with the
    /// Flashbots `X-Flashbots-Signature` header. The signer may be passed by
    /// value or by reference (`&PrivateKeySigner`); passing it by reference
    /// leaves the caller's signer available for reuse.
    ///
    /// When the `stats` feature is enabled and `stats_url` is provided,
    /// builder stats methods use it as their endpoint while all other methods
    /// continue to use `url`. Without the `stats` feature, the `stats_url`
    /// builder option is not available.
    ///
    /// `request_timeout` sets the timeout for an entire HTTP request, including
    /// connection setup and reading the response. `connect_timeout` sets the
    /// timeout for establishing the TCP connection. When unset, jsonrpsee's
    /// defaults apply (a 60 second request timeout and no separate connect
    /// timeout).
    #[builder]
    pub fn new(
        #[builder(into)] url: UrlInput,
        #[cfg(feature = "stats")]
        #[builder(into)]
        stats_url: Option<UrlInput>,
        #[builder(into)] signer: Option<SignerInput>,
        request_timeout: Option<Duration>,
        connect_timeout: Option<Duration>,
    ) -> Result<Self, Error> {
        let url = url.parse("URL")?;
        #[cfg(feature = "stats")]
        let stats_url = stats_url.map(|url| url.parse("stats URL")).transpose()?;
        let signer = signer.map(|signer| signer.0);
        debug!(
            url = %url,
            signing_enabled = signer.is_some(),
            ?request_timeout,
            ?connect_timeout,
            "initializing MEV client"
        );
        #[cfg(feature = "stats")]
        if let Some(stats_url) = &stats_url {
            debug!(url = %stats_url, "configured builder stats endpoint");
        }
        let http = build_http_client(&url, signer.clone(), request_timeout, connect_timeout)?;

        #[cfg(feature = "stats")]
        let stats_http = match &stats_url {
            Some(stats_url) => Some(build_http_client(
                stats_url,
                signer,
                request_timeout,
                connect_timeout,
            )?),
            None => None,
        };

        Ok(Self {
            url,
            #[cfg(feature = "stats")]
            stats_url,
            http,
            #[cfg(feature = "stats")]
            stats_http,
        })
    }
}

fn build_http_client(
    url: &Url,
    signer: Option<PrivateKeySigner>,
    request_timeout: Option<Duration>,
    connect_timeout: Option<Duration>,
) -> Result<SigningHttpClient, Error> {
    let mut builder = HttpClientBuilder::default()
        .set_http_middleware(tower::ServiceBuilder::new().layer(SigningLayer { signer }));
    if let Some(timeout) = request_timeout {
        builder = builder.request_timeout(timeout);
    }
    if let Some(timeout) = connect_timeout {
        builder = builder.connect_timeout(timeout);
    }
    Ok(builder.build(url.as_str())?)
}

impl Client {
    pub(crate) async fn request<R, P>(&self, method: &str, params: P) -> Result<R, ClientError>
    where
        R: DeserializeOwned,
        P: ToRpcParams + Send,
    {
        send_request(&self.http, &self.url, method, params).await
    }
}

#[cfg(feature = "stats")]
impl Client {
    pub(crate) fn stats_http(&self) -> &SigningHttpClient {
        self.stats_http.as_ref().unwrap_or(&self.http)
    }

    pub(crate) async fn stats_request<R, P>(
        &self,
        method: &str,
        params: P,
    ) -> Result<R, ClientError>
    where
        R: DeserializeOwned,
        P: ToRpcParams + Send,
    {
        let url = self.stats_url.as_ref().unwrap_or(&self.url);
        send_request(self.stats_http(), url, method, params).await
    }
}

async fn send_request<R, P>(
    http: &SigningHttpClient,
    url: &Url,
    method: &str,
    params: P,
) -> Result<R, ClientError>
where
    R: DeserializeOwned,
    P: ToRpcParams + Send,
{
    debug!(method, url = %url, "sending JSON-RPC request");
    let started = Instant::now();
    let result = http.request(method, params).await;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    match &result {
        Ok(_) => debug!(method, url = %url, elapsed_ms, "JSON-RPC request succeeded"),
        Err(err) => debug!(
            method,
            url = %url,
            elapsed_ms,
            error = %err,
            "JSON-RPC request failed"
        ),
    }
    result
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

    enum MockResponse {
        Result(Value),
        Error { code: i64, message: String },
        HttpError(StatusCode),
        Delayed { result: Value, delay: Duration },
    }

    struct MockState {
        response: MockResponse,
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

        match &state.response {
            MockResponse::Result(result) => (
                StatusCode::OK,
                Json(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": result,
                })),
            )
                .into_response(),
            MockResponse::Error { code, message } => (
                StatusCode::OK,
                Json(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": {
                        "code": code,
                        "message": message,
                    },
                })),
            )
                .into_response(),
            MockResponse::HttpError(status) => (*status, "mock HTTP error").into_response(),
            MockResponse::Delayed { result, delay } => {
                tokio::time::sleep(*delay).await;
                (
                    StatusCode::OK,
                    Json(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": result,
                    })),
                )
                    .into_response()
            }
        }
    }

    async fn spawn_mock_server(response: MockResponse) -> MockServer {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (requests, receiver) = mpsc::unbounded_channel();
        let state = Arc::new(MockState { response, requests });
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

    pub(crate) async fn mock_server(result: Value) -> MockServer {
        spawn_mock_server(MockResponse::Result(result)).await
    }

    pub(crate) async fn mock_error_server(code: i64, message: &str) -> MockServer {
        spawn_mock_server(MockResponse::Error {
            code,
            message: message.to_owned(),
        })
        .await
    }

    pub(crate) async fn mock_http_error_server(status: StatusCode) -> MockServer {
        spawn_mock_server(MockResponse::HttpError(status)).await
    }

    pub(crate) async fn mock_delayed_server(result: Value, delay: Duration) -> MockServer {
        spawn_mock_server(MockResponse::Delayed { result, delay }).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::test_utils::{mock_delayed_server, mock_server};

    #[test]
    fn client_accepts_string_like_urls_and_reports_parse_errors() {
        let client = Client::builder()
            .url("http://localhost:8545")
            .build()
            .unwrap();
        assert_eq!(client.url().as_str(), "http://localhost:8545/");

        let client = Client::builder()
            .url(Url::parse("http://localhost:8545").unwrap())
            .build()
            .unwrap();
        assert_eq!(client.url().as_str(), "http://localhost:8545/");

        let client = Client::builder()
            .url(String::from("http://localhost:8545"))
            .build()
            .unwrap();
        assert_eq!(client.url().as_str(), "http://localhost:8545/");

        let err = Client::builder().url("not a url").build().unwrap_err();
        assert!(matches!(err, Error::InvalidUrl { .. }));
        assert!(err.to_string().contains("invalid URL"));
    }

    #[cfg(feature = "stats")]
    #[test]
    fn client_accepts_stats_url_and_reports_parse_errors() {
        let client = Client::builder()
            .url("http://localhost:8545")
            .stats_url("http://localhost:8546")
            .build()
            .unwrap();
        assert_eq!(
            client.stats_url().map(Url::as_str),
            Some("http://localhost:8546/")
        );

        let client = Client::builder()
            .url("http://localhost:8545")
            .stats_url(Url::parse("http://localhost:8546").unwrap())
            .build()
            .unwrap();
        assert_eq!(
            client.stats_url().map(Url::as_str),
            Some("http://localhost:8546/")
        );

        let client = Client::builder()
            .url("http://localhost:8545")
            .stats_url(String::from("http://localhost:8546"))
            .build()
            .unwrap();
        assert_eq!(
            client.stats_url().map(Url::as_str),
            Some("http://localhost:8546/")
        );

        let err = Client::builder()
            .url("http://localhost:8545")
            .stats_url("not a url")
            .build()
            .unwrap_err();
        assert!(matches!(err, Error::InvalidUrl { .. }));
        assert!(err.to_string().contains("invalid stats URL"));
    }

    #[tokio::test]
    async fn client_builder_accepts_signer_by_reference() {
        let signer: PrivateKeySigner =
            "0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80"
                .parse()
                .unwrap();
        let expected_prefix = format!("{}:", signer.address());
        let mut server = mock_server(serde_json::Value::Null).await;
        let client = Client::builder()
            .url(server.url())
            .signer(&signer)
            .build()
            .unwrap();

        client
            .request::<serde_json::Value, _>("test_method", (serde_json::json!([]),))
            .await
            .unwrap();

        let request = server.next_request().await;
        let header = request
            .header("x-flashbots-signature")
            .expect("missing X-Flashbots-Signature header");
        assert!(header.starts_with(&expected_prefix));
        // The caller still owns the original signer.
        assert!(signer.address().to_string().starts_with("0x"));
    }

    #[tokio::test]
    async fn request_timeout_aborts_slow_requests() {
        let server = mock_delayed_server(serde_json::Value::Null, Duration::from_millis(500)).await;
        let client = Client::builder()
            .url(server.url())
            .request_timeout(Duration::from_millis(50))
            .build()
            .unwrap();

        let err = client
            .request::<serde_json::Value, _>("test_method", (serde_json::json!([]),))
            .await
            .unwrap_err();

        assert!(matches!(err, ClientError::RequestTimeout));
    }
}
