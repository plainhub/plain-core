use crate::{http::websocket::runtime, server::ServerState};
use futures_util::{SinkExt, StreamExt};
use plain_libs::anyhow::{Result, anyhow, ensure};
use plain_libs::tokio_tungstenite::tungstenite::{Message, protocol::WebSocketConfig};
use plain_rs::features::capability::Capability;
use plain_rs::features::services::peers::managed_resources::PeerRoute;
use plain_rs::infrastructure::{
    host::request_scope::NativeRequestScope,
    protocols::websocket::{self, Stream},
};
use serde::Deserialize;
use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{mpsc, oneshot, watch};

pub const MAX_SOCKET_FRAME_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_SOCKET_CONTROL_BYTES: usize = 65536 - 48;
const QUEUE_CAPACITY: usize = 8;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SocketKind {
    Screen,
    ImageEditor,
    Camera,
}

impl SocketKind {
    fn channel(self) -> Result<runtime::Channel> {
        match self {
            Self::Screen => Ok(runtime::Channel::Screen),
            Self::ImageEditor => Ok(runtime::Channel::ImageEditor),
            Self::Camera => Err(anyhow!("Camera requires a peer session")),
        }
    }
    pub(crate) fn path(self) -> &'static str {
        match self {
            Self::Screen => "/screen",
            Self::ImageEditor => "/image_editor",
            Self::Camera => crate::http::websocket::hardware::PATH,
        }
    }
    fn events(self) -> &'static [(u8, &'static str)] {
        match self {
            Self::Camera => &[],
            Self::Screen => &[(1, "SCREEN_MIRROR_VIDEO"), (2, "SCREEN_MIRROR_AUDIO")],
            Self::ImageEditor => &[(3, "IMAGE_EDITOR_READY"), (4, "IMAGE_EDITOR_UPDATE")],
        }
    }
    pub(crate) fn browser_event(self, frame: &[u8]) -> Option<Vec<u8>> {
        let (&kind, payload) = frame.split_first()?;
        let (_, name) = self.events().iter().find(|(code, _)| *code == kind)?;
        websocket::encode_raw(name, payload)
    }
    fn frame(self, event: &str, payload: &[u8]) -> Result<Vec<u8>> {
        let &(kind, _) = self
            .events()
            .iter()
            .find(|(_, name)| *name == event)
            .ok_or_else(|| anyhow!("Invalid socket event"))?;
        ensure!(kind != 3 || payload.is_empty(), "Invalid socket event");
        ensure!(
            payload.len() < MAX_SOCKET_FRAME_BYTES,
            "Socket frame too large"
        );
        let mut bytes = Vec::with_capacity(payload.len() + 1);
        bytes.push(kind);
        bytes.extend_from_slice(payload);
        Ok(bytes)
    }
}

pub(crate) struct Sessions {
    entries: Mutex<HashMap<String, Arc<SocketSession>>>,
    bytes: Arc<tokio::sync::Semaphore>,
}
impl Default for Sessions {
    fn default() -> Self {
        Self {
            entries: Mutex::default(),
            bytes: Arc::new(tokio::sync::Semaphore::new(64 * 1024 * 1024)),
        }
    }
}
struct QueuedFrame {
    bytes: Vec<u8>,
    _permit: tokio::sync::OwnedSemaphorePermit,
}
struct Output {
    frames: Mutex<VecDeque<QueuedFrame>>,
    available: tokio::sync::Notify,
    bytes: Arc<tokio::sync::Semaphore>,
}
struct Command {
    payload: Vec<u8>,
    result: oneshot::Sender<Result<(), String>>,
}
pub struct SocketSession {
    kind: SocketKind,
    scope: NativeRequestScope,
    closed: watch::Sender<bool>,
    commands: mpsc::Sender<Command>,
    reader: tokio::sync::Mutex<()>,
    output: Output,
    error: Mutex<Option<String>>,
}
impl SocketSession {
    pub fn scope_id(&self) -> &str {
        self.scope.id()
    }
    pub fn close(&self) {
        self.closed.send_replace(true);
    }
    async fn canceled(&self) {
        let mut closed = self.closed.subscribe();
        tokio::select! { _ = self.scope.wait_closed() => {}, _ = closed.wait_for(|v| *v) => {} }
    }
    fn current(&self) -> Result<(), String> {
        if *self.closed.borrow() || self.scope.is_closed() {
            return Err(self
                .error
                .lock()
                .unwrap()
                .clone()
                .unwrap_or_else(|| "Socket session closed".into()));
        }
        Ok(())
    }
    pub async fn send(&self, payload: Vec<u8>) -> Result<(), String> {
        self.current()?;
        if self.kind != SocketKind::Screen {
            return Err("Socket is read-only".into());
        }
        if payload.is_empty() || payload.len() > MAX_SOCKET_CONTROL_BYTES {
            return Err("Invalid socket control length".into());
        }
        let (result, reply) = oneshot::channel();
        self.commands
            .try_send(Command { payload, result })
            .map_err(|_| "Socket command backpressure")?;
        tokio::select! {
            biased;
            _ = self.canceled() => Err("Socket session closed".into()),
            result = reply => result.map_err(|_| "Socket session closed".to_owned())?,
        }
    }
    pub async fn read(&self) -> Result<Vec<u8>, String> {
        self.current()?;
        let _reader = self
            .reader
            .try_lock()
            .map_err(|_| "Concurrent socket reader")?;
        let bytes = tokio::select! {
            biased;
            _ = self.canceled() => return Err(self.error.lock().unwrap().clone().unwrap_or_else(|| "Socket session closed".into())),
            frame = self.output.recv() => frame,
        };
        self.current()?;
        Ok(bytes.bytes)
    }
}

#[derive(Clone)]
pub struct NativeSockets {
    state: ServerState,
}
impl NativeSockets {
    pub(crate) fn new(state: ServerState) -> Self {
        Self { state }
    }
    pub fn open(
        &self,
        kind: SocketKind,
        peer_id: Option<String>,
        scope: NativeRequestScope,
    ) -> Result<String, String> {
        self.open_session(kind, peer_id, scope, None)
    }

    pub fn open_session(
        &self,
        kind: SocketKind,
        peer_id: Option<String>,
        scope: NativeRequestScope,
        camera_id: Option<String>,
    ) -> Result<String, String> {
        if kind == SocketKind::Camera {
            if peer_id.is_none() || camera_id.as_ref().is_none_or(|id| id.len() != 36) {
                return Err("Camera requires a peer and session".into());
            }
        } else if camera_id.is_some() {
            return Err("Unexpected camera session".into());
        }
        if scope.is_closed() || *self.state.stop.borrow() {
            return Err("Socket session closed".into());
        }
        let id = plain_libs::utils::uuid::Uuid::new_v4().into_string();
        let (commands, incoming) = mpsc::channel(QUEUE_CAPACITY);
        let (closed, _) = watch::channel(false);
        let session = Arc::new(SocketSession {
            kind,
            scope,
            closed,
            commands,
            reader: tokio::sync::Mutex::new(()),
            output: Output::new(self.state.main_ws.native_sockets.bytes.clone()),
            error: Mutex::default(),
        });
        {
            let mut entries = self.state.main_ws.native_sockets.entries.lock().unwrap();
            if entries.len() >= 128 {
                return Err("Socket capacity reached".into());
            }
            entries.insert(id.clone(), session.clone());
        }
        let state = self.state.clone();
        let handle = id.clone();
        tokio::spawn(async move {
            let mut stop = state.stop.clone();
            let result = tokio::select! {
                biased;
                _ = session.canceled() => Ok(()),
                _ = stop.wait_for(|v| *v) => Err(anyhow!("Server stopped")),
                result = async {
                    if let (Some(id), Some(peer)) = (camera_id, &peer_id) {
                        session.output.publish(kind, vec![0])?;
                        return super::hardware::NativeHardware::new(state.clone())
                            .camera_packets(peer, &id, |frame| {
                                let mut event = Vec::with_capacity(1 + frame.len());
                                event.push(1);
                                event.extend_from_slice(&frame);
                                session.output.publish(kind, event)
                            }).await;
                    }
                    match peer_id {
                        Some(peer_id) => peer(&state, &session, &peer_id, incoming).await,
                        None => local(&state, &handle, &session, incoming).await,
                    }
                } => result,
            };
            if let Err(error) = result {
                *session.error.lock().unwrap() = Some(error.to_string());
            }
            session.close();
            session.output.frames.lock().unwrap().clear();
            runtime::remove_connection(&state, &handle).await;
            state
                .main_ws
                .native_sockets
                .entries
                .lock()
                .unwrap()
                .remove(&handle);
        });
        Ok(id)
    }
    pub fn session(&self, handle: &str) -> Result<Arc<SocketSession>, String> {
        self.state
            .main_ws
            .native_sockets
            .entries
            .lock()
            .unwrap()
            .get(handle)
            .cloned()
            .ok_or_else(|| "Unknown socket session".into())
    }
}

impl Output {
    fn new(bytes: Arc<tokio::sync::Semaphore>) -> Self {
        Self {
            frames: Mutex::new(VecDeque::with_capacity(QUEUE_CAPACITY)),
            available: tokio::sync::Notify::new(),
            bytes,
        }
    }

    fn publish(&self, kind: SocketKind, frame: Vec<u8>) -> Result<()> {
        let mut frames = self.frames.lock().unwrap();
        if frames.len() == QUEUE_CAPACITY {
            ensure!(
                kind != SocketKind::ImageEditor,
                "Socket client backpressure"
            );
            // Keep the readiness marker, then let the decoder detect any lost reference by frame ID.
            let oldest = usize::from(frames[0].bytes == [0]);
            frames.remove(oldest);
        }
        let permit = self
            .bytes
            .clone()
            .try_acquire_many_owned(frame.len() as u32)
            .map_err(|_| anyhow!("Socket byte backpressure"))?;
        frames.push_back(QueuedFrame {
            bytes: frame,
            _permit: permit,
        });
        drop(frames);
        self.available.notify_one();
        Ok(())
    }

    async fn recv(&self) -> QueuedFrame {
        loop {
            if let Some(frame) = self.frames.lock().unwrap().pop_front() {
                return frame;
            }
            self.available.notified().await;
        }
    }
}

async fn local(
    state: &ServerState,
    id: &str,
    session: &SocketSession,
    mut commands: mpsc::Receiver<Command>,
) -> Result<()> {
    let client = state
        .native_client_id()
        .map_err(plain_libs::anyhow::Error::msg)?;
    if session.kind == SocketKind::Screen {
        plain_rs::features::services::capabilities::require(&state.host, Capability::ScreenMirror)
            .await?;
    }
    let channel = session.kind.channel()?;
    let mut events = channel.subscribe(state);
    let mut closed = state.main_ws.register_native(id, client.clone(), channel);
    session.output.publish(session.kind, vec![0])?;
    if session.kind == SocketKind::ImageEditor {
        session
            .output
            .publish(session.kind, session.kind.frame("IMAGE_EDITOR_READY", &[])?)?;
    }
    loop {
        tokio::select! {
            biased;
            _ = closed.changed() => return Err(anyhow!("Socket session revoked")),
            command = commands.recv() => {
                let Some(command) = command else { return Ok(()); };
                let result = runtime::dispatch_controls(state, &command.payload).await;
                let failed = result.is_err();
                let _ = command.result.send(result);
                if failed { return Err(anyhow!("Screen controls unavailable")); }
            },
            event = channel.recv(&mut events) => {
                let event = event.map_err(|error| anyhow!("Socket event stream: {error}"))?;
                let Some(event) = channel.public_event(event, &client) else { continue; };
                let payload = event.binary_payload.unwrap_or_else(|| event.payload.into_bytes());
                session.output.publish(session.kind, session.kind.frame(event.event_type, &payload)?)?;
            }
        }
    }
}

async fn peer(
    state: &ServerState,
    session: &SocketSession,
    peer_id: &str,
    mut commands: mpsc::Receiver<Command>,
) -> Result<()> {
    let (route, mut socket, mut stream) = tokio::time::timeout(Duration::from_secs(10), async {
        let route = state.managed_resources.route(state, peer_id).await?;
        let (socket, stream) = connect_peer(
            state,
            &route,
            session.kind.path(),
            MAX_SOCKET_FRAME_BYTES + 128,
            &[],
            None,
        )
        .await?;
        Ok::<_, plain_libs::anyhow::Error>((route, socket, stream))
    })
    .await??;
    session.output.publish(session.kind, vec![0])?;
    let mut changed = state.db.peer_changes();
    let result = async {
        loop {
            route.check_current(state)?;
            tokio::select! {
                biased;
                _ = changed.changed() => { route.check_current(state)?; },
                command = commands.recv() => {
                    let Some(command) = command else { return Ok(()); };
                    let result = send_peer(&route, &mut socket, &mut stream, &command.payload).await;
                    let failed = result.is_err();
                    let _ = command.result.send(result.map_err(|error| error.to_string()));
                    if failed { return Err(anyhow!("Socket send failed")); }
                },
                message = socket.next() => match message {
                    Some(Ok(Message::Binary(bytes))) => {
                        route.check_current(state)?;
                        let plain = stream.decode(&bytes, &route.key).ok_or_else(|| anyhow!("Invalid socket frame"))?;
                        let (kind, payload) = websocket::decode_raw(&plain).ok_or_else(|| anyhow!("Invalid socket event"))?;
                        session.output.publish(session.kind, session.kind.frame(kind, payload)?)?;
                    },
                    Some(Ok(Message::Ping(bytes))) => { socket.send(Message::Pong(bytes)).await?; },
                    Some(Ok(Message::Pong(_))) => {},
                    _ => return Err(anyhow!("Socket connection closed")),
                }
            }
        }
    }.await;
    let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
    result
}

pub(super) type PeerSocket = plain_libs::tokio_tungstenite::WebSocketStream<
    plain_libs::tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
>;

pub(super) async fn connect_peer(
    state: &ServerState,
    route: &PeerRoute,
    path: &str,
    max_bytes: usize,
    proof: &[u8],
    header: Option<(&'static str, &'static str)>,
) -> Result<(PeerSocket, Stream)> {
    let mut url = route.base.join(path)?;
    url.set_scheme("wss")
        .map_err(|_| anyhow!("Invalid managed address"))?;
    url.query_pairs_mut().append_pair("cid", &route.client_id);
    use plain_libs::tungstenite::client::IntoClientRequest;
    let mut request = url.as_str().into_client_request()?;
    if let Some((name, value)) = header {
        request.headers_mut().insert(name, value.parse()?);
    }
    let (mut socket, _) = plain_libs::tokio_tungstenite::connect_async_tls_with_config(
        request,
        Some(
            WebSocketConfig::default()
                .max_message_size(Some(max_bytes))
                .max_frame_size(Some(max_bytes)),
        ),
        path == "/screen",
        Some(plain_libs::tokio_tungstenite::Connector::Rustls(Arc::new(
            plain_libs::protocols::http_client::pinned_tls_config(route.pin)?,
        ))),
    )
    .await?;
    route.check_current(state)?;
    let registration = websocket::registration(&route.key, &route.client_id, path)
        .ok_or_else(|| anyhow!("Socket registration failed"))?;
    socket
        .send(Message::Binary(registration.clone().into()))
        .await?;
    let Message::Binary(ack) = socket
        .next()
        .await
        .ok_or_else(|| anyhow!("Socket handshake closed"))??
    else {
        return Err(anyhow!("Encrypted socket acknowledgement required"));
    };
    let mut stream =
        websocket::acknowledge(&route.key, &route.client_id, path, &registration, &ack)
            .ok_or_else(|| anyhow!("Invalid socket acknowledgement"))?;
    let confirmation = stream
        .encode(proof, &route.key)
        .ok_or_else(|| anyhow!("Socket confirmation failed"))?;
    socket.send(Message::Binary(confirmation.into())).await?;
    route.check_current(state)?;
    Ok((socket, stream))
}

pub(super) async fn send_peer(
    route: &PeerRoute,
    socket: &mut PeerSocket,
    stream: &mut Stream,
    payload: &[u8],
) -> Result<()> {
    let encrypted = stream
        .encode(payload, &route.key)
        .ok_or_else(|| anyhow!("Socket control encryption failed"))?;
    tokio::time::timeout(
        Duration::from_secs(2),
        socket.send(Message::Binary(encrypted.into())),
    )
    .await??;
    Ok(())
}

#[cfg(test)]
#[path = "../../../tests/plain-server/unit/native/sockets.rs"]
mod tests;
