use plain_libs::platform::network::Interface;
use plain_libs::platform::network::InterfaceType;
#[cfg(any(test, target_os = "android"))]
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct NetworkInterfaceFacts {
    name: String,
    network_type: NetworkType,
    vpn: bool,
}

#[cfg(any(test, target_os = "android"))]
pub(crate) fn apply_interface_facts(
    mut interfaces: Vec<Interface>,
    facts: Vec<NetworkInterfaceFacts>,
) -> Vec<Interface> {
    for interface in &mut interfaces {
        let matches = facts.iter().filter(|fact| fact.name == interface.name);
        for fact in matches {
            interface.tunnel |= fact.vpn;
            interface.if_type = match fact.network_type {
                NetworkType::Wifi => InterfaceType::Wireless80211,
                NetworkType::Ethernet => InterfaceType::Ethernet,
                NetworkType::Cellular => InterfaceType::Cellular,
                NetworkType::None | NetworkType::Other => InterfaceType::Unknown,
            };
        }
    }
    interfaces
}

/// Tailscale uses RFC 6598 CGNAT space (`100.64.0.0/10`) on a tunnel/VPN interface.
pub fn is_tailscale_ipv4(ip: std::net::Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    a == 100 && (64..=127).contains(&b)
}

pub fn select_lan_ipv4_addresses(interfaces: &[Interface]) -> Vec<String> {
    select_lan_ipv4_addresses_with_tailscale(interfaces, false)
}

pub fn select_lan_ipv4_addresses_with_tailscale(
    interfaces: &[Interface],
    include_tailscale: bool,
) -> Vec<String> {
    let mut addresses = interfaces
        .iter()
        .flat_map(|interface| {
            let is_tunnel = interface.tunnel
                || matches!(
                    interface.if_type,
                    InterfaceType::Tunnel | InterfaceType::Ppp
                );
            let base_priority = match interface.if_type {
                InterfaceType::Wireless80211 => 0,
                InterfaceType::Ethernet => 1,
                _ => 2,
            };
            let up_non_loopback = interface.up && !interface.loopback;
            interface.ipv4.iter().filter_map(move |network| {
                let ip = network.ip;
                if !up_non_loopback
                    || ip.is_unspecified()
                    || ip.is_loopback()
                    || ip.is_link_local()
                    || ip.is_multicast()
                    || ip.is_broadcast()
                {
                    return None;
                }
                if is_tunnel {
                    if include_tailscale && is_tailscale_ipv4(ip) {
                        Some((3, ip))
                    } else {
                        None
                    }
                } else {
                    Some((base_priority, ip))
                }
            })
        })
        .collect::<Vec<_>>();
    addresses.sort_by_key(|(priority, _)| *priority);
    let mut seen = std::collections::HashSet::new();
    addresses
        .into_iter()
        .filter_map(|(_, address)| seen.insert(address).then(|| address.to_string()))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NetworkType {
    Wifi,
    Cellular,
    Ethernet,
    None,
    Other,
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn classify_network(
    kind: std::io::Result<Option<InterfaceType>>,
) -> Result<NetworkType, String> {
    Ok(match kind.map_err(|error| error.to_string())? {
        Some(InterfaceType::Wireless80211) => NetworkType::Wifi,
        Some(InterfaceType::Ethernet) => NetworkType::Ethernet,
        Some(InterfaceType::Cellular) => NetworkType::Cellular,
        Some(_) => NetworkType::Other,
        None => NetworkType::None,
    })
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/platform/network/lan.rs"]
mod tests;
