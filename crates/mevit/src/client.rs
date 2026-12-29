use bon::bon;
use jsonrpsee::http_client::{HttpClient, HttpClientBuilder};
use url::Url;

use crate::error::Error;

/// JSON-RPC client for submitting bundles to an MEV builder.
#[derive(Debug, Clone)]
pub struct Client {
    /// The endpoint requests are sent to.
    pub url: Url,
    pub(crate) http: HttpClient,
}

#[bon]
impl Client {
    /// Creates a client for the given builder URL
    #[builder]
    pub fn new(url: Url) -> Result<Self, Error> {
        let http = HttpClientBuilder::default().build(url.as_str())?;

        Ok(Self { url, http })
    }
}

#[cfg(test)]
pub(crate) mod test_utils {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        task::JoinHandle,
    };

    use super::*;

    pub(crate) async fn mock_server(
        result: serde_json::Value,
    ) -> (Url, JoinHandle<serde_json::Value>) {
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
            let content_length = headers
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length")
                        .then(|| value.trim().parse::<usize>().ok())
                        .flatten()
                })
                .unwrap_or(0);

            while buf.len() < header_end + content_length {
                let mut chunk = [0u8; 1024];
                let n = socket.read(&mut chunk).await.unwrap();
                if n == 0 {
                    break;
                }
                buf.extend_from_slice(&chunk[..n]);
            }

            let request: serde_json::Value =
                serde_json::from_slice(&buf[header_end..header_end + content_length]).unwrap();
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

            request
        });

        (Url::parse(&format!("http://{addr}")).unwrap(), handle)
    }
}
