use crate::server::ServerState;
use plain_libs::{
    axum::{
        extract::{ConnectInfo, Query, State},
        http::StatusCode,
        response::{IntoResponse, Response},
    },
    protocols::websocket::WebSocketUpgrade,
};
use serde::Deserialize;
use std::net::SocketAddr;

pub(crate) const PATH: &str = "/hardware";
pub(crate) const MAX_AUDIO_BYTES: usize = 4096;
pub(crate) const SPEAKER_FORMAT: &[u8] = b"pcm-s16le-48000-stereo";
#[cfg(target_os = "android")]
#[path = "hardware_capture.rs"]
mod capture;

pub(crate) fn format(kind: HardwareKind) -> &'static [u8] {
    match kind {
        HardwareKind::Speaker => SPEAKER_FORMAT,
        HardwareKind::Microphone => b"pcm-s16le-48000-mono",
        HardwareKind::Camera => b"jpeg-640x480",
    }
}
pub(crate) fn frame_limit(kind: HardwareKind) -> usize {
    if kind == HardwareKind::Camera {
        1024 * 1024
    } else {
        MAX_AUDIO_BYTES
    }
}
pub(crate) fn valid_capture(kind: HardwareKind, frame: &[u8]) -> bool {
    !frame.is_empty()
        && frame.len() <= frame_limit(kind)
        && match kind {
            HardwareKind::Speaker => false,
            HardwareKind::Microphone => frame.len().is_multiple_of(2),
            HardwareKind::Camera => frame.starts_with(&[255, 216]) && frame.ends_with(&[255, 217]),
        }
}
const PCM_CHANNELS: usize = 2;
const PCM_FRAME_BYTES: usize = PCM_CHANNELS * size_of::<i16>();

pub(crate) fn valid_pcm_packet(bytes: &[u8]) -> bool {
    bytes.len() <= MAX_AUDIO_BYTES && bytes.len().is_multiple_of(PCM_FRAME_BYTES)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Params {
    cid: String,
}

pub(crate) async fn upgrade(
    State(state): State<ServerState>,
    Query(params): Query<Params>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    ws: WebSocketUpgrade,
) -> Response {
    if !plain_rs::features::client_identity::is_valid(&params.cid) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let Some(permit) = state.main_ws.reserve_unauthenticated(remote.ip()) else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    ws.max_message_size(MAX_AUDIO_BYTES + 48)
        .max_frame_size(MAX_AUDIO_BYTES + 48)
        .on_upgrade(move |socket| async move {
            if let Err(error) = run(socket, state, params.cid, permit).await {
                log::debug!("Hardware stream ended: {error}");
            }
        })
        .into_response()
}

use crate::graphql::subscriptions::hardware_sharing::Owner;
use futures_util::{SinkExt, StreamExt};
use plain_libs::anyhow::{Result, anyhow, ensure};
use plain_libs::protocols::websocket::{Message, WebSocket};
use plain_rs::{
    features::services::hardware_sharing::{HardwareKind, Status},
    infrastructure::protocols::websocket::{Role, Stream},
};
use std::time::Duration;

async fn run(
    mut socket: WebSocket,
    state: ServerState,
    client: String,
    permit: super::runtime::UnauthenticatedConnection,
) -> Result<()> {
    let mut stop = state.stop.clone();
    let mut changes = state.hardware_sharing.subscribe();
    let (owner, mut stream, id, kind, mut output) = tokio::select! {
        biased;
        _ = stop.wait_for(|stop| *stop) => return Ok(()),
        result = tokio::time::timeout(Duration::from_secs(8), async {
            let owner = Owner::from_client(&state, client).ok_or_else(|| anyhow!("Hardware access denied"))?;
            let (init, ack) = super::graphql::acknowledge(&mut socket, &owner.id, &owner.key, PATH)
                .await.map_err(plain_libs::anyhow::Error::msg)?;
            let mut stream = Stream::new(PATH, &owner.id, &init, &ack, Role::Server)
                .ok_or_else(|| anyhow!("Invalid hardware binding"))?;
            socket.send(Message::Binary(ack.into())).await?;
            let Some(Ok(Message::Binary(proof))) = socket.next().await else {
                return Err(anyhow!("Hardware confirmation required"));
            };
            let proof = stream.decode(&proof, &owner.key).ok_or_else(|| anyhow!("Invalid hardware confirmation"))?;
            let id = String::from_utf8(proof)?;
            ensure!(id.len() == 36, "Invalid hardware session");
            let (kind, output) = {
                let _pairing = state.pairing_runtime.commit.lock().map_err(|_| anyhow!("Hardware unavailable"))?;
                ensure!(owner.is_current(&state), "Hardware access denied");
                let grant = state.hardware_sharing.snapshot(Some(&owner.id)).into_iter()
                    .find(|grant| grant.id == id && grant.status == Status::Ready)
                    .ok_or_else(|| anyhow!("Hardware session unavailable"))?;
                let output = (grant.kind == HardwareKind::Speaker).then(playback::Output::open).transpose()?;
                state.hardware_sharing.claim(&grant.id, &owner.id).map_err(|_| anyhow!("Hardware session unavailable"))?;
                (grant.kind,output)
            };
            Ok::<_, plain_libs::anyhow::Error>((owner, stream, id, kind, output))
        }) => result??,
    };
    drop(permit);
    let result = async {
        let accepted = stream.encode(format(kind), &owner.key).ok_or_else(|| anyhow!("Hardware acceptance failed"))?;
        tokio::time::timeout(Duration::from_secs(1), socket.send(Message::Binary(accepted.into()))).await??;
        let Some(output) = output.as_mut() else {
            #[cfg(target_os="android")]
            {
                let mut events = changes;
                return tokio::select! {
                    biased;
                    _ = stop.wait_for(|stop| *stop) => Ok(()),
                    _ = async {
                        while let Ok(event) = events.recv().await {
                            if event.id == id && matches!(event.status,Status::Closed(_)) { break; }
                        }
                    } => Ok(()),
                    result = capture::capture(&mut socket, &mut stream, &state, &owner, &id, kind) => result,
                };
            }
            #[cfg(not(target_os="android"))]
            return Err(anyhow!("Capture unavailable"));
        };
        loop {
            tokio::select! {
                biased;
                _ = stop.wait_for(|stop| *stop) => break,
                event = changes.recv() => {
                    match event {
                        Ok(event) if event.id == id && matches!(event.status, Status::Closed(_)) => break,
                        Err(_) => break,
                        _ => {}
                    }
                },
                frame = tokio::time::timeout(Duration::from_secs(15), socket.next()) => match frame? {
                    Some(Ok(Message::Binary(frame))) => {
                        let pcm = stream.decode(&frame, &owner.key).ok_or_else(|| anyhow!("Invalid speaker frame"))?;
                        if !pcm.is_empty() {
                            ensure!(valid_pcm_packet(&pcm), "Invalid speaker frame size");
                            output.enqueue(&pcm);
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => return Err(anyhow!("Unexpected speaker frame")),
                }
            }
        }
        Ok(())
    }.await;
    drop(output);
    state.hardware_sharing.disconnected(&id, &owner.id);
    let _ = tokio::time::timeout(Duration::from_secs(1), socket.send(Message::Close(None))).await;
    result
}

#[cfg(target_os = "android")]
#[path = "hardware_playback.rs"]
mod playback;
#[cfg(not(target_os = "android"))]
mod playback {
    pub(super) struct Output;
    impl Output {
        pub(super) fn open() -> plain_libs::anyhow::Result<Self> {
            plain_libs::anyhow::bail!("Speaker playback unavailable")
        }
        pub(super) fn enqueue(&mut self, _: &[u8]) {}
    }
}

#[cfg(any(target_os = "android", test))]
#[path = "hardware_jitter.rs"]
mod jitter;

#[cfg(test)]
#[path = "../../../../tests/plain-server/unit/http/websocket/hardware.rs"]
mod tests;
