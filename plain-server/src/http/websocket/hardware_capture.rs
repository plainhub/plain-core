use super::*;
use crate::server::ServerState;
use plain_rs::features::services::hardware_sharing::{CameraFacing, CameraRequest, Session};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const FRONT: u8 = 1;
const BACK: u8 = 2;

fn direction(facing: CameraFacing) -> u8 {
    match facing {
        CameraFacing::Front => FRONT,
        CameraFacing::Back => BACK,
    }
}

pub(super) async fn capture(
    socket: &mut WebSocket,
    stream: &mut Stream,
    state: &ServerState,
    owner: &Owner,
    id: &str,
    kind: HardwareType,
    hevc: bool,
) -> Result<()> {
    let path = state.cache.root().join(id);
    let listener = tokio::net::UnixListener::bind(&path)?;
    struct SocketPath(std::path::PathBuf);
    impl Drop for SocketPath {
        fn drop(&mut self) {
            if let Err(error) = std::fs::remove_file(&self.0) {
                log::warn!("Capture socket cleanup failed: {error}");
            }
        }
    }
    let cleanup = SocketPath(path.clone());
    let result = async {
        state
            .host
            .call(
                "systemHardwareCapture",
                plain_libs::serde_json::json!({"kind":kind,"path":path,"hevc":hevc}),
            )
            .await
            .map_err(plain_libs::anyhow::Error::msg)?;
        Ok::<_, plain_libs::anyhow::Error>(listener.accept().await?.0)
    };
    let input = tokio::time::timeout(Duration::from_secs(6), result).await;
    drop(listener);
    drop(cleanup);
    let mut input = input??;
    let mut camera = if kind == HardwareType::Camera {
        let mask = tokio::time::timeout(Duration::from_secs(4), input.read_u8()).await??;
        let facings: Vec<_> = [CameraFacing::Back, CameraFacing::Front]
            .into_iter()
            .filter(|&f| mask & direction(f) != 0)
            .collect();
        let facing = *facings
            .first()
            .ok_or_else(|| anyhow!("No compatible camera"))?;
        let requests = state
            .hardware_sharing
            .attach_camera(id, &owner.id, facings)
            .map_err(|_| anyhow!("Camera session ended"))?;
        input.write_u8(direction(facing)).await?;
        Some((requests, facing))
    } else {
        None
    };
    let mut confirmed: Option<Session> = None;
    let mut pending: Option<CameraRequest> = None;
    let (mut input, mut control) = input.into_split();
    let mut deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let read = async {
            let facing = if kind == HardwareType::Camera {
                input.read_u8().await?
            } else {
                0
            };
            let size = input.read_u32().await? as usize;
            ensure!(
                (1..=frame_limit(kind)).contains(&size),
                "Invalid capture size"
            );
            let mut bytes = vec![0; size];
            input.read_exact(&mut bytes).await?;
            ensure!(valid_capture(kind, &bytes, hevc), "Invalid capture frame");
            Ok::<_, plain_libs::anyhow::Error>((facing, bytes))
        };
        tokio::pin!(read);
        let (facing, frame) = loop {
            tokio::select! {
                biased;
                _ = tokio::time::sleep_until(deadline) => return Err(anyhow!("Capture peer timed out")),
                request = async { camera.as_mut().unwrap().0.recv().await }, if camera.is_some() && pending.is_none() => {
                    let Some(request) = request else { return Ok(()) };
                    if request.reply.is_closed() { continue; }
                    let (_, target) = camera.as_mut().unwrap();
                    if request.facing == *target {
                        let _ = request.reply.send(confirmed.as_ref().unwrap().clone());
                    } else {
                        control.write_u8(direction(request.facing)).await?;
                        *target = request.facing;
                        pending = Some(request);
                    }
                }
                incoming = socket.next() => {
                    let Some(Ok(Message::Binary(packet))) = incoming else {return Ok(())};
                    ensure!(stream.decode(&packet,&owner.key).is_some_and(|v| v.is_empty()), "Invalid capture heartbeat");
                    deadline = tokio::time::Instant::now() + Duration::from_secs(15);
                }
                bytes = &mut read => break bytes?,
            }
        };
        if let Some((_, target)) = &camera {
            if facing != direction(*target) {
                continue;
            }
            if confirmed.is_none() || pending.is_some() {
                ensure!(
                    frame[1] & VIDEO_KEY != 0,
                    "Missing initial camera key frame"
                );
                let session = state
                    .hardware_sharing
                    .camera_frame(id, &owner.id, *target)
                    .map_err(|_| anyhow!("Camera session ended"))?;
                if let Some(request) = pending.take() {
                    let _ = request.reply.send(session.clone());
                }
                confirmed = Some(session);
            }
        }
        let encrypted = stream
            .encode(&frame, &owner.key)
            .ok_or_else(|| anyhow!("Capture encryption failed"))?;
        tokio::time::timeout(
            Duration::from_secs(2),
            socket.send(Message::Binary(encrypted.into())),
        )
        .await??;
    }
}
