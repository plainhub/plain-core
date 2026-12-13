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
    if !cfg!(target_os = "android") {
        return StatusCode::NOT_FOUND.into_response();
    }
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
                log::debug!("Speaker stream ended: {error}");
            }
        })
        .into_response()
}

use crate::graphql::subscriptions::hardware_sharing::Owner;
use futures_util::{SinkExt, StreamExt};
use plain_libs::anyhow::{Result, anyhow, ensure};
use plain_libs::protocols::websocket::{Message, WebSocket};
use plain_rs::{
    features::services::hardware_sharing::Status,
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
    let (owner, mut stream, id, mut output) = tokio::select! {
        biased;
        _ = stop.wait_for(|stop| *stop) => return Ok(()),
        result = tokio::time::timeout(Duration::from_secs(8), async {
            let owner = Owner::from_client(&state, client).ok_or_else(|| anyhow!("Speaker access denied"))?;
            let (init, ack) = super::graphql::acknowledge(&mut socket, &owner.id, &owner.key, PATH)
                .await.map_err(plain_libs::anyhow::Error::msg)?;
            let mut stream = Stream::new(PATH, &owner.id, &init, &ack, Role::Server)
                .ok_or_else(|| anyhow!("Invalid speaker binding"))?;
            socket.send(Message::Binary(ack.into())).await?;
            let Some(Ok(Message::Binary(proof))) = socket.next().await else {
                return Err(anyhow!("Speaker confirmation required"));
            };
            let proof = stream.decode(&proof, &owner.key).ok_or_else(|| anyhow!("Invalid speaker confirmation"))?;
            let id = String::from_utf8(proof)?;
            ensure!(id.len() == 36, "Invalid speaker session");
            let output = {
                let _pairing = state.pairing_runtime.commit.lock().map_err(|_| anyhow!("Speaker unavailable"))?;
                ensure!(owner.is_current(&state), "Speaker access denied");
                let grant = state.hardware_sharing.snapshot(Some(&owner.id))
                    .filter(|grant| grant.id == id && grant.status == Status::Ready)
                    .ok_or_else(|| anyhow!("Speaker session unavailable"))?;
                let output = playback::Output::open()?;
                state.hardware_sharing.claim(&grant.id, &owner.id).map_err(|_| anyhow!("Speaker session unavailable"))?;
                output
            };
            Ok::<_, plain_libs::anyhow::Error>((owner, stream, id, output))
        }) => result??,
    };
    drop(permit);
    let result = async {
        let accepted = stream.encode(SPEAKER_FORMAT, &owner.key).ok_or_else(|| anyhow!("Speaker acceptance failed"))?;
        tokio::time::timeout(Duration::from_secs(1), socket.send(Message::Binary(accepted.into()))).await??;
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
mod pcm_tests {
    use super::*;

    #[test]
    fn stereo_packets_require_whole_frames_and_respect_the_limit() {
        assert!(valid_pcm_packet(&[])); // keepalive
        assert!(valid_pcm_packet(&[0; 4]));
        assert!(valid_pcm_packet(&[0; MAX_AUDIO_BYTES]));
        assert!(!valid_pcm_packet(&[0; 2]));
        assert!(!valid_pcm_packet(&[0; MAX_AUDIO_BYTES + 4]));
    }
}
