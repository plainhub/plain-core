use crate::http::ConnectionScheme;
use crate::server::ServerState;
use futures_util::{SinkExt, StreamExt};
use plain_libs::axum::{
    Extension, Router,
    body::{Body, Bytes},
    extract::ConnectInfo,
    http::{HeaderMap, HeaderName, HeaderValue, Method, Request, Uri, header},
};
use plain_libs::http_body_util::BodyExt;
use plain_libs::hyper::server::conn::http1;
use plain_libs::hyper_util::{rt::TokioIo, service::TowerToHyperService};
use plain_libs::serde_json::{self, Value};
use plain_libs::tokio_tungstenite::{WebSocketStream, client_async_with_config};
use plain_libs::tower::ServiceExt;
use plain_libs::tungstenite::{Message, client::IntoClientRequest, protocol::WebSocketConfig};
use std::{collections::HashMap, net::SocketAddr, time::Duration};
use tokio::{io::DuplexStream, sync::watch, task::JoinHandle, time::timeout};

const OPEN_HTTP: u8 = 1;
const OPEN_SOCKET: u8 = 2;
const SEND: u8 = 6;
const READ: u8 = 7;
const CLOSE: u8 = 8;
const RESET: u8 = 9;
const MAX_CHANNELS: usize = 64;
const MAX_PACKET: usize = 12 * 1024 * 1024;
const MAX_CHUNK: usize = 64 * 1024;
const HOST: &str = "plainapp-usb";
const IO_TIMEOUT: Duration = Duration::from_secs(15);

type Result<T> = std::result::Result<T, u16>;
type Reply = (u16, Vec<u8>);

pub struct Accessory {
    state: ServerState,
    gateway: Option<(Router, watch::Receiver<bool>)>,
    channels: HashMap<u8, Channel>,
}

struct Channel {
    stop: watch::Receiver<bool>,
    stream: Stream,
}

enum Stream {
    Body {
        body: Body,
        pending: Bytes,
    },
    Socket {
        socket: Box<WebSocketStream<DuplexStream>>,
        _server: ConnectionTask,
    },
}

struct ConnectionTask(JoinHandle<()>);

impl Drop for ConnectionTask {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Accessory {
    pub(crate) fn new(state: ServerState) -> Self {
        Self {
            state,
            gateway: None,
            channels: HashMap::new(),
        }
    }

    async fn remote_router(&mut self) -> Result<(Router, watch::Receiver<bool>)> {
        if let Some((router, stop)) = &self.gateway
            && !stopped(stop)
        {
            return Ok((router.clone(), stop.clone()));
        }
        let stop = self
            .state
            .public_server
            .lock()
            .await
            .as_ref()
            .ok_or(503u16)?
            .stop
            .subscribe();
        let router = as_remote(crate::http::router::build_router(
            self.state.clone(),
            stop.clone(),
        ));
        self.gateway = Some((router.clone(), stop.clone()));
        Ok((router, stop))
    }

    pub async fn exchange(&mut self, packet: &[u8]) -> Vec<u8> {
        match self.dispatch(packet).await {
            Ok((status, bytes)) => [status.to_le_bytes().as_slice(), &bytes].concat(),
            Err(status) => status.to_le_bytes().to_vec(),
        }
    }

    async fn dispatch(&mut self, packet: &[u8]) -> Result<Reply> {
        let (&[op, slot], rest) = packet.split_first_chunk::<2>().ok_or(400u16)?;
        if op == RESET && slot == 0 && rest.len() == 16 {
            self.channels.clear();
            return Ok((200, rest.to_vec()));
        }
        if slot == 0 {
            return Err(400);
        }
        if op == CLOSE {
            self.channels.remove(&slot);
            return Ok((200, vec![]));
        }
        if matches!(op, OPEN_HTTP | OPEN_SOCKET) {
            self.channels.retain(|_, channel| !stopped(&channel.stop));
            if self.channels.contains_key(&slot) || self.channels.len() >= MAX_CHANNELS {
                return Err(429);
            }
            let (&len, data) = rest.split_first_chunk::<2>().ok_or(400u16)?;
            let (metadata, body) = data
                .split_at_checked(u16::from_le_bytes(len) as usize)
                .ok_or(400u16)?;
            let request = RemoteRequest::parse(metadata)?;
            let (router, stop) = self.remote_router().await?;
            let (reply, stream) = while_running(stop.clone(), async move {
                if op == OPEN_SOCKET {
                    open_socket(router, request, body).await
                } else {
                    open_http(router, request, body).await
                }
            })
            .await?;
            self.channels.insert(slot, Channel { stop, stream });
            return Ok(reply);
        }
        let channel = self.channels.get_mut(&slot).ok_or(410u16)?;
        let result = while_running(channel.stop.clone(), channel.stream.exchange(op, rest)).await;
        if result.is_err() {
            self.channels.remove(&slot);
        }
        result
    }
}

fn as_remote(router: Router) -> Router {
    // USB has no IP address. Never attach loopback or take a peer address from USB metadata.
    router
        .layer(Extension(ConnectInfo(SocketAddr::from(([0, 0, 0, 0], 0)))))
        .layer(Extension(ConnectionScheme("http")))
}

fn stopped(stop: &watch::Receiver<bool>) -> bool {
    *stop.borrow() || stop.has_changed().is_err()
}

async fn while_running<T>(
    mut stop: watch::Receiver<bool>,
    operation: impl Future<Output = Result<T>>,
) -> Result<T> {
    if stopped(&stop) {
        return Err(503);
    }
    tokio::select! {
        biased;
        _ = async { let _ = stop.wait_for(|stopped| *stopped).await; } => Err(503),
        result = timeout(IO_TIMEOUT, operation) => result.map_err(|_| 504u16)?,
    }
}

struct RemoteRequest {
    method: Method,
    path: Uri,
    headers: HeaderMap,
}

impl RemoteRequest {
    fn parse(metadata: &[u8]) -> Result<Self> {
        let meta: Value = serde_json::from_slice(metadata).map_err(|_| 400u16)?;
        let method: Method = meta["method"]
            .as_str()
            .ok_or(400u16)?
            .parse()
            .map_err(|_| 400u16)?;
        let target = meta["path"].as_str().ok_or(400u16)?;
        let path: Uri = target.parse().map_err(|_| 400u16)?;
        if !target.starts_with('/')
            || target.starts_with("//")
            || target.contains('#')
            || path.authority().is_some()
            || path.scheme().is_some()
        {
            return Err(400);
        }
        let mut headers = HeaderMap::new();
        if let Some(supplied) = meta.get("headers") {
            for (name, value) in supplied.as_object().ok_or(400u16)? {
                let name: HeaderName = name.parse().map_err(|_| 400u16)?;
                let value = value.as_str().ok_or(400u16)?;
                if matches!(
                    name.as_str(),
                    "host"
                        | "connection"
                        | "upgrade"
                        | "transfer-encoding"
                        | "content-length"
                        | "proxy-connection"
                        | "keep-alive"
                        | "te"
                        | "trailer"
                ) || name.as_str().starts_with("sec-websocket-")
                {
                    continue;
                }
                headers.insert(name, HeaderValue::from_str(value).map_err(|_| 400u16)?);
            }
        }
        // The deployed WebUSB bridge sends these three fields outside the header map.
        for (field, name) in [
            ("clientId", HeaderName::from_static("c-id")),
            ("contentType", header::CONTENT_TYPE),
            ("range", header::RANGE),
        ] {
            if let Some(value) = meta[field].as_str() {
                headers.insert(name, HeaderValue::from_str(value).map_err(|_| 400u16)?);
            }
        }
        headers.insert(header::HOST, HeaderValue::from_static(HOST));
        Ok(Self {
            method,
            path,
            headers,
        })
    }
}

async fn open_http(router: Router, request: RemoteRequest, body: &[u8]) -> Result<(Reply, Stream)> {
    let mut incoming = Request::new(Body::from(body.to_vec()));
    *incoming.method_mut() = request.method;
    *incoming.uri_mut() = request.path;
    *incoming.headers_mut() = request.headers;
    let response = router
        .oneshot(incoming)
        .await
        .unwrap_or_else(|never| match never {});
    let (parts, body) = response.into_parts();
    let mut headers = serde_json::Map::new();
    for (name, value) in parts.headers {
        if let (Some(name), Ok(value)) = (name, value.to_str()) {
            headers.insert(name.to_string(), Value::String(value.into()));
        }
    }
    let metadata = serde_json::to_vec(&headers).map_err(|_| 502u16)?;
    if metadata.len() > MAX_CHUNK {
        return Err(502);
    }
    Ok((
        (parts.status.as_u16(), metadata),
        Stream::Body {
            body,
            pending: Bytes::new(),
        },
    ))
}

async fn open_socket(
    router: Router,
    request: RemoteRequest,
    body: &[u8],
) -> Result<(Reply, Stream)> {
    if request.method != Method::GET || !body.is_empty() {
        return Err(400);
    }
    let mut url =
        plain_libs::protocols::http_client::Url::parse(&format!("ws://{HOST}{}", request.path))
            .map_err(|_| 400u16)?;
    if !url.query_pairs().any(|(key, _)| key == "cid")
        && let Some(id) = request
            .headers
            .get("c-id")
            .and_then(|value| value.to_str().ok())
    {
        url.query_pairs_mut().append_pair("cid", id);
    }
    let mut upgrade = url.as_str().into_client_request().map_err(|_| 400u16)?;
    upgrade.headers_mut().extend(request.headers);
    let (client, wire) = tokio::io::duplex(MAX_CHUNK);
    let server = ConnectionTask(tokio::spawn(async move {
        let _ = http1::Builder::new()
            .serve_connection(TokioIo::new(wire), TowerToHyperService::new(router))
            .with_upgrades()
            .await;
    }));
    let config = WebSocketConfig::default().max_message_size(Some(MAX_PACKET - 3));
    let (socket, _) = client_async_with_config(upgrade, client, Some(config))
        .await
        .map_err(|error| match error {
            plain_libs::tungstenite::Error::Http(response) => response.status().as_u16(),
            _ => 502u16,
        })?;
    Ok((
        (200, vec![]),
        Stream::Socket {
            socket: Box::new(socket),
            _server: server,
        },
    ))
}

impl Stream {
    async fn exchange(&mut self, op: u8, rest: &[u8]) -> Result<Reply> {
        let response = match (op, self) {
            (SEND, Self::Socket { socket, .. }) => {
                let (&kind, data) = rest.split_first().ok_or(400u16)?;
                let msg = match kind {
                    1 => Message::Text(
                        std::str::from_utf8(data)
                            .map_err(|_| 400u16)?
                            .to_owned()
                            .into(),
                    ),
                    2 => Message::Binary(data.to_vec().into()),
                    _ => return Err(400),
                };
                socket.send(msg).await.map_err(|_| 502u16)?;
                vec![]
            }
            (READ, Self::Socket { socket, .. }) if rest.is_empty() => {
                match timeout(Duration::from_millis(2), socket.next()).await {
                    Ok(Some(Ok(Message::Text(text)))) => [&[1u8][..], text.as_bytes()].concat(),
                    Ok(Some(Ok(Message::Binary(bytes)))) => [&[2u8][..], bytes.as_ref()].concat(),
                    Ok(Some(Ok(Message::Close(reason)))) => [
                        &[3u8][..],
                        reason.as_ref().map_or(&[][..], |r| r.reason.as_bytes()),
                    ]
                    .concat(),
                    Ok(Some(Ok(_))) | Err(_) => vec![],
                    Ok(None) => vec![3],
                    Ok(Some(Err(_))) => return Err(502),
                }
            }
            (READ, Self::Body { body, pending }) if rest.is_empty() => {
                while pending.is_empty() {
                    let Some(frame) = body.frame().await else {
                        break;
                    };
                    if let Ok(data) = frame.map_err(|_| 502u16)?.into_data() {
                        *pending = data;
                    }
                }
                pending.split_to(pending.len().min(MAX_CHUNK)).to_vec()
            }
            _ => return Err(400),
        };
        Ok((200, response))
    }
}

#[cfg(test)]
#[path = "../../../tests/plain-server/unit/http/accessory.rs"]
mod tests;
