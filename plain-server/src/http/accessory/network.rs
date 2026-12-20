use super::{Route, ServerState};
use plain_libs::{
    protocols::{https, network},
    serde_json,
};
use plain_rs::features::{
    discovery::{
        nearby_devices::{Device, DiscoveryMethod},
        nearby_wire::DiscoverReply,
    },
    services::discovery::discovery_advertisement,
};
use std::{
    io,
    net::{IpAddr, SocketAddr},
    sync::{Arc, OnceLock},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

pub(super) struct Network {
    state: ServerState,
    client_id: String,
    route: Route,
    pub tls: Arc<https::ServerConfig>,
    registration: OnceLock<network::Registration>,
}

impl Network {
    pub async fn new(state: &ServerState, client_id: &str, route: Route) -> Option<Arc<Self>> {
        let tls = state
            .public_server
            .lock()
            .await
            .as_ref()?
            .listeners
            .tls
            .clone();
        Some(Arc::new(Self {
            state: state.clone(),
            client_id: client_id.into(),
            route,
            tls,
            registration: OnceLock::new(),
        }))
    }

    pub fn remote(&self) -> IpAddr {
        plain_rs::infrastructure::transport::connector::virtual_address(&self.client_id)
            .expect("validated USB identity")
    }

    fn route_changed(&self) {
        self.state.network_revision.send_modify(|revision| *revision = revision.wrapping_add(1));
    }

    pub async fn announce(&self) -> io::Result<()> {
        let mut stream = self.route.open().await?;
        stream.write_u8(0).await?;
        self.exchange(&mut stream, true).await
    }

    pub async fn exchange(
        &self,
        stream: &mut (impl AsyncReadExt + AsyncWriteExt + Unpin),
        host: bool,
    ) -> io::Result<()> {
        let send = discovery_advertisement::execute(
            &self.state,
            discovery_advertisement::Request::Reply {},
        )
        .await
        .map_err(io::Error::other)?;
        let bytes = serde_json::to_vec(&send).map_err(io::Error::other)?;
        if host {
            write(stream, &bytes).await?;
        }
        let len = stream.read_u16().await? as usize;
        if len > 8192 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let mut data = vec![0; len];
        stream.read_exact(&mut data).await?;
        let reply: DiscoverReply = serde_json::from_slice(&data).map_err(io::Error::other)?;
        if reply.id != self.client_id || reply.port == 0 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let address = self.remote();
        let route = self.route.clone();
        let registration = network::register(SocketAddr::new(address, reply.port), move || {
            let route = route.clone();
            Box::pin(async move { Ok(Box::new(route.open().await?) as network::Connection) })
        })?;
        self.registration
            .set(registration)
            .map_err(|_| io::ErrorKind::AlreadyExists)?;
        self.route_changed();
        self.state
            .nearby_devices
            .observe(Device {
                id: reply.id,
                name: reply.name,
                ips: vec![address.to_string()],
                port: reply.port,
                remote_access: reply.remote_access,
                signature_public_key: reply.signature_public_key,
                device_type: reply.device_type,
                version: reply.version,
                platform: reply.platform,
                last_seen_at: plain_rs::infrastructure::db::now_iso(),
                discovery_methods: vec![DiscoveryMethod::Lan],
            })
            .map_err(io::Error::other)?;
        if !host {
            write(stream, &bytes).await?;
        }
        stream.shutdown().await
    }
}

impl Drop for Network {
    fn drop(&mut self) {
        if let Some(registration) = self.registration.take() {
            drop(registration);
            self.route_changed();
        }
    }
}

async fn write(stream: &mut (impl AsyncWriteExt + Unpin), bytes: &[u8]) -> io::Result<()> {
    if bytes.len() > 8192 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    stream.write_u16(bytes.len() as u16).await?;
    stream.write_all(bytes).await
}
