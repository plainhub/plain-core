mod network;
use crate::{
    http::{ConnectionScheme, graphql::UsbIdentity},
    server::ServerState,
};
use network::Network;
use plain_libs::{
    axum::{
        Extension, Router,
        extract::{ConnectInfo, Request},
        http::{Method, Request as HttpRequest, StatusCode, header},
        middleware::{Next, from_fn},
        response::{IntoResponse, Response},
    },
    http_body_util::Full,
    hyper::server::conn::http1,
    hyper_util::{rt::TokioIo, service::TowerToHyperService},
};
use plain_rs::{
    features::services::peers::peer_lan::{incoming_chunks, limited_chunks},
    infrastructure::transport::usb::{self, Link, Route},
};
use std::sync::Arc;
use std::{io, net::SocketAddr, time::Duration};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::{
    io::{AsyncRead, AsyncWrite, split},
    sync::watch,
    task::JoinHandle,
    time::timeout,
};

pub struct Accessory {
    state: ServerState,
}

pub struct UsbPeer {
    client_id: String,
    local_id: String,
    route: Route,
    closed: watch::Receiver<bool>,
    task: JoinHandle<()>,
}

const SESSION_TIMEOUT: Duration = Duration::from_secs(12);
const HOST: &str = "plainapp-usb";

impl Accessory {
    pub(crate) fn new(state: ServerState) -> Self {
        Self { state }
    }

    pub async fn serve(
        self,
        mut reader: impl AsyncRead + Unpin,
        mut writer: impl AsyncWrite + Unpin,
    ) -> io::Result<()> {
        let local = self.state.native_client_id().map_err(io::Error::other)?;
        let mut stop = public_stop(&self.state).await.ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotConnected, "Remote server is stopped")
        })?;
        let public = stop.clone();
        tokio::select! {
            _ = stop.wait_for(|stopped| *stopped) => Ok(()),
            result = async {
                let mut peer_id = usb::handshake(&mut reader, &mut writer, &local, false).await?;
                loop {
                    let (link, route, streams) = Link::new(&local, &peer_id);
                    let registered = self.state.usb_routes.register(&peer_id, route.clone());
                    let identity = UsbIdentity { client_id: peer_id, route };
                    let network = Network::new(&self.state, identity.clone()).await;
                    let router = router(self.state.clone(), identity, public.clone());
                    let next = drive(link, &mut reader, &mut writer, streams, router, network, true).await?;
                    drop(registered);
                    let Some(next) = next else { return Ok(()) };
                    usb::acknowledge(&mut writer, &local, &next).await?;
                    peer_id = next;
                }

            } => result,
        }
    }

    pub(crate) async fn connect_host(
        self,
        io: impl AsyncRead + AsyncWrite + Unpin + Send + 'static,
        mut stop: watch::Receiver<bool>,
    ) -> io::Result<UsbPeer> {
        let local_id = self.state.native_client_id().map_err(io::Error::other)?;
        let (mut reader, mut writer) = split(io);
        let client_id = tokio::select! {
            _ = stop.wait_for(|stopped| *stopped) => return Err(io::ErrorKind::Interrupted.into()),
            result = timeout(SESSION_TIMEOUT, usb::handshake(&mut reader, &mut writer, &local_id, true)) => {
                result.map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??
            }
        };
        let (link, route, streams) = Link::new(&local_id, &client_id);
        let registered = self.state.usb_routes.register(&client_id, route.clone());
        let (closed_tx, closed) = watch::channel(false);
        let identity = UsbIdentity {
            client_id: client_id.clone(),
            route: route.clone(),
        };
        let mut public = public_stop(&self.state).await;
        let network = Network::new(&self.state, identity.clone()).await;
        let host_network = network.clone();
        let router = match &public {
            Some(stop) => router(self.state, identity, stop.clone()),
            None => Router::new().fallback(|| async { StatusCode::SERVICE_UNAVAILABLE }),
        };
        let task = tokio::spawn(async move {
            let result = tokio::select! {
                biased;
                _ = stop.wait_for(|stopped| *stopped) => Ok(()),
                _ = async {
                    match public.as_mut() {
                        Some(state) => { let _ = state.wait_for(|stopped| *stopped).await; }
                        None => std::future::pending().await,
                    }
                } => Ok(()),
                result = drive(link, reader, writer, streams, router, network, false) => result.map(|_| ()),
            };
            if let Err(error) = result {
                log::debug!("USB transport closed: {error}");
            }
            drop(registered);
            closed_tx.send_replace(true);
        });
        let peer = UsbPeer {
            client_id,
            local_id,
            route,
            closed,
            task,
        };
        if let Some(network) = host_network {
            timeout(SESSION_TIMEOUT, network.announce()).await??;
        }
        Ok(peer)
    }
}

impl UsbPeer {
    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    pub fn closed(&self) -> watch::Receiver<bool> {
        self.closed.clone()
    }

    pub fn is_closed(&self) -> bool {
        self.task.is_finished()
    }

    pub async fn probe_remote_access(&self) -> Result<(), &'static str> {
        timeout(SESSION_TIMEOUT, async {
            let request = HttpRequest::post("/init")
                .header(header::HOST, HOST)
                .header(header::CONNECTION, "close")
                .header("c-id", &self.local_id)
                .body(Full::default())
                .map_err(|_| "usb_invalid_request")?;
            let result = self
                .route
                .request(request)
                .await
                .map_err(|_| "usb_transfer_failed")?;
            match result.status() {
                StatusCode::FORBIDDEN => return Err("usb_remote_access_disabled"),
                StatusCode::OK => {}
                _ => return Err("usb_phone_service_unavailable"),
            }
            let bytes = limited_chunks(incoming_chunks(result.into_body()), 64 * 1024)
                .await
                .map_err(|_| "usb_invalid_reply")?;
            let value: plain_libs::serde_json::Value =
                plain_libs::serde_json::from_slice(&bytes).map_err(|_| "usb_invalid_reply")?;
            if value["authenticated"].as_bool() == Some(false)
                && value["passwordRequired"].is_boolean()
            {
                Ok(())
            } else {
                Err("usb_invalid_reply")
            }
        })
        .await
        .map_err(|_| "usb_timeout")?
    }
}

impl Drop for UsbPeer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

async fn public_stop(state: &ServerState) -> Option<watch::Receiver<bool>> {
    Some(state.public_server.lock().await.as_ref()?.stop.subscribe())
}

fn router(state: ServerState, peer: UsbIdentity, stop: watch::Receiver<bool>) -> Router {
    public_usb_router(crate::http::router::build_router(state, stop)).layer(Extension(peer))
}

fn public_usb_router(router: Router) -> Router {
    router.layer(from_fn(origin_form))
}

async fn origin_form(mut request: Request, next: Next) -> Response {
    let uri = request.uri();
    let mut response = if request.method() == Method::CONNECT
        || uri.scheme().is_some()
        || uri.authority().is_some()
        || !uri.path().starts_with('/')
        || uri.path().starts_with("//")
        || uri.path().contains('#')
    {
        StatusCode::BAD_REQUEST.into_response()
    } else {
        request
            .headers_mut()
            .insert(header::HOST, header::HeaderValue::from_static(HOST));
        next.run(request).await
    };
    // Ordinary HTTP ends after one request. A 101 must retain Connection: upgrade.
    if response.status() != StatusCode::SWITCHING_PROTOCOLS {
        response.headers_mut().insert(
            header::CONNECTION,
            header::HeaderValue::from_static("close"),
        );
    }
    response
}

async fn serve_stream(
    stream: usb::UsbStream,
    router: Router,
    network: Option<Arc<Network>>,
    peripheral: bool,
) -> io::Result<()> {
    let mut stream = BufReader::new(stream);
    let first = timeout(SESSION_TIMEOUT, stream.fill_buf())
        .await??
        .first()
        .copied();
    if let Some(network) = network {
        if first == Some(0) && peripheral {
            stream.read_u8().await?;
            return timeout(SESSION_TIMEOUT, network.exchange(&mut stream, false)).await?;
        }
        if first == Some(0x16) {
            let address = SocketAddr::new(network.remote(), 0);
            let tls =
                plain_libs::protocols::https::accept_stream(network.tls.clone(), stream).await?;
            let router = router
                .layer(Extension(ConnectInfo(address)))
                .layer(Extension(ConnectionScheme("https")));
            return serve_http(tls, router).await;
        }
    }
    let router = router
        .layer(Extension(ConnectInfo(SocketAddr::from(([0, 0, 0, 0], 0)))))
        .layer(Extension(ConnectionScheme("http")));
    serve_http(stream, router).await
}

async fn serve_http(
    stream: impl AsyncRead + AsyncWrite + Unpin + Send + 'static,
    router: Router,
) -> io::Result<()> {
    http1::Builder::new()
        .half_close(true)
        .max_buf_size(64 * 1024)
        .serve_connection(TokioIo::new(stream), TowerToHyperService::new(router))
        .with_upgrades()
        .await
        .map_err(io::Error::other)
}

async fn drive(
    link: Link,
    reader: impl AsyncRead + Unpin,
    writer: impl AsyncWrite + Unpin,
    mut streams: tokio::sync::mpsc::Receiver<usb::UsbStream>,
    router: Router,
    network: Option<Arc<Network>>,
    peripheral: bool,
) -> io::Result<Option<String>> {
    let server = async {
        let mut tasks = tokio::task::JoinSet::new();
        loop {
            tokio::select! {
                Some(stream) = streams.recv() => {
                    let router = router.clone();
                    let network = network.clone();
                    tasks.spawn(async move {
                        let mut closed = stream.closed();
                        tokio::select! {
                            _ = closed.changed() => Ok(()),
                            result = serve_stream(stream, router, network, peripheral) => result,
                        }
                    });
                }
                Some(result) = tasks.join_next(), if !tasks.is_empty() => {
                    if let Err(error) = result.map_err(io::Error::other).and_then(|r| r) {
                        log::debug!("USB stream closed: {error}");
                    }
                }
            }
        }
    };
    tokio::select! {
        result = link.run(reader, writer, peripheral) => result,
        _ = server => Ok(None),
    }
}

#[cfg(test)]
#[path = "../../../tests/plain-server/unit/http/accessory.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/plain-server/unit/http/accessory_peer.rs"]
mod peer_tests;
