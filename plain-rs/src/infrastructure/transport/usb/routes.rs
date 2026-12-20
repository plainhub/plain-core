use super::{Open, UsbStream};
use std::io;
use tokio::sync::{mpsc, oneshot};

#[derive(Clone)]
pub struct Route {
    request: mpsc::Sender<Open>,
}

impl Route {
    pub(super) fn new(request: mpsc::Sender<Open>) -> Self {
        Self { request }
    }

    pub async fn open(&self) -> io::Result<UsbStream> {
        let (reply, stream) = oneshot::channel();
        let disconnected = || io::Error::new(io::ErrorKind::NotConnected, "USB peer disconnected");
        self.request.send(reply).await.map_err(|_| disconnected())?;
        stream.await.map_err(|_| disconnected())?
    }
}
