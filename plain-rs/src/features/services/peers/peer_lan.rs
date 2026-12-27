use crate::infrastructure::transport::contract::PeerDispatch;
use crate::runtime::Runtime as CoreRuntime;
use plain_libs::anyhow::{Result, ensure};
use futures_util::StreamExt;
use plain_libs::protocols::http_client;
use plain_libs::serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

mod attachment;
pub use attachment::get_attachment;

pub struct Lan {
    attachments: Mutex<HashMap<String, attachment::RouteSlot>>,
    pub client: http_client::Client,
    pub capacity: Arc<tokio::sync::Semaphore>,
}
impl Lan {
    pub fn new() -> Result<Self> {
        Ok(Self {
            attachments: Mutex::default(),
            client: http_client::builder()
                .danger_accept_invalid_certs(true)
                .redirect(http_client::redirect::Policy::none())
                .connect_timeout(Duration::from_secs(3))
                .build()?,
            capacity: Arc::new(tokio::sync::Semaphore::new(4)),
        })
    }

    pub fn forget(&self, peer: &str) {
        self.attachments.lock().unwrap().remove(peer);
    }
}
#[derive(Debug)]
pub enum Failure {
    Unavailable(String),
    Fatal(String),
}
pub async fn send(
    state: &CoreRuntime,
    dispatch: &PeerDispatch<'_>,
    body: &str,
    validate: impl Fn() -> Result<(), String>,
) -> Result<Value, Failure> {
    let _permit = state
        .lan
        .capacity
        .clone()
        .acquire_owned()
        .await
        .map_err(|e| Failure::Fatal(e.to_string()))?;
    validate().map_err(Failure::Fatal)?;
    let peer =
        crate::features::services::peers::peer_address::current_identity(&state.db, &dispatch.peer.id, dispatch.peer)
            .map_err(|e| Failure::Fatal(e.to_string()))?;
    let (cipher, response_key) = dispatch.seal(body).map_err(Failure::Fatal)?;
    let context = crate::infrastructure::transport::http_response::Context::new(&cipher);
    let response = state
        .lan
        .client
        .post(
            peer.peer_graphql_url()
                .ok_or_else(|| Failure::Unavailable("No peer address".into()))?,
        )
        .timeout(Duration::from_secs(10))
        .header("content-type", "application/octet-stream")
        .header("c-id", dispatch.client_id)
        .header("c-cid", dispatch.channel_id)
        .body(cipher)
        .send()
        .await
        .map_err(|error| {
            Failure::Unavailable(if error.is_timeout() && !error.is_connect() {
                "LAN response timed out; delivery is unconfirmed".into()
            } else {
                error.to_string()
            })
        })?;
    let status = response.status();
    let bytes = limited(response, 4 * 1024 * 1024)
        .await
        .map_err(|e| Failure::Fatal(e.to_string()))?;
    authenticated_response(status, &bytes, context, &response_key)
}

pub(super) fn authenticated_response(
    status: plain_libs::http::StatusCode,
    bytes: &[u8],
    context: crate::infrastructure::transport::http_response::Context,
    response_key: &[u8],
) -> Result<Value, Failure> {
    let plain = context
        .decrypt(response_key, bytes)
        .ok_or_else(|| Failure::Fatal("Failed to authenticate peer response".into()))?;
    if !status.is_success() {
        return Ok(json!({"data":null,"errors":[{"message":format!("Peer HTTP {status}")}]}));
    }
    let response: Value =
        plain_libs::serde_json::from_slice(&plain).map_err(|e| Failure::Fatal(e.to_string()))?;
    if !response.is_object() {
        return Err(Failure::Fatal("Peer response is not a JSON object".into()));
    }
    Ok(response)
}
pub async fn limited(response: http_client::Response, limit: usize) -> Result<Vec<u8>> {
    ensure!(
        response.content_length().is_none_or(|n| n <= limit as u64),
        "Peer response exceeds limit"
    );
    limited_chunks(response.bytes_stream(), limit).await
}

pub async fn limited_chunks<S, E>(chunks: S, limit: usize) -> Result<Vec<u8>>
where
    S: futures_util::Stream<Item = std::result::Result<bytes::Bytes, E>>,
    E: std::error::Error + Send + Sync + 'static,
{
    futures_util::pin_mut!(chunks);
    let mut body = vec![];
    while let Some(bytes) = chunks.next().await {
        let bytes = bytes?;
        ensure!(
            body.len() + bytes.len() <= limit,
            "Peer response exceeds limit"
        );
        body.extend_from_slice(&bytes);
    }
    Ok(body)
}

pub fn incoming_chunks(
    mut body: plain_libs::hyper::body::Incoming,
) -> impl futures_core::Stream<Item = Result<bytes::Bytes, plain_libs::hyper::Error>> {
    use plain_libs::hyper::body::Body;
    futures_util::stream::poll_fn(move |cx| {
        loop {
            match std::pin::Pin::new(&mut body).poll_frame(cx) {
                std::task::Poll::Ready(Some(Ok(frame))) => match frame.into_data() {
                    Ok(bytes) => return std::task::Poll::Ready(Some(Ok(bytes))),
                    Err(_) => continue,
                },
                std::task::Poll::Ready(Some(Err(error))) => {
                    return std::task::Poll::Ready(Some(Err(error)));
                }
                std::task::Poll::Ready(None) => return std::task::Poll::Ready(None),
                std::task::Poll::Pending => return std::task::Poll::Pending,
            }
        }
    })
}
