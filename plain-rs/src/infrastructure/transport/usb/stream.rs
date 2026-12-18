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
    Drained(u32),
}

pub(super) struct Channel {
    pub input: WriteHalf<DuplexStream>,
    pub incoming: u32,
    pub outgoing: u32,
    pub receiving: bool,
    pub sending: bool,
    pub drained: bool,
    pub pending: Option<(Vec<u8>, usize, oneshot::Sender<()>)>,
    sender: JoinHandle<()>,
    aborted: watch::Sender<bool>,
}

impl Channel {
    pub fn new(id: u32, events: mpsc::Sender<Event>) -> (Self, UsbStream) {
        let (wire, app) = tokio::io::duplex(WINDOW as usize);
        let (mut output, input) = tokio::io::split(wire);
        let (aborted, closed) = watch::channel(false);
        let local = UsbStream {
            app,
            consumed: 0,
            id,
            events: events.clone(),
            closed,
            drained: false,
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
                drained: false,
                pending: None,
                sender,
                aborted,
            },
            local,
        )
    }

    pub(super) fn finished(&self) -> bool {
        !self.receiving && !self.sending && self.drained
    }

    pub(super) fn abort(&self) {
        self.aborted.send_replace(true);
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
    closed: watch::Receiver<bool>,
    drained: bool,
}

impl UsbStream {
    pub fn closed(&self) -> watch::Receiver<bool> {
        self.closed.clone()
    }

    fn report_drained(&mut self) {
        if !self.drained {
            self.drained = self.events.try_send(Event::Drained(self.id)).is_ok();
        }
    }
}

impl Drop for UsbStream {
    fn drop(&mut self) {
        self.report_drained();
    }
}

impl AsyncRead for UsbStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        if *self.closed.borrow() {
            return Poll::Ready(Err(io::ErrorKind::ConnectionAborted.into()));
        }
        if buf.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        let before = buf.filled().len();
        std::task::ready!(Pin::new(&mut self.app).poll_read(cx, buf))?;
        let count = (buf.filled().len() - before) as u32;
        if count == 0 {
            self.report_drained();
        }
        self.consumed += count;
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
