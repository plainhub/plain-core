// Connection serving adapted from axum-server 0.7.3 (https_axum_server/SOURCE.json).
use crate::axum::{Extension, Router, extract::ConnectInfo};
use crate::hyper_util::{
    rt::{TokioExecutor, TokioIo},
    server::conn::auto::Builder,
    service::TowerToHyperService,
};
use std::{io, net, sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, TcpStream},
    sync::watch,
    task::JoinSet,
    time,
};
use tokio_rustls::{TlsAcceptor, server::TlsStream};

pub use tokio_rustls::rustls::ServerConfig;

pub async fn accept_stream<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    config: Arc<ServerConfig>, stream: S,
) -> io::Result<TlsStream<S>> {
    time::timeout(Duration::from_secs(10), TlsAcceptor::from(config).accept(stream)).await?
}

pub fn bind_dual_stack(port: u16) -> io::Result<net::TcpListener> {
    use socket2::{Domain, Protocol, Socket, Type};

    let socket = Socket::new(Domain::IPV6, Type::STREAM, Some(Protocol::TCP))?;
    socket.set_only_v6(false)?;
    #[cfg(unix)]
    socket.set_reuse_address(true)?;
    socket.bind(&net::SocketAddr::from((net::Ipv6Addr::UNSPECIFIED, port)).into())?;
    socket.listen(128)?;
    Ok(socket.into())
}

pub async fn accept_tls(
    config: Arc<ServerConfig>,
    stream: TcpStream,
) -> io::Result<TlsStream<TcpStream>> {
    stream.set_nodelay(true)?;
    // Apply backpressure at one TLS record so canceled streams do not fill the kernel send queue.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if let Err(error) = socket2::SockRef::from(&stream).set_tcp_notsent_lowat(16 * 1024)
        && error.raw_os_error() != Some(libc::ENOPROTOOPT)
    {
        return Err(error);
    }
    let tls = accept_stream(config, stream).await?;
    #[cfg(any(target_os = "linux", target_os = "android"))]
    if tls.get_ref().1.alpn_protocol() == Some(b"h2") {
        // Unacknowledged bytes from a canceled stream also block later streams on this connection.
        socket2::SockRef::from(tls.get_ref().0).set_send_buffer_size(64 * 1024)?;
    }
    Ok(tls)
}

pub async fn serve(
    listener: net::TcpListener,
    router: Router,
    config: ServerConfig,
    mut stop: watch::Receiver<bool>,
    listener_closed: Option<tokio::sync::oneshot::Sender<()>>,
    drain: Option<tokio::sync::oneshot::Receiver<()>>,
) -> io::Result<()> {
    listener.set_nonblocking(true)?;
    let listener = TcpListener::from_std(listener)?;
    #[cfg(target_os = "ios")]
    let mut listener = crate::protocols::ios_listener::Listener::new(listener)?;
    let config = Arc::new(config);
    let builder = Arc::new(Builder::new(TokioExecutor::new()));
    let mut connections = JoinSet::new();
    loop {
        #[cfg(target_os = "ios")]
        let incoming = listener.accept_with(accept);
        #[cfg(not(target_os = "ios"))]
        let incoming = async { Ok::<_, io::Error>(accept(&listener).await) };
        tokio::select! {
            biased;
            _ = async { let _ = stop.wait_for(|&stopped| stopped).await; } => break,
            _ = connections.join_next(), if !connections.is_empty() => {}
            result = incoming => {
                let (stream, mut address) = result?;
                // Preserve IPv4 identity for loopback checks and access policy on dual-stack sockets.
                if let net::SocketAddr::V6(source) = address
                    && let Some(ipv4) = source.ip().to_ipv4_mapped()
                {
                    address = net::SocketAddr::from((ipv4, source.port()));
                }
                let config = config.clone();
                let builder = builder.clone();
                let router = router.clone().layer(Extension(ConnectInfo(address)));
                let mut stop = stop.clone();
                connections.spawn(async move {
                    let Ok(stream) = accept_tls(config, stream).await else {
                        return;
                    };
                    let service = TowerToHyperService::new(router);
                    let connection = builder.serve_connection_with_upgrades(TokioIo::new(stream), service);
                    tokio::pin!(connection);
                    tokio::select! {
                        biased;
                        _ = async { let _ = stop.wait_for(|&stopped| stopped).await; } => {
                            connection.as_mut().graceful_shutdown();
                            let _ = connection.await;
                        }
                        _ = &mut connection => {}
                    }
                });
            }
        }
    }

    drop(listener);
    if let Some(sender) = listener_closed {
        let _ = sender.send(());
    }
    if let Some(drain) = drain {
        let _ = drain.await;
    }
    if time::timeout(Duration::from_secs(1), async {
        while connections.join_next().await.is_some() {}
    })
    .await
    .is_err()
    {
        connections.shutdown().await;
    }
    Ok(())
}

async fn accept(listener: &TcpListener) -> (TcpStream, net::SocketAddr) {
    loop {
        match listener.accept().await {
            Ok(connection) => return connection,
            Err(_) => time::sleep(Duration::from_millis(50)).await,
        }
    }
}

#[cfg(all(test, feature = "tls"))]
#[path = "../../../tests/plain-libs/unit/protocols/https.rs"]
mod tests;
