use crate::tokio_tungstenite::{
    Connector, IntoClientRequest, WebSocketStream, domain, ClientStream,
};
use crate::tungstenite::{
    error::{Error, UrlError},
    handshake::client::{Request, Response},
    protocol::WebSocketConfig,
};
use crate::protocols::network;
use tokio::net::TcpStream;
pub async fn connect_async<R>(
    request: R,
) -> Result<(WebSocketStream<ClientStream>, Response), Error>
where
    R: IntoClientRequest + Unpin,
{
    connect_async_with_config(request, None, false).await
}
pub async fn connect_async_with_config<R>(
    request: R,
    config: Option<WebSocketConfig>,
    disable_nagle: bool,
) -> Result<(WebSocketStream<ClientStream>, Response), Error>
where
    R: IntoClientRequest + Unpin,
{
    connect(request.into_client_request()?, config, disable_nagle, None).await
}
pub async fn connect_async_tls_with_config<R>(
    request: R,
    config: Option<WebSocketConfig>,
    disable_nagle: bool,
    connector: Option<Connector>,
) -> Result<(WebSocketStream<ClientStream>, Response), Error>
where
    R: IntoClientRequest + Unpin,
{
    connect(
        request.into_client_request()?,
        config,
        disable_nagle,
        connector,
    )
    .await
}
async fn connect(
    request: Request,
    config: Option<WebSocketConfig>,
    disable_nagle: bool,
    connector: Option<Connector>,
) -> Result<(WebSocketStream<ClientStream>, Response), Error> {
    let domain = domain(&request)?;
    let port = request
        .uri()
        .port_u16()
        .or_else(|| match request.uri().scheme_str() {
            Some("wss") => Some(443),
            Some("ws") => Some(80),
            _ => None,
        })
        .ok_or(Error::Url(UrlError::UnsupportedUrlScheme))?;
    let socket: network::Connection = if let Some(address) = network::endpoint(&domain, port) {
        network::open(address).await?
    } else {
        let socket = TcpStream::connect((domain.as_str(), port)).await?;
        if disable_nagle {
            socket.set_nodelay(true)?;
        }
        Box::new(socket)
    };
    crate::tokio_tungstenite::tls::client_async_tls_with_config(request, socket, config, connector)
        .await
}
