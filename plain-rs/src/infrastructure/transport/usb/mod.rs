mod frame;
mod routes;
mod stream;

use self::{
    frame::{ABORT, CHUNK, CREDIT, DATA, FIN, Frame, HELLO, HELLO_ACK, OPEN, invalid, valid_id},
    stream::{Channel, Event},
};
pub use self::{
    routes::{Route, Routes, UsbError},
    stream::UsbStream,
};
use std::{collections::HashMap, io};
use tokio::{
    io::{AsyncRead, AsyncWrite, AsyncWriteExt},
    sync::{mpsc, oneshot},
};

const MAX_STREAMS: usize = 32;
const WINDOW: u32 = 128 * 1024;
const QUANTUM: u32 = 32 * 1024;
type Open = oneshot::Sender<io::Result<UsbStream>>;

pub fn address(client_id: &str) -> Option<std::net::IpAddr> {
    let mut bytes = *crate::features::client_identity::parse(client_id)?.as_bytes();
    bytes[0] = 0xfd;
    Some(std::net::Ipv6Addr::from(bytes).into())
}

pub async fn handshake(
    reader: &mut (impl AsyncRead + Unpin),
    writer: &mut (impl AsyncWrite + Unpin),
    local_id: &str,
    host: bool,
) -> io::Result<String> {
    if !valid_id(local_id) {
        return Err(invalid());
    }
    if host {
        Frame::write_identity(writer, HELLO, local_id.to_owned()).await?;
    }
    let mut queued = 0;
    let peer_id = loop {
        let frame = Frame::read(reader).await?.ok_or_else(invalid)?;
        if !host || frame.id == 0 {
            break frame.identity(if host { HELLO_ACK } else { HELLO })?;
        }
        queued += 14 + frame.payload.len();
        if queued > 128 * 1024 {
            return Err(invalid());
        }
    };
    if peer_id == local_id {
        return Err(invalid());
    }
    if !host {
        acknowledge(writer, local_id, &peer_id).await?;
    }
    Ok(peer_id)
}

pub async fn acknowledge(
    writer: &mut (impl AsyncWrite + Unpin),
    local_id: &str,
    peer_id: &str,
) -> io::Result<()> {
    if peer_id == local_id {
        return Err(invalid());
    }
    Frame::write_identity(writer, HELLO_ACK, local_id.to_owned()).await
}

pub struct Link {
    local_odd: bool,
    next_local: Option<u32>,
    next_remote: Option<u32>,
    channels: HashMap<u32, Channel>,
    events: mpsc::Sender<Event>,
    pending: mpsc::Receiver<Event>,
    requests: mpsc::Receiver<Open>,
    incoming: mpsc::Sender<UsbStream>,
}

impl Link {
    pub fn new(local: &str, peer: &str) -> (Self, Route, mpsc::Receiver<UsbStream>) {
        let local_odd = local < peer;
        let (events, pending) =
            mpsc::channel(2 * MAX_STREAMS * (WINDOW as usize / QUANTUM as usize + 4));
        let (open, requests) = mpsc::channel(MAX_STREAMS);
        let (incoming, streams) = mpsc::channel(MAX_STREAMS);
        (
            Self {
                local_odd,
                next_local: Some(if local_odd { 1 } else { 2 }),
                next_remote: Some(if local_odd { 2 } else { 1 }),
                channels: HashMap::new(),
                events,
                pending,
                requests,
                incoming,
            },
            Route::new(open),
            streams,
        )
    }

    pub async fn run(
        mut self,
        mut reader: impl AsyncRead + Unpin,
        mut writer: impl AsyncWrite + Unpin,
        peripheral: bool,
    ) -> io::Result<Option<String>> {
        let (frames, mut inbound) = mpsc::channel(4);
        tokio::select! {
            result = async {
                while let Some(frame) = Frame::read(&mut reader).await? {
                    if frames.send(frame).await.is_err() {
                        break;
                    }
                }
                Ok(None)
            } => result,
            result = async {
                loop {
                    tokio::select! {
                        biased;
                        Some(frame) = inbound.recv() => {
                            if peripheral && frame.kind == HELLO {
                                return Ok(Some(frame.identity(HELLO)?));
                            }
                            self.receive(frame, &mut writer).await?;
                        },
                        Some(event) = self.pending.recv() => self.event(event, &mut writer).await?,
                        Some(open) = self.requests.recv() => self.open(open, &mut writer).await?,
                    }
                }
            } => result,
        }
    }

    fn local(&self, id: u32) -> bool {
        id % 2 == u32::from(self.local_odd)
    }

    fn at_capacity(&self, local: bool) -> bool {
        self.channels
            .keys()
            .filter(|&&id| self.local(id) == local)
            .count()
            >= MAX_STREAMS
    }

    async fn open(&mut self, open: Open, writer: &mut (impl AsyncWrite + Unpin)) -> io::Result<()> {
        if open.is_closed() {
            return Ok(());
        }
        if self.at_capacity(true) {
            let _ = open.send(Err(io::Error::other("USB stream limit reached")));
            return Ok(());
        }
        let Some(id) = self.next_local else {
            return Err(invalid());
        };
        self.next_local = id.checked_add(2);
        let (channel, stream) = Channel::new(id, self.events.clone());
        self.channels.insert(id, channel);
        Frame::write(writer, OPEN, id, &[]).await?;
        if open.send(Ok(stream)).is_err() {
            self.abort(id, writer).await?;
        }
        Ok(())
    }

    fn abort_channel(&mut self, id: u32) {
        if let Some(channel) = self.channels.remove(&id) {
            channel.abort();
        }
    }

    async fn abort(&mut self, id: u32, writer: &mut (impl AsyncWrite + Unpin)) -> io::Result<()> {
        self.abort_channel(id);
        Frame::write(writer, ABORT, id, &[]).await
    }

    async fn receive(
        &mut self,
        frame: Frame,
        writer: &mut (impl AsyncWrite + Unpin),
    ) -> io::Result<()> {
        let Frame { kind, id, payload } = frame;
        if id == 0 {
            return Err(invalid());
        }
        if kind == OPEN {
            if self.next_remote != Some(id) {
                return Err(invalid());
            }
            self.next_remote = id.checked_add(2);
            if self.at_capacity(false) {
                return self.abort(id, writer).await;
            }
            let (channel, stream) = Channel::new(id, self.events.clone());
            self.channels.insert(id, channel);
            if self.incoming.try_send(stream).is_err() {
                return self.abort(id, writer).await;
            }
            return Ok(());
        }
        let next = if self.local(id) {
            self.next_local
        } else {
            self.next_remote
        };
        let Some(channel) = self.channels.get_mut(&id) else {
            return if next.is_some_and(|next| id >= next) {
                Err(invalid())
            } else {
                Ok(())
            };
        };
        match kind {
            DATA => {
                let count = payload.len() as u32;
                if !channel.receiving || count > channel.incoming {
                    return self.abort(id, writer).await;
                }
                channel.incoming -= count;
                if channel.input.write_all(&payload).await.is_err() {
                    return self.abort(id, writer).await;
                }
            }
            CREDIT => {
                let count = u32::from_le_bytes(payload.as_slice().try_into().unwrap());
                let Some(total) = channel
                    .outgoing
                    .checked_add(count)
                    .filter(|v| *v <= WINDOW && count > 0)
                else {
                    return self.abort(id, writer).await;
                };
                channel.outgoing = total;
                send_pending(id, channel, writer).await?;
            }
            FIN => {
                channel.receiving = false;
                let _ = channel.input.shutdown().await;
            }
            ABORT => {
                self.abort_channel(id);
                return Ok(());
            }
            _ => return Err(invalid()),
        }
        if channel.finished() {
            self.channels.remove(&id);
        }
        Ok(())
    }

    async fn event(
        &mut self,
        event: Event,
        writer: &mut (impl AsyncWrite + Unpin),
    ) -> io::Result<()> {
        let id = match &event {
            Event::Data(id, ..) | Event::Fin(id) | Event::Consumed(id) | Event::Drained(id) => *id,
        };
        let Some(channel) = self.channels.get_mut(&id) else {
            return Ok(());
        };
        match event {
            Event::Data(_, bytes, permit) => {
                channel.pending = Some((bytes, 0, permit));
                send_pending(id, channel, writer).await?;
            }
            Event::Consumed(_) if channel.receiving => {
                channel.incoming += QUANTUM;
                Frame::write(writer, CREDIT, id, &QUANTUM.to_le_bytes()).await?;
            }
            Event::Consumed(_) => {}
            Event::Fin(_) => {
                Frame::write(writer, FIN, id, &[]).await?;
                channel.sending = false;
            }
            Event::Drained(_) => channel.drained = true,
        }
        if channel.finished() {
            self.channels.remove(&id);
        }
        Ok(())
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        for channel in self.channels.values() {
            channel.abort();
        }
    }
}

async fn send_pending(
    id: u32,
    channel: &mut Channel,
    writer: &mut (impl AsyncWrite + Unpin),
) -> io::Result<()> {
    if channel.outgoing == 0 {
        return Ok(());
    }
    if let Some((bytes, offset, permit)) = channel.pending.take() {
        let take = (bytes.len() - offset).min(channel.outgoing as usize);
        let end = offset + take;
        Frame::write(writer, DATA, id, &bytes[offset..end]).await?;
        channel.outgoing -= take as u32;
        if end == bytes.len() {
            let _ = permit.send(());
        } else {
            channel.pending = Some((bytes, end, permit));
        }
    }
    Ok(())
}
