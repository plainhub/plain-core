use super::*;
use tokio::io::AsyncReadExt;

pub(super) async fn capture(
    socket: &mut WebSocket,
    stream: &mut Stream,
    state: &ServerState,
    owner: &Owner,
    id: &str,
    kind: HardwareKind,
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
                plain_libs::serde_json::json!({"kind":kind,"path":path}),
            )
            .await
            .map_err(plain_libs::anyhow::Error::msg)?;
        Ok::<_, plain_libs::anyhow::Error>(listener.accept().await?.0)
    };
    let input = tokio::time::timeout(Duration::from_secs(6), result).await;
    drop(listener);
    drop(cleanup);
    let mut input = input??;
    let mut deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let read = async {
            let size = input.read_u32().await? as usize;
            ensure!(
                (1..=frame_limit(kind)).contains(&size),
                "Invalid capture size"
            );
            let mut bytes = vec![0; size];
            input.read_exact(&mut bytes).await?;
            ensure!(valid_capture(kind, &bytes), "Invalid capture frame");
            Ok::<_, plain_libs::anyhow::Error>(bytes)
        };
        tokio::pin!(read);
        let frame = loop {
            tokio::select! {
                biased;
                _ = tokio::time::sleep_until(deadline) => return Err(anyhow!("Capture peer timed out")),
                incoming = socket.next() => {
                    let Some(Ok(Message::Binary(packet))) = incoming else {return Ok(())};
                    ensure!(stream.decode(&packet,&owner.key).is_some_and(|v| v.is_empty()), "Invalid capture heartbeat");
                    deadline = tokio::time::Instant::now() + Duration::from_secs(15);
                }
                bytes = &mut read => break bytes?,
            }
        };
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
