use super::{CHUNK, QUANTUM, WINDOW};
use std::{
    io,
    pin::Pin,
    task::{Context, Poll},
};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, DuplexStream, ReadBuf, WriteHalf},
    sync::{mpsc, oneshot, watch},
    task::JoinHandle,
};

pub(super) enum Event {
    Data(u32, Vec<u8>, oneshot::Sender<()>),
    Fin(u32),
    Consumed(u32),
}

pub(super) struct Channel {
    pub input: WriteHalf<DuplexStream>,
    pub incoming: u32,
    pub outgoing: u32,
    pub receiving: bool,
    pub sending: bool,
    pub pending: Option<(Vec<u8>, usize, oneshot::Sender<()>)>,
    sender: JoinHandle<()>,
    _live: watch::Sender<()>,
}

impl Channel {
    pub fn new(id: u32, events: mpsc::Sender<Event>) -> (Self, UsbStream) {
        let (wire, app) = tokio::io::duplex(WINDOW as usize);
        let (mut output, input) = tokio::io::split(wire);
        let (live, closed) = watch::channel(());
        let local = UsbStream {
            app,
            consumed: 0,
            id,
            events: events.clone(),
            closed,
        };
        let sender = tokio::spawn(async move {
            let mut buffer = vec![0; CHUNK];
            loop {
                match output.read(&mut buffer).await {
                    Ok(0) | Err(_) => {
                        let _ = events.send(Event::Fin(id)).await;
                        break;
                    }
                    Ok(count) => {
                        let (permit, written) = oneshot::channel();
                        if events
                            .send(Event::Data(id, buffer[..count].to_vec(), permit))
                            .await
                            .is_err()
                            || written.await.is_err()
                        {
                            break;
                        }
                    }
                }
            }
        });
        (
            Self {
                input,
                incoming: WINDOW,
                outgoing: WINDOW,
                receiving: true,
                sending: true,
                pending: None,
                sender,
                _live: live,
            },
            local,
        )
    }
}

impl Drop for Channel {
    fn drop(&mut self) {
        self.sender.abort();
    }
}

pub struct UsbStream {
    app: DuplexStream,
    consumed: u32,
    id: u32,
    events: mpsc::Sender<Event>,
    closed: watch::Receiver<()>,
}

impl UsbStream {
    pub fn closed(&self) -> watch::Receiver<()> {
        self.closed.clone()
    }
}

impl AsyncRead for UsbStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        std::task::ready!(Pin::new(&mut self.app).poll_read(cx, buf))?;
        self.consumed += (buf.filled().len() - before) as u32;
        while self.consumed >= QUANTUM {
            self.events
                .try_send(Event::Consumed(self.id))
                .map_err(io::Error::other)?;
            self.consumed -= QUANTUM;
        }
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for UsbStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.app).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.app).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.app).poll_shutdown(cx)
    }
}
