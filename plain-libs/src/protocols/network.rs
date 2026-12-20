use std::{
    collections::HashMap,
    future::Future,
    io,
    net::{IpAddr, Ipv6Addr, SocketAddr},
    pin::Pin,
    sync::{Arc, LazyLock, Mutex},
};
use tokio::io::{AsyncRead, AsyncWrite};

pub trait Stream: AsyncRead + AsyncWrite + Unpin + Send + Sync {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send + Sync> Stream for T {}
pub type Connection = Box<dyn Stream>;
type Opening = Pin<Box<dyn Future<Output = io::Result<Connection>> + Send>>;
type Dial = Arc<dyn Fn() -> Opening + Send + Sync>;
static ROUTES: LazyLock<Mutex<HashMap<SocketAddr, Dial>>> = LazyLock::new(Mutex::default);

pub struct Registration(SocketAddr);

impl Drop for Registration {
    fn drop(&mut self) {
        ROUTES.lock().unwrap().remove(&self.0);
    }
}

pub fn register(
    address: SocketAddr,
    open: impl Fn() -> Opening + Send + Sync + 'static,
) -> io::Result<Registration> {
    if !reserved(address.ip()) || address.port() == 0 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut routes = ROUTES.lock().unwrap();
    if routes.keys().any(|a| a.ip() == address.ip()) {
        return Err(io::ErrorKind::AddrInUse.into());
    }
    routes.insert(address, Arc::new(open));
    Ok(Registration(address))
}

pub fn reserved(address: IpAddr) -> bool {
    matches!(address, IpAddr::V6(v6) if v6.octets()[..4] == [0xfd, 0x6c, 0x61, 0x69])
}

pub fn registered(address: IpAddr) -> Option<SocketAddr> {
    ROUTES.lock().unwrap().keys().find(|a| a.ip() == address).copied()
}

pub fn endpoint(host: &str, port: u16) -> Option<SocketAddr> {
    let ip = host.trim_matches(['[', ']']).parse::<Ipv6Addr>().ok()?;
    reserved(ip.into()).then(|| SocketAddr::new(ip.into(), port))
}

pub async fn open(address: SocketAddr) -> io::Result<Connection> {
    let dial = ROUTES
        .lock()
        .unwrap()
        .get(&address)
        .cloned()
        .ok_or(io::ErrorKind::NotConnected)?;
    dial().await
}

impl std::fmt::Debug for dyn Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Network stream")
    }
}
