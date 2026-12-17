use super::{Open, UsbStream};
use crate::{features::services::peers::peer_address::same_identity, infrastructure::db::DPeer};
use plain_libs::{
    http,
    http_body_util::Full,
    hyper::{body::Incoming, client::conn::http1},
    hyper_util::rt::TokioIo,
};
use std::{
    collections::HashMap,
    io,
    sync::{Arc, Mutex},
};
use tokio::sync::{mpsc, oneshot};

#[derive(Clone, Default)]
pub struct Routes(Arc<Mutex<HashMap<String, Route>>>);

#[derive(Clone)]
pub struct Route {
    request: mpsc::Sender<Open>,
    verified: Arc<Mutex<Option<DPeer>>>,
}

pub struct Registration {
    id: String,
    route: Route,
    routes: Routes,
}

#[derive(Debug)]
pub enum UsbError {
    BeforeSend(String),
    Unconfirmed(String),
}

impl Routes {
    pub fn register(&self, id: &str, route: Route) -> Registration {
        self.0.lock().unwrap().insert(id.to_owned(), route.clone());
        Registration {
            id: id.to_owned(),
            route,
            routes: self.clone(),
        }
    }

    pub fn candidate(&self, peer: &DPeer, direct: bool) -> Option<Route> {
        let route = self.0.lock().unwrap().get(&peer.id)?.clone();
        (!route.request.is_closed()
            && (direct
                || route
                    .verified
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_some_and(|old| same_identity(old, peer))))
        .then_some(route)
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        let mut routes = self.routes.0.lock().unwrap();
        if routes
            .get(&self.id)
            .is_some_and(|route| route.request.same_channel(&self.route.request))
        {
            routes.remove(&self.id);
        }
    }
}

impl Route {
    pub(super) fn new(request: mpsc::Sender<Open>) -> Self {
        Self {
            request,
            verified: Arc::default(),
        }
    }

    pub fn verify(&self, peer: DPeer) {
        *self.verified.lock().unwrap() = Some(peer);
    }

    pub async fn open(&self) -> io::Result<UsbStream> {
        let (reply, stream) = oneshot::channel();
        let disconnected = || io::Error::new(io::ErrorKind::NotConnected, "USB peer disconnected");
        self.request.send(reply).await.map_err(|_| disconnected())?;
        stream.await.map_err(|_| disconnected())?
    }

    pub async fn request(
        &self,
        request: http::Request<Full<bytes::Bytes>>,
    ) -> Result<http::Response<Incoming>, UsbError> {
        let stream = self
            .open()
            .await
            .map_err(|err| UsbError::BeforeSend(err.to_string()))?;
        let (mut client, io) = http1::handshake(TokioIo::new(stream))
            .await
            .map_err(|err| UsbError::BeforeSend(err.to_string()))?;
        tokio::spawn(io);
        client
            .send_request(request)
            .await
            .map_err(|err| UsbError::Unconfirmed(err.to_string()))
    }
}
