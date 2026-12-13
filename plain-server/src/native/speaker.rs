use crate::{
    http::websocket::hardware::{MAX_AUDIO_BYTES, PATH, SPEAKER_FORMAT, valid_pcm_packet},
    server::ServerState,
};
use futures_util::StreamExt;
use plain_libs::{
    anyhow::{Result, anyhow, ensure},
    tokio_tungstenite::tungstenite::Message,
};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

pub struct NativeSpeaker {
    state: ServerState,
}

impl NativeSpeaker {
    pub(crate) fn new(state: ServerState) -> Self {
        Self { state }
    }

    pub async fn stream(
        self,
        peer: &str,
        session: &str,
        mut pcm: mpsc::Receiver<Vec<u8>>,
        connected: oneshot::Sender<()>,
    ) -> Result<()> {
        ensure!(session.len() == 36, "Invalid speaker session");
        let mut stop = self.state.stop.clone();
        let mut changed = self.state.db.peer_changes();
        let (route, mut socket, mut stream) = tokio::select! {
            biased;
            _ = stop.wait_for(|stop| *stop) => return Err(anyhow!("Server stopped")),
            result = tokio::time::timeout(Duration::from_secs(8), async {
                let route = self.state.managed_resources.route(&self.state, peer).await?;
                let (mut socket, mut stream) = super::sockets::connect_peer(&self.state, &route, PATH, MAX_AUDIO_BYTES + 48, session.as_bytes()).await?;
                let Some(Ok(Message::Binary(accepted))) = socket.next().await else {
                    return Err(anyhow!("Device did not accept speaker audio"));
                };
                ensure!(stream.decode(&accepted, &route.key).is_some_and(|bytes| bytes == SPEAKER_FORMAT), "Speaker audio format mismatch; update both devices");
                route.check_current(&self.state)?;
                Ok::<_, plain_libs::anyhow::Error>((route, socket, stream))
            }) => result??,
        };
        connected.send(()).map_err(|_| anyhow!("Speaker stopped"))?;
        let mut keepalive = tokio::time::interval(Duration::from_secs(5));
        loop {
            let bytes = tokio::select! {
                biased;
                _ = stop.wait_for(|stop| *stop) => break,
                _ = changed.changed() => {
                    route.check_current(&self.state)?;
                    continue;
                }
                incoming = socket.next() => {
                    if matches!(incoming, Some(Ok(Message::Close(_))) | None) { break; }
                    return Err(anyhow!("Unexpected speaker data"));
                }
                frame = pcm.recv() => {
                    let Some(frame) = frame else { break; };
                    ensure!(valid_pcm_packet(&frame), "Invalid speaker frame size");
                    frame
                }
                _ = keepalive.tick() => Vec::new(),
            };
            super::sockets::send_peer(&route, &mut socket, &mut stream, &bytes).await?;
        }
        Ok(())
    }
}
