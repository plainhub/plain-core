use super::PublicState;
use plain_libs::{
    axum::{
        extract::{ConnectInfo, Query, State},
        http::{HeaderMap, StatusCode},
        response::{IntoResponse, Response},
    },
    protocols::websocket::WebSocketUpgrade,
};
use serde::Deserialize;
use std::net::SocketAddr;

pub(crate) const PATH: &str = "/hardware";
pub(crate) const MAX_AUDIO_BYTES: usize = 4096;
pub(crate) const SPEAKER_FORMAT: &[u8] = b"pcm-s16le-48000-stereo";
#[cfg(any(target_os = "android", target_os = "ios"))]
#[path = "hardware_capture.rs"]
mod capture;

pub(crate) fn format(kind: HardwareType) -> &'static [u8] {
    match kind {
        HardwareType::Speaker => SPEAKER_FORMAT,
        HardwareType::Microphone => b"pcm-s16le-48000-mono",
        HardwareType::Camera => b"h264-1280x720-30",
    }
}
pub(crate) fn frame_limit(kind: HardwareType) -> usize {
    if kind == HardwareType::Camera {
        1024 * 1024
    } else {
        MAX_AUDIO_BYTES
    }
}
pub(crate) const VIDEO_HEADER: usize = 14;
pub(crate) const CAMERA_CODEC_HEADER: &str = "plain-camera-codecs";
pub(crate) const CAMERA_CODECS: &str = "h265,h264";
pub(crate) const CAMERA_DUAL: &[u8] = b"h265+h264-1280x720-30";
pub(crate) const VIDEO_HEVC: u8 = 1 << 5;
pub(crate) const VIDEO_KEY: u8 = 1;
const ROTATION_SHIFT: u8 = 3;

pub(crate) fn video_turns(flags: u8) -> u8 {
    (flags >> ROTATION_SHIFT) & 3
}

pub(crate) fn valid_capture(kind: HardwareType, frame: &[u8], allow_hevc: bool) -> bool {
    !frame.is_empty()
        && frame.len() <= frame_limit(kind)
        && match kind {
            HardwareType::Speaker => false,
            HardwareType::Microphone => frame.len().is_multiple_of(2),
            HardwareType::Camera => {
                let Some((header, data)) = frame.split_at_checked(VIDEO_HEADER) else {
                    return false;
                };
                header[0] == 0x56
                    && header[1] & !(VIDEO_KEY | VIDEO_HEVC | (3 << ROTATION_SHIFT)) == 0
                    && (allow_hevc || header[1] & VIDEO_HEVC == 0)
                    && matches!(data, [0, 0, 1, _, ..] | [0, 0, 0, 1, _, ..])
            }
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
    State(public): State<PublicState>,
    Query(params): Query<Params>,
    ConnectInfo(remote): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if !plain_rs::features::client_identity::is_valid(&params.cid) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let Some(permit) = public.state.main_ws.reserve_unauthenticated(remote.ip()) else {
        return StatusCode::TOO_MANY_REQUESTS.into_response();
    };
    let offer = headers
        .get(CAMERA_CODEC_HEADER)
        .is_some_and(|v| v == CAMERA_CODECS);
    ws.max_message_size(MAX_AUDIO_BYTES + 48)
        .max_frame_size(MAX_AUDIO_BYTES + 48)
        .on_upgrade(move |socket| async move {
            if let Err(error) = run(socket, public, params.cid, permit, offer).await {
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
    features::services::hardware_sharing::{HardwareType, Status},
    infrastructure::protocols::websocket::{Role, Stream},
};
use std::time::Duration;

async fn run(
    mut socket: WebSocket,
    public: PublicState,
    client: String,
    permit: super::runtime::UnauthenticatedConnection,
    offer: bool,
) -> Result<()> {
    let PublicState {
        state,
        stop: mut public_stop,
    } = public;
    let mut core_stop = state.stop.clone();
    let stopped = async {
        tokio::select! {
            _ = core_stop.wait_for(|stop| *stop) => (),
            _ = public_stop.wait_for(|stop| *stop) => (),
        }
    };
    tokio::pin!(stopped);
    let mut changes = state.hardware_sharing.subscribe();
    let (owner, mut stream, id, kind, mut output) = tokio::select! {
        biased;
        _ = &mut stopped => return Ok(()),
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
                let output = (grant.kind == HardwareType::Speaker).then(playback::Output::open).transpose()?;
                state.hardware_sharing.claim(&grant.id, &owner.id).map_err(|_| anyhow!("Hardware session unavailable"))?;
                (grant.kind,output)
            };
            Ok::<_, plain_libs::anyhow::Error>((owner, stream, id, kind, output))
        }) => result??,
    };
    drop(permit);
    let transfer = async {
        let hevc = offer && kind == HardwareType::Camera;
        let accepted = stream
            .encode(if hevc { CAMERA_DUAL } else { format(kind) }, &owner.key)
            .ok_or_else(|| anyhow!("Hardware acceptance failed"))?;
        tokio::time::timeout(
            Duration::from_secs(1),
            socket.send(Message::Binary(accepted.into())),
        )
        .await??;
        let Some(output) = output.as_mut() else {
            #[cfg(any(target_os = "android", target_os = "ios"))]
            {
                let mut events = changes;
                return tokio::select! {
                    biased;
                    _ = async {
                        while let Ok(event) = events.recv().await {
                            if event.id == id && matches!(event.status,Status::Closed(_)) { break; }
                        }
                    } => Ok(()),
                    result = capture::capture(&mut socket, &mut stream, &state, &owner, &id, kind, hevc) => result,
                };
            }
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            return Err(anyhow!("Capture unavailable"));
        };
        loop {
            tokio::select! {
                biased;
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
    };
    let result = tokio::select! {
        biased;
        _ = stopped => Ok(()),
        result = transfer => result,
    };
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
            #[cfg(test)]
            return Ok(Self);
            #[cfg(not(test))]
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
