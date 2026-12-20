use crate::infrastructure::db::DPeer;
use plain_libs::utils::http_url::build_url;

#[cfg(feature = "runtime")]
pub fn virtual_address(client_id: &str) -> Option<std::net::IpAddr> {
    let mut bytes = *crate::features::client_identity::parse(client_id)?.as_bytes();
    bytes[0] = 0xfd;
    Some(std::net::Ipv6Addr::from(bytes).into())
}

pub fn urls<'a>(
    peer: &'a DPeer,
    scheme: &'a str,
    path: &'a str,
) -> impl Iterator<Item = String> + 'a {
    #[cfg(feature = "runtime")]
    let endpoint = virtual_address(&peer.id).and_then(plain_libs::protocols::network::registered);
    #[cfg(not(feature = "runtime"))]
    let endpoint: Option<std::net::SocketAddr> = None;
    let saved = peer.port.filter(|&port| port > 0 && endpoint.is_none());
    endpoint
        .into_iter()
        .map(move |addr| build_url(scheme, &addr.ip().to_string(), addr.port(), path))
        .chain(saved.into_iter().flat_map(move |port| {
            peer.ip
                .split(',')
                .map(str::trim)
                .filter(|ip| !ip.is_empty())
                .map(move |ip| build_url(scheme, ip, port, path))
        }))
}
