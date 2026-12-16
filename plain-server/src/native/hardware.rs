use super::sockets::PeerSocket;
use crate::{
    http::websocket::hardware::{
        CAMERA_CODEC_HEADER, CAMERA_CODECS, CAMERA_DUAL, PATH, format, frame_limit, valid_capture,
        valid_pcm_packet,
    },
    server::ServerState,
};
use futures_util::StreamExt;
use plain_libs::{
    anyhow::{Result, anyhow, ensure},
    tokio_tungstenite::tungstenite::Message,
};
use plain_rs::features::services::hardware_sharing::HardwareType;
use plain_rs::features::services::peers::managed_resources::PeerRoute;
use plain_rs::infrastructure::protocols::websocket::Stream;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

pub enum CaptureFrame<'a> {
    Pcm(Vec<u8>),
    Video {
        hevc: bool,
        data: &'a [u8],
        key: bool,
        turns: u8,
    },
}

pub struct NativeHardware {
    state: ServerState,
}

impl NativeHardware {
    pub(crate) fn new(state: ServerState) -> Self {
        Self { state }
    }

    async fn connect(
        &self,
        peer: &str,
        session: &str,
        kind: HardwareType,
        allow_hevc: bool,
    ) -> Result<(std::sync::Arc<PeerRoute>, PeerSocket, Stream, bool)> {
        ensure!(session.len() == 36, "Invalid hardware session");
        let mut stop = self.state.stop.clone();
        tokio::select! {
            biased;
            _ = stop.wait_for(|stop| *stop) => Err(anyhow!("Server stopped")),
            result = tokio::time::timeout(Duration::from_secs(8), async {
                let route = self.state.managed_resources.route(&self.state, peer).await?;
                let offer = (allow_hevc && kind == HardwareType::Camera).then_some((CAMERA_CODEC_HEADER, CAMERA_CODECS));
                let (mut socket, mut stream) = super::sockets::connect_peer(&self.state, &route, PATH, frame_limit(kind) + 48, session.as_bytes(), offer).await?;
                let Some(Ok(Message::Binary(accepted))) = socket.next().await else {
                    return Err(anyhow!("Device rejected the hardware session"));
                };
                let accepted = stream.decode(&accepted, &route.key).ok_or_else(|| anyhow!("Invalid hardware acceptance"))?;
                let hevc = offer.is_some() && accepted == CAMERA_DUAL;
                ensure!(hevc || accepted == format(kind), "Hardware format mismatch");
                route.check_current(&self.state)?;
                Ok((route, socket, stream, hevc))
            }) => result?,
        }
    }

    pub async fn stream(
        self,
        peer: &str,
        session: &str,
        mut pcm: mpsc::Receiver<Vec<u8>>,
        connected: oneshot::Sender<()>,
    ) -> Result<()> {
        let mut stop = self.state.stop.clone();
        let mut changed = self.state.db.peer_changes();
        let (route, mut socket, mut stream, _) = self
            .connect(peer, session, HardwareType::Speaker, false)
            .await?;
        connected.send(()).map_err(|_| anyhow!("Speaker stopped"))?;
        let mut keepalive = tokio::time::interval(Duration::from_secs(5));
        loop {
            let bytes = tokio::select! {
                biased;
                _ = async { let _ = stop.wait_for(|stop| *stop).await; } => break,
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

    #[cfg(feature = "media")]
    pub async fn receive(
        self,
        peer: &str,
        session: &str,
        kind: HardwareType,
        mut write: impl FnMut(Vec<u8>) -> Result<(), String>,
        connected: oneshot::Sender<()>,
    ) -> Result<()> {
        let mut camera = plain_libs::media::camera::CameraDecoder::default();
        self.receive_encoded(
            peer,
            session,
            kind,
            false,
            |frame| {
                write(match frame {
                    CaptureFrame::Pcm(samples) => samples,
                    CaptureFrame::Video {
                        data, key, turns, ..
                    } => camera.decode(data, key, turns)?,
                })
            },
            connected,
        )
        .await
    }

    pub async fn receive_encoded(
        self,
        peer: &str,
        session: &str,
        kind: HardwareType,
        allow_hevc: bool,
        write: impl FnMut(CaptureFrame<'_>) -> Result<(), String>,
        connected: oneshot::Sender<()>,
    ) -> Result<()> {
        self.receive_frames(
            peer,
            session,
            kind,
            allow_hevc,
            DecodedHeader(write),
            Some(connected),
        )
        .await
    }

    /// Stream length-prefixed AVC access units to a native decoder. Each big-endian
    /// payload length is followed by one clockwise quarter-turn byte and the NALs.
    /// Closing the consumer cancels the handshake or an in-flight frame immediately.
    pub async fn receive_video_to(
        self,
        peer: &str,
        session: &str,
        output: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    ) -> Result<()> {
        use tokio::io::AsyncReadExt;
        let (mut reader, writer) = tokio::io::split(output);
        let stream = self.receive_frames(
            peer,
            session,
            HardwareType::Camera,
            false,
            DecodedHeader(VideoOutput(writer)),
            None,
        );
        tokio::select! {
            _ = reader.read_u8() => Ok(()),
            result = stream => result,
        }
    }

    pub(super) async fn camera_packets(
        self,
        peer: &str,
        session: &str,
        publish: impl FnMut(Vec<u8>) -> Result<()>,
    ) -> Result<()> {
        self.receive_frames(peer, session, HardwareType::Camera, false, publish, None)
            .await
    }

    async fn receive_frames(
        self,
        peer: &str,
        session: &str,
        kind: HardwareType,
        allow_hevc: bool,
        mut output: impl PacketOutput,
        mut connected: Option<oneshot::Sender<()>>,
    ) -> Result<()> {
        ensure!(kind != HardwareType::Speaker, "Invalid capture session");
        let mut stop = self.state.stop.clone();
        let mut changed = self.state.db.peer_changes();
        let (route, mut socket, mut stream, hevc) =
            self.connect(peer, session, kind, allow_hevc).await?;
        let mut heartbeat = tokio::time::interval(Duration::from_secs(5));
        let mut deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        let mut pending = CaptureQueue::default();
        loop {
            tokio::select! {
                biased;
                _ = async { let _ = stop.wait_for(|stop| *stop).await; } => break,
                _ = changed.changed() => route.check_current(&self.state)?,
                _ = tokio::time::sleep_until(deadline) => return Err(anyhow!("Capture timed out")),
                _ = heartbeat.tick() => super::sockets::send_peer(&route,&mut socket,&mut stream,&[]).await?,
                // Prefer already-readable camera packets over decoding stale pictures.
                // Never wait for another packet when a picture is ready.
                incoming = socket.next(), if pending.can_read(kind) => {
                    let Some(Ok(Message::Binary(packet))) = incoming else { return Err(anyhow!("Device stopped capture")) };
                    let frame = stream.decode(&packet,&route.key).ok_or_else(||anyhow!("Invalid capture packet"))?;
                    ensure!(valid_capture(kind,&frame,hevc),"Invalid capture frame");
                    pending.push(kind, frame);
                    deadline = tokio::time::Instant::now()+Duration::from_secs(10);
                }
                _ = std::future::ready(()), if !pending.frames.is_empty() => {
                    let frame = pending.pop();
                    output.packet(kind, frame).await?;
                    if let Some(reply) = connected.take() {reply.send(()).map_err(|_|anyhow!("Capture canceled"))?;}
                    deadline = tokio::time::Instant::now()+Duration::from_secs(10);
                }
            }
        }
        Ok(())
    }
}

// Look ahead through at most two 30 fps keyframe intervals. Authenticate every
// packet in order, discarding dependent pictures only at a new random access point.
#[derive(Default)]
struct CaptureQueue {
    frames: std::collections::VecDeque<Vec<u8>>,
    bytes: usize,
    reads_since_output: usize,
}

impl CaptureQueue {
    fn can_read(&self, kind: HardwareType) -> bool {
        self.frames.is_empty()
            || (kind == HardwareType::Camera
                && self.reads_since_output < 120
                && self.frames.len() < 120
                && self.bytes < 3 * 1024 * 1024)
    }

    fn push(&mut self, kind: HardwareType, frame: Vec<u8>) {
        if kind == HardwareType::Camera
            && frame[1] & crate::http::websocket::hardware::VIDEO_KEY != 0
        {
            self.frames.clear();
            self.bytes = 0;
        }
        self.reads_since_output += 1;
        self.bytes += frame.len();
        self.frames.push_back(frame);
    }

    fn pop(&mut self) -> Vec<u8> {
        let frame = self.frames.pop_front().unwrap();
        self.reads_since_output = 0;
        self.bytes -= frame.len();
        frame
    }
}

// The native display and browser relay consume intact video packets, including
// timestamps, sequence numbers and orientation. Device drivers use parsed frames.
trait PacketOutput {
    async fn packet(&mut self, kind: HardwareType, frame: Vec<u8>) -> Result<()>;
}

impl<F: FnMut(Vec<u8>) -> Result<()>> PacketOutput for F {
    async fn packet(&mut self, _: HardwareType, frame: Vec<u8>) -> Result<()> {
        self(frame)
    }
}

struct DecodedHeader<T>(T);

impl<T: CaptureOutput> PacketOutput for DecodedHeader<T> {
    async fn packet(&mut self, kind: HardwareType, frame: Vec<u8>) -> Result<()> {
        use crate::http::websocket::hardware::{VIDEO_HEADER, VIDEO_HEVC, VIDEO_KEY, video_turns};
        let frame = if kind == HardwareType::Camera {
            let flags = frame[1];
            CaptureFrame::Video {
                hevc: flags & VIDEO_HEVC != 0,
                data: &frame[VIDEO_HEADER..],
                key: flags & VIDEO_KEY != 0,
                turns: video_turns(flags),
            }
        } else {
            CaptureFrame::Pcm(frame)
        };
        self.0.write(frame).await
    }
}

trait CaptureOutput {
    async fn write(&mut self, frame: CaptureFrame<'_>) -> Result<()>;
}

impl<F: FnMut(CaptureFrame<'_>) -> Result<(), String>> CaptureOutput for F {
    async fn write(&mut self, frame: CaptureFrame<'_>) -> Result<()> {
        self(frame).map_err(plain_libs::anyhow::Error::msg)
    }
}

struct VideoOutput<W>(W);

impl<W: tokio::io::AsyncWrite + Unpin> CaptureOutput for VideoOutput<W> {
    async fn write(&mut self, frame: CaptureFrame<'_>) -> Result<()> {
        let writer = &mut self.0;
        use tokio::io::AsyncWriteExt;
        let CaptureFrame::Video {
            data,
            turns,
            hevc: false,
            ..
        } = frame
        else {
            return Err(anyhow!("Expected AVC video"));
        };
        tokio::time::timeout(Duration::from_secs(2), async {
            writer.write_u32(data.len().try_into()?).await?;
            writer.write_u8(turns).await?;
            writer.write_all(data).await?;
            Ok::<_, plain_libs::anyhow::Error>(())
        })
        .await?
    }
}

#[cfg(test)]
#[path = "../../../tests/plain-server/unit/native/hardware.rs"]
mod tests;
