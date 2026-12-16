use plain_rs::features::access_error::AccessErrorCode;
use plain_rs::features::services::auth_error::{AuthErrorCode, AuthFailure};
use plain_rs::infrastructure::graphql_error::GraphqlErrorCode;
use plain_rs::infrastructure::protocols::graphql::error::SubscriptionErrorCode;
use crate::http::auth::ws_login::{login_close_code, login_error};
use crate::server::ServerState;
use futures_util::{SinkExt, StreamExt};
use plain_libs::axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
use plain_libs::protocols::websocket::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use plain_libs::serde_json::{Value, json};
use plain_rs::features::capability::Capability;
use plain_rs::features::prefs::security::PasswordType;
use plain_rs::features::services::confirmation_channel;
use plain_rs::infrastructure::events::WsEvent;
use serde::Deserialize;
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddr},
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::sync::{broadcast, mpsc};

const MAX_UNAUTHENTICATED_CONNECTIONS: usize = 128;
const MAX_UNAUTHENTICATED_CONNECTIONS_PER_IP: usize = 5;
const INITIAL_MESSAGE_TIMEOUT: Duration = Duration::from_secs(10);
const LOGIN_HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(60);

pub(crate) struct Runtime {
    pub(crate) native_sockets: Arc<crate::native::sockets::Sessions>,
    pub(crate) screen_events: tokio::sync::broadcast::Sender<WsEvent>,
    connections: Mutex<HashMap<String, Connection>>,
    unauthenticated: Mutex<HashMap<IpAddr, usize>>,
}
impl Default for Runtime {
    fn default() -> Self {
        Self {
            native_sockets: Arc::default(),
            connections: Mutex::default(),
            unauthenticated: Mutex::default(),
            screen_events: tokio::sync::broadcast::channel(32).0,
        }
    }
}

pub(super) struct UnauthenticatedConnection {
    runtime: Arc<Runtime>,
    ip: IpAddr,
}

impl Drop for UnauthenticatedConnection {
    fn drop(&mut self) {
        let mut active = self.runtime.unauthenticated.lock().unwrap();
        let count = active.get_mut(&self.ip).unwrap();
        *count -= 1;
        if *count == 0 {
            active.remove(&self.ip);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Channel {
    Auth,
    Screen,
    ImageEditor,
}

pub(crate) fn is_screen_event(kind: &str) -> bool {
    matches!(kind, "SCREEN_MIRROR_VIDEO" | "SCREEN_MIRROR_AUDIO")
}

struct Connection {
    channel: Channel,
    client_id: String,
    registered: bool,
    native: bool,
    outgoing: Option<mpsc::Sender<Message>>,
    pending: Option<String>,
    closing: tokio::sync::watch::Sender<Option<(u16, &'static str)>>,
}
impl Runtime {
    pub(super) fn reserve_unauthenticated(self: &Arc<Self>, ip: IpAddr) -> Option<UnauthenticatedConnection> {
        let mut active = self.unauthenticated.lock().unwrap();
        if active.get(&ip).copied().unwrap_or(0) >= MAX_UNAUTHENTICATED_CONNECTIONS_PER_IP
            || active.values().sum::<usize>() >= MAX_UNAUTHENTICATED_CONNECTIONS
        {
            return None;
        }
        *active.entry(ip).or_default() += 1;
        Some(UnauthenticatedConnection {
            runtime: self.clone(),
            ip,
        })
    }

    #[cfg(test)]
    pub(crate) fn has_client_connection(&self, client_id: &str) -> bool {
        self.connections
            .lock()
            .unwrap()
            .values()
            .any(|connection| connection.client_id == client_id)
    }
    pub(crate) fn login_pending(&self, request_id: &str) -> bool {
        self.connections.lock().unwrap().values().any(|connection| {
            connection.pending.as_deref() == Some(request_id)
                && connection.closing.borrow().is_none()
        })
    }
    pub(crate) fn close_client(
        &self,
        sessions: &crate::graphql::subscriptions::session::Sessions,
        client_id: Option<&str>,
    ) {
        sessions.close_remote_clients(client_id);
        let connections = self.connections.lock().unwrap();
        for c in connections
            .values()
            .filter(|c| !c.native && client_id.is_none_or(|id| c.client_id == id))
        {
            let _ = c.closing.send(Some((1000, "")));
        }
        drop(connections);
    }
    pub(crate) async fn complete(
        &self,
        state: &ServerState,
        request_id: &str,
        result: &Value,
    ) -> plain_libs::anyhow::Result<()> {
        let outgoing = self
            .connections
            .lock()
            .unwrap()
            .iter_mut()
            .find(|(_, c)| c.pending.as_deref() == Some(request_id))
            .and_then(|(_, c)| {
                c.pending = None;
                c.outgoing.clone()
            });
        if let Some(outgoing) = outgoing {
            tokio::time::timeout(
                Duration::from_secs(2),
                outgoing.send(Message::Binary(
                    plain_libs::utils::base64::base64_decode(
                        result["frame"].as_str().unwrap_or_default(),
                    )
                    .into(),
                )),
            )
            .await??;
            completed(state, result).await;
        }
        Ok(())
    }
    pub(crate) fn reject(&self, request_id: &str) {
        self.fail_login(request_id, AuthErrorCode::Rejected);
    }
    pub(crate) fn fail_login(&self, request_id: &str, reason: AuthErrorCode) {
        if let Some(c) = self
            .connections
            .lock()
            .unwrap()
            .values()
            .find(|c| c.pending.as_deref() == Some(request_id))
        {
            let _ = c.closing.send(Some((login_close_code(reason), reason.as_str())));
        }
    }
}
fn close(code: u16, reason: &'static str) -> Message {
    Message::Close(Some(CloseFrame {
        code: code.into(),
        reason: reason.into(),
    }))
}
fn enabled(state: &ServerState) -> bool {
    state.prefs.get_or("remote_access", true)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Params {
    #[serde(default)]
    cid: String,
}
pub(super) fn upgrade(
    state: ServerState,
    params: Params,
    remote: SocketAddr,
    ws: WebSocketUpgrade,
    channel: Channel,
) -> Response {
    let Some(permit) = state.main_ws.reserve_unauthenticated(remote.ip()) else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    ws.max_message_size(65536)
        .max_frame_size(65536)
        .on_upgrade(move |socket| {
            run(
                socket,
                state,
                params,
                remote.ip().to_string(),
                channel,
                permit,
            )
        })
        .into_response()
}

fn login_failure(
    state: &ServerState,
    client_id: &str,
    ip: &str,
    reason: AuthErrorCode,
) -> Message {
    let client = plain_rs::infrastructure::db::AuditEventClient {
        client_id: client_id.to_owned(),
        client_ip: ip.to_owned(),
        ..Default::default()
    };
    match crate::http::auth::ws_login::record_failure(state, &client, reason) {
        Ok(()) => close(login_close_code(reason), reason.as_str()),
        Err(error) => {
            log::error!("Cannot record login failure: {error}");
            close(1011, AuthErrorCode::InternalError.as_str())
        }
    }
}
async fn completed(state: &ServerState, result: &Value) {
    let mut request = result["request"].clone();
    if let Some(request) = request.as_object_mut() {
        request.remove("password");
    }
    if let Err(error) = state.host.notify(
        "systemWebLoginCompleted",
        json!({"request":request,"chatPaired":result["response"]["chatPaired"],"clientIp":result["clientIp"]}),
    ) {
        log::warn!("Web login completion callback: {error}");
    }
}
async fn run(
    mut socket: WebSocket,
    state: ServerState,
    params: Params,
    ip: String,
    channel: Channel,
    permit: UnauthenticatedConnection,
) {
    let mut permit = Some(permit);
    let mut cancel_reason = AuthErrorCode::Canceled;
    if !enabled(&state) || !plain_rs::features::client_identity::is_valid(&params.cid) {
        let reason = if !plain_rs::features::client_identity::is_valid(&params.cid) {
            AuthErrorCode::InvalidLoginRequest
        } else {
            AuthErrorCode::RemoteAccessDisabled
        };
        let _ = socket.send(close(1008, reason.as_str())).await;
        return;
    }
    if channel == Channel::Auth {
        if let Err(error) = crate::http::auth::ws_login::admit_attempt(&state, &params.cid, &ip) {
            let reason = login_error(&error);
            let _ = socket
                .send(login_failure(&state, &params.cid, &ip, reason))
                .await;
            return;
        }
    }
    let id = plain_libs::utils::uuid::Uuid::new_v4().into_string();
    let (sender, mut outgoing) = mpsc::channel(8);
    let (closing, mut closed) = tokio::sync::watch::channel(None);
    state.main_ws.connections.lock().unwrap().insert(
        id.clone(),
        Connection {
            channel,
            client_id: params.cid.clone(),
            registered: false,
            native: false,
            outgoing: Some(sender),
            pending: None,
            closing,
        },
    );
    let mut registered = false;
    let mut stream: Option<plain_rs::infrastructure::protocols::websocket::Stream> = None;
    let mut receiver = channel.subscribe(&state);
    let mut pending: Option<String> = None;
    enum LoginHandshake {
        AwaitingHello,
        Opaque {
            login: plain_libs::auth::server::Login,
            context: Vec<u8>,
            credential: plain_rs::features::prefs::security::PasswordCredential,
            created: std::time::Instant,
        },
        Ready(confirmation_channel::Channel),
        Submitted,
    }
    let mut handshake = LoginHandshake::AwaitingHello;
    let initial_deadline = tokio::time::sleep(INITIAL_MESSAGE_TIMEOUT);
    tokio::pin!(initial_deadline);
    let deadline = tokio::time::sleep(Duration::from_secs(300));
    tokio::pin!(deadline);
    let mut stop = state.stop.clone();
    loop {
        let message = tokio::select! {
            _ = stop.changed() => break,
            _ = &mut initial_deadline, if !registered && !matches!(handshake, LoginHandshake::Submitted) => {
                let _ = socket.send(close(1008, AuthErrorCode::Timeout.as_str())).await;
                break;
            },
            _ = &mut deadline, if channel == Channel::Auth => { cancel_reason = AuthErrorCode::Timeout; let _ = socket.send(close(1008, AuthErrorCode::Timeout.as_str())).await; break; },
            _ = closed.changed() => { let (code, reason) = (*closed.borrow()).unwrap_or((1000, "")); if !reason.is_empty() { cancel_reason = reason.parse().unwrap_or(AuthErrorCode::Canceled); } let _ = socket.send(close(code, reason)).await; break; },
            message = outgoing.recv() => match message { Some(message) => message, None => break },
            incoming = socket.next() => {
                let frame = match incoming {
                    Some(Ok(Message::Binary(frame))) => frame,
                    Some(Ok(Message::Ping(bytes))) => { if socket.send(Message::Pong(bytes)).await.is_err() { break; } continue; },
                    Some(Ok(Message::Text(text))) if channel == Channel::Auth => {
                        if text.len() > 4096 {
                            let _ = socket.send(close(1008, AuthErrorCode::InvalidLoginRequest.as_str())).await;
                            break;
                        }
                        let accepted = (|| -> plain_libs::anyhow::Result<_> {
                            match std::mem::replace(&mut handshake, LoginHandshake::Submitted) {
                                LoginHandshake::AwaitingHello => {
                                    let password_type = plain_rs::features::prefs::security::password_type(&state.prefs)?;
                                    plain_libs::anyhow::ensure!(password_type == PasswordType::None, AuthErrorCode::InvalidLoginRequest);
                                    plain_libs::anyhow::ensure!(enabled(&state), AuthErrorCode::RemoteAccessDisabled);
                                    let request = plain_libs::serde_json::from_str::<confirmation_channel::ClientHello>(&text)?;
                                    let device_id = state.prefs.get_or(
                                        plain_rs::features::prefs::pref_keys::CLIENT_ID,
                                        String::new(),
                                    );
                                    let signing = plain_rs::features::prefs::security::signing_keypair(&state.prefs)?;
                                    let now = plain_libs::chrono::Utc::now().timestamp_millis() as u64;
                                    let (pending, response) = confirmation_channel::ServerHandshake::start(
                                        &params.cid,
                                        &device_id,
                                        &request,
                                        &signing,
                                        now,
                                    )?;
                                    initial_deadline.as_mut().reset(tokio::time::Instant::now() + LOGIN_HANDSHAKE_TIMEOUT);
                                    handshake = LoginHandshake::Ready(pending);
                                    Ok(Some(response))
                                }
                                _ => plain_libs::anyhow::bail!(AuthErrorCode::InvalidLoginRequest),
                            }
                        })();
                        match accepted {
                            Ok(Some(response)) => { if socket.send(Message::Text(plain_libs::serde_json::to_string(&response).unwrap().into())).await.is_err() { break; } }
                            Ok(None) => {}
                            Err(error) => {
                                let failure = login_error(&error);
                                let _ = socket.send(login_failure(&state, &params.cid, &ip, failure)).await;
                                break;
                            }
                        }
                        continue;
                    }
                    Some(Ok(Message::Text(_) | Message::Pong(_))) => continue,
                    _ => break,
                };
                if !enabled(&state) { let _ = socket.send(close(1008, AuthErrorCode::RemoteAccessDisabled.as_str())).await; break; }
                if channel == Channel::Auth {
                    if let Some(request_id) = pending.take() { if let Err(error) = crate::http::auth::ws_login::execute(&state, crate::http::auth::ws_login::Request::Cancel { request_id, reason: AuthErrorCode::Canceled }).await { log::error!("Cannot record login cancellation: {error}"); } }
                    let previous = std::mem::replace(&mut handshake, LoginHandshake::Submitted);
                    let resolved = (|| -> plain_libs::anyhow::Result<_> {
                        use crate::http::auth::ws_login::{LoginChannel, OpaqueChannel};
                        use plain_rs::features::prefs::security;
                        match previous {
                            LoginHandshake::AwaitingHello => {
                                plain_libs::anyhow::ensure!(security::password_type(&state.prefs)? == PasswordType::Fixed, AuthErrorCode::InvalidLoginRequest);
                                let credential = security::password_credential(&state.prefs)?.ok_or_else(|| plain_libs::anyhow::anyhow!(AuthErrorCode::PasswordSetupRequired))?;
                                let signing = security::signing_keypair(&state.prefs)?;
                                let identity = plain_libs::crypto::ed25519_public_from_keypair(&signing).ok_or_else(|| plain_libs::anyhow::anyhow!(AuthFailure::InvalidIdentity))?;
                                let context = plain_libs::auth::context(&params.cid, &identity);
                                let setup = plain_libs::utils::base64::base64_decode_checked(&credential.setup)?;
                                let record = plain_libs::utils::base64::base64_decode_checked(&credential.record)?;
                                let (login, response) = plain_libs::auth::server::start(&setup, &record, &frame, &context, &identity).map_err(|_| plain_libs::anyhow::anyhow!(AuthErrorCode::InvalidPassword))?;
                                initial_deadline.as_mut().reset(tokio::time::Instant::now() + LOGIN_HANDSHAKE_TIMEOUT);
                                handshake = LoginHandshake::Opaque { login, context, credential, created: std::time::Instant::now() };
                                Ok(Err(response))
                            }
                            LoginHandshake::Opaque { login, context, credential, created } => {
                                plain_libs::anyhow::ensure!(security::password_type(&state.prefs)? == PasswordType::Fixed && security::password_credential(&state.prefs)?.as_ref() == Some(&credential), AuthErrorCode::InvalidPassword);
                                let length = plain_libs::auth::server::finalization_len();
                                plain_libs::anyhow::ensure!(frame.len() > length, AuthErrorCode::InvalidPassword);
                                let session = login.finish(&frame[..length]).map_err(|_| plain_libs::anyhow::anyhow!(AuthErrorCode::InvalidPassword))?;
                                let key = plain_libs::auth::api_key(&session, &context);
                                Ok(Ok((LoginChannel::Opaque(OpaqueChannel { key, context, credential, created }), frame[length..].to_vec())))
                            }
                            LoginHandshake::Ready(channel) => Ok(Ok((LoginChannel::Confirmation(channel), frame.to_vec()))),
                            _ => plain_libs::anyhow::bail!(AuthErrorCode::InvalidLoginRequest),
                        }
                    })();
                    let (channel, frame) = match resolved {
                        Ok(Err(response)) => {
                            if socket.send(Message::Binary(response.into())).await.is_err() { break; }
                            continue;
                        }
                        Ok(Ok(ready)) => ready,
                        Err(error) => { let failure = login_error(&error); let _ = socket.send(login_failure(&state, &params.cid, &ip, failure)).await; break; }
                    };
                    let request = crate::http::auth::ws_login::Request::Issue {
                        client_id: params.cid.clone(),
                        client_ip: ip.clone(),
                        frame: plain_libs::utils::base64::base64_encode(&frame),
                        channel,
                    };
                    match crate::http::auth::ws_login::execute(&state, request).await {
                        Ok(result) => {
                            if socket.send(Message::Binary(plain_libs::utils::base64::base64_decode(result["frame"].as_str().unwrap_or_default()).into())).await.is_err() { break; }
                            if result["status"] == "PENDING" {
                                let request_id = result["requestId"].as_str().unwrap().to_owned();
                                pending = Some(request_id.clone());
                                if let Some(c) = state.main_ws.connections.lock().unwrap().get_mut(&id) { c.pending = Some(request_id.clone()); }
                                notify_login_request(&state, &params.cid, &ip, &request_id, &result["request"]);
                            } else {
                                let mut result = result;
                                result["clientIp"] = json!(ip);
                                completed(&state, &result).await;
                            }
                            continue;
                        },
                        Err(error) => {
                            let failure = login_error(&error);
                            let _ = socket.send(close(login_close_code(failure), failure.as_str())).await;
                            break;
                        }
                    }
                }
                let Some(key) = plain_rs::features::services::sessions::local_key(&state, &params.cid)
                    .or_else(|| plain_rs::features::services::sessions::key(&state.db, &params.cid).ok().flatten())
                    else { let _ = socket.send(close(1013, GraphqlErrorCode::InvalidRequest.as_str())).await; break; };
                let path = match channel { Channel::Screen => "/screen", Channel::ImageEditor => "/image_editor", Channel::Auth => unreachable!() };
                if stream.is_none() {
                    let ack = match plain_rs::infrastructure::protocols::websocket::accept_registration(&key, &params.cid, path, &frame) {
                        Some(ack) => ack,
                        None => { let _ = socket.send(close(1008, GraphqlErrorCode::InvalidRequest.as_str())).await; break; }
                    };
                    stream = plain_rs::infrastructure::protocols::websocket::Stream::new(path, &params.cid, &frame, &ack, plain_rs::infrastructure::protocols::websocket::Role::Server);
                    if socket.send(Message::Binary(ack.into())).await.is_err() { break; }
                    continue;
                }
                let Some(plain) = stream.as_mut().and_then(|stream| stream.decode(&frame, &key)) else {
                    let _ = socket.send(close(1008, GraphqlErrorCode::InvalidRequest.as_str())).await;
                    break;
                };
                if !registered {
                    if !plain.is_empty() { let _ = socket.send(close(1008, GraphqlErrorCode::InvalidRequest.as_str())).await; break; }
                    if channel == Channel::Screen {
                        if let Err(error) = plain_rs::features::services::capabilities::require(&state.host, Capability::ScreenMirror).await {
                            log::warn!("Screen mirror connection: {error}");
                            let _ = socket.send(close(1008, AccessErrorCode::UnsupportedCapability.as_str())).await;
                            break;
                        }
                    }
                    registered = true;
                    permit.take();
                    if let Some(c) = state.main_ws.connections.lock().unwrap().get_mut(&id) { c.registered = true; }
                    if channel == Channel::ImageEditor {
                        let Some(bytes) = stream.as_mut().and_then(|stream| stream.encode(&plain_rs::infrastructure::protocols::websocket::encode_raw("IMAGE_EDITOR_READY", b"")?, &key)) else { break; };
                        if socket.send(Message::Binary(bytes.into())).await.is_err() { break; }
                    }
                } else {
                    if channel != Channel::Screen {
                        let _ = socket.send(close(1008, GraphqlErrorCode::InvalidRequest.as_str())).await;
                        break;
                    }
                    if let Err(error) = dispatch_controls(&state, &plain).await {
                        log::warn!("Screen mirror controls: {error}");
                        let _ = socket.send(close(1008, AccessErrorCode::UnsupportedCapability.as_str())).await;
                        break;
                    }
                }
                continue;
            },
            event = channel.recv(&mut receiver), if registered => {
                let event = match event {
                    Ok(event) => event,
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let _ = socket.send(close(1013, SubscriptionErrorCode::SlowClient.as_str())).await;
                        break;
                    }
                    Err(_) => break,
                };
                let Some(event) = channel.public_event(event, &params.cid) else { continue; };
                if !enabled(&state) { break; }
                // Same key the inbound frames used: the shell holds no session.
                let Some(key) = plain_rs::features::services::sessions::local_key(&state, &params.cid)
                    .or_else(|| plain_rs::features::services::sessions::key(&state.db, &params.cid).ok().flatten())
                else { break; };
                let payload = if let Some(payload) = event.binary_payload {
                    payload
                } else {
                    event.payload.into_bytes()
                };
                let Some(bytes) = stream.as_mut().and_then(|stream| stream.encode(&plain_rs::infrastructure::protocols::websocket::encode_raw(event.event_type, &payload)?, &key)) else { break; };
                Message::Binary(bytes.into())
            }
        };
        let closing = matches!(message, Message::Close(_));
        if !matches!(
            tokio::time::timeout(Duration::from_secs(2), socket.send(message)).await,
            Ok(Ok(()))
        ) || closing
        {
            break;
        }
    }
    if let Some(request_id) = pending {
        if let Err(error) = crate::http::auth::ws_login::execute(
            &state,
            crate::http::auth::ws_login::Request::Cancel {
                request_id,
                reason: cancel_reason,
            },
        )
        .await
        {
            log::error!("Cannot record login cancellation: {error}");
        }
    } else if channel == Channel::Auth
        && matches!(
            handshake,
            LoginHandshake::Ready(_) | LoginHandshake::Opaque { .. }
        )
    {
        let client = plain_rs::infrastructure::db::AuditEventClient {
            client_id: params.cid.clone(),
            client_ip: ip.clone(),
            ..Default::default()
        };
        if let Err(error) =
            crate::http::auth::ws_login::record_failure(&state, &client, cancel_reason)
        {
            log::error!("Cannot record incomplete login: {error}");
        }
    }
    remove_connection(&state, &id).await;
    let _ = tokio::time::timeout(Duration::from_secs(1), socket.close(None)).await;
}
fn notify_login_request(
    state: &ServerState,
    client_id: &str,
    client_ip: &str,
    request_id: &str,
    request: &Value,
) {
    let Ok(mut attempts) = state.login_attempts.lock() else {
        log::warn!("Web login state unavailable");
        return;
    };
    if !attempts.contains(request_id) {
        return;
    }
    let mut request = request.clone();
    request["password"] = json!("");
    attempts.notify_host(
        state.host.clone(),
        state.login_attempts.clone(),
        "systemWebLoginRequested",
        json!({"clientId":client_id,"clientIp":client_ip,"requestId":request_id,"request":request}),
    );
}

fn controls(bytes: &[u8]) -> Vec<Value> {
    if bytes.first() == Some(&0x54) {
        let Some(&count) = bytes.get(1) else {
            return vec![];
        };
        if count == 0 || bytes.len() < 4 + usize::from(count) * 8 {
            return vec![];
        }
        bytes[4..4 + usize::from(count)*8].chunks_exact(8).map(|p| json!({
            "action":match p[0] { 0=>"TOUCH_DOWN",1=>"TOUCH_MOVE",_=>"TOUCH_UP" },
            "pointerId":p[1],"x":f32::from(u16::from_le_bytes([p[2],p[3]]))/65535.0,"y":f32::from(u16::from_le_bytes([p[4],p[5]]))/65535.0
        })).collect()
    } else {
        let Ok(value) = plain_libs::serde_json::from_slice::<Value>(bytes) else {
            return vec![];
        };
        if value["type"] != "screenMirrorControl" {
            return vec![];
        }
        let input = value["input"].clone();
        if !matches!(
            input["action"].as_str(),
            Some(
                "TAP"
                    | "LONG_PRESS"
                    | "SWIPE"
                    | "SCROLL"
                    | "BACK"
                    | "HOME"
                    | "RECENTS"
                    | "LOCK_SCREEN"
                    | "KEY"
                    | "TOUCH"
                    | "TOUCH_DOWN"
                    | "TOUCH_MOVE"
                    | "TOUCH_UP"
            )
        ) {
            return vec![];
        }
        vec![input]
    }
}
#[cfg(test)]
#[path = "../../../../tests/plain-server/unit/http/websocket/runtime.rs"]
mod tests;

pub(crate) async fn remove_connection(state: &ServerState, id: &str) {
    let reset_touch = {
        let mut connections = state.main_ws.connections.lock().unwrap();
        let Some(connection) = connections.remove(id) else {
            return;
        };
        connection.channel == Channel::Screen
            && connection.registered
            && !connections
                .values()
                .any(|connection| connection.channel == Channel::Screen && connection.registered)
    };
    if reset_touch {
        match plain_rs::features::services::capabilities::snapshot(&state.host).await {
            Ok(capabilities) if capabilities.contains(&Capability::ScreenMirror) => {
                if let Err(error) = state
                    .host
                    .call("systemScreenMirrorResetTouch", json!({}))
                    .await
                {
                    log::warn!("Screen mirror touch cleanup: {error}");
                }
            }
            Ok(_) => {}
            Err(error) => log::warn!("Screen mirror touch cleanup: {error}"),
        }
    }
}

pub(crate) async fn dispatch_controls(state: &ServerState, payload: &[u8]) -> Result<(), String> {
    let controls = controls(payload);
    if controls.is_empty() {
        return Ok(());
    }
    plain_rs::features::services::capabilities::require(&state.host, Capability::ScreenMirror)
        .await
        .map_err(|error| error.to_string())?;
    if let Err(error) = state
        .host
        .call("systemScreenMirrorControls", json!({"inputs": controls}))
        .await
    {
        log::warn!("Screen mirror controls: {error}");
    }
    Ok(())
}

impl Runtime {
    pub(crate) fn register_native(
        &self,
        id: &str,
        client_id: String,
        channel: Channel,
    ) -> tokio::sync::watch::Receiver<Option<(u16, &'static str)>> {
        let (closing, closed) = tokio::sync::watch::channel(None);
        self.connections.lock().unwrap().insert(
            id.into(),
            Connection {
                channel,
                client_id,
                registered: true,
                native: true,
                outgoing: None,
                pending: None,
                closing,
            },
        );
        closed
    }
}

impl Channel {
    pub(crate) fn subscribe(
        self,
        state: &ServerState,
    ) -> tokio::sync::broadcast::Receiver<WsEvent> {
        match self {
            Self::Screen => state.main_ws.screen_events.subscribe(),
            Self::Auth | Self::ImageEditor => state.events.subscribe(),
        }
    }
    pub(crate) async fn recv(
        self,
        receiver: &mut broadcast::Receiver<WsEvent>,
    ) -> Result<WsEvent, broadcast::error::RecvError> {
        loop {
            match receiver.recv().await {
                // Both native and WebSocket decoders recover a frame gap via IDR.
                Err(broadcast::error::RecvError::Lagged(_)) if self == Self::Screen => {
                    *receiver = receiver.resubscribe();
                }
                event => return event,
            }
        }
    }

    pub(crate) fn public_event(self, event: WsEvent, client_id: &str) -> Option<WsEvent> {
        let allowed = match self {
            Self::Screen => is_screen_event(event.event_type),
            Self::ImageEditor => event.event_type == "IMAGE_EDITOR_UPDATE",
            Self::Auth => false,
        };
        if !allowed || event.target_cid.as_ref().is_some_and(|id| id != client_id) {
            return None;
        }
        event.into_public()
    }
}
