use super::*;

fn select_lan_ipv4(interfaces: &[Interface]) -> String {
    select_lan_ipv4_addresses(interfaces)
        .into_iter()
        .next()
        .unwrap_or_default()
}

fn interface(kind: InterfaceType, addresses: &[&str]) -> Interface {
    Interface {
        if_type: kind,
        ipv4: addresses
            .iter()
            .map(|value| plain_libs::platform::network::AddressV4 {
                ip: value.split('/').next().unwrap().parse().unwrap(),
                netmask: None,
            })
            .collect(),
        up: true,
        loopback: false,
        tunnel: false,
        ..Default::default()
    }
}

#[test]
fn lan_selection_uses_one_shared_wireless_ethernet_fallback_order() {
    let other = interface(InterfaceType::Unknown, &["192.0.2.1/24"]);
    let ethernet = interface(InterfaceType::Ethernet, &["198.51.100.1/24"]);
    let wireless = interface(InterfaceType::Wireless80211, &["203.0.113.1/24"]);
    assert_eq!(
        select_lan_ipv4(&[other.clone(), ethernet.clone(), wireless]),
        "203.0.113.1"
    );
    assert_eq!(select_lan_ipv4(&[other.clone(), ethernet]), "198.51.100.1");
    assert_eq!(select_lan_ipv4(&[other]), "192.0.2.1");
    assert_eq!(select_lan_ipv4(&[]), "");
}

#[test]
fn lan_selection_excludes_down_loopback_tunnel_and_unusable_addresses() {
    let mut down = interface(InterfaceType::Wireless80211, &["203.0.113.1/24"]);
    down.up = false;
    let mut loopback = interface(InterfaceType::Wireless80211, &["203.0.113.2/24"]);
    loopback.loopback = true;
    let mut tunnel = interface(InterfaceType::Unknown, &["203.0.113.3/24"]);
    tunnel.tunnel = true;
    let declared_tunnel = interface(InterfaceType::Tunnel, &["203.0.113.4/24"]);
    let ppp = interface(InterfaceType::Ppp, &["203.0.113.5/24"]);
    let invalid = interface(
        InterfaceType::Wireless80211,
        &[
            "0.0.0.0/0",
            "127.0.0.1/8",
            "169.254.1.1/16",
            "224.0.0.1/4",
            "255.255.255.255/32",
        ],
    );
    let ethernet = interface(InterfaceType::Ethernet, &["198.51.100.1/24"]);
    let mut candidates = vec![down, loopback, tunnel, declared_tunnel, ppp, invalid];
    assert_eq!(select_lan_ipv4(&candidates), "");
    candidates.push(ethernet);
    assert_eq!(select_lan_ipv4(&candidates), "198.51.100.1");
}

#[test]
fn lan_selection_retains_sample_order_between_equal_priority_interfaces() {
    let first = interface(
        InterfaceType::Wireless80211,
        &["203.0.113.1/24", "203.0.113.2/24"],
    );
    let second = interface(InterfaceType::Wireless80211, &["198.51.100.1/24"]);
    assert_eq!(
        select_lan_ipv4(&[first.clone(), second.clone()]),
        "203.0.113.1"
    );
    assert_eq!(select_lan_ipv4(&[second, first]), "198.51.100.1");
}

#[test]
fn tailscale_opt_in_includes_cgnat_tunnels_after_lan_and_excludes_other_vpns() {
    let wireless = interface(InterfaceType::Wireless80211, &["192.168.1.20/24"]);
    let mut tailscale = interface(InterfaceType::Tunnel, &["100.101.102.103/32"]);
    tailscale.name = "tun0".into();
    let mut flagged_vpn = interface(InterfaceType::Unknown, &["100.64.0.1/32"]);
    flagged_vpn.tunnel = true;
    let mut other_vpn = interface(InterfaceType::Tunnel, &["10.8.0.2/24"]);
    other_vpn.name = "tun1".into();
    let mut public_vpn = interface(InterfaceType::Tunnel, &["198.51.100.44/32"]);
    public_vpn.name = "wg0".into();
    let all = vec![other_vpn, public_vpn, tailscale, flagged_vpn, wireless];

    assert_eq!(
        select_lan_ipv4_addresses_with_tailscale(&all, false),
        ["192.168.1.20"]
    );
    assert_eq!(
        select_lan_ipv4_addresses_with_tailscale(&all, true),
        ["192.168.1.20", "100.101.102.103", "100.64.0.1"]
    );
    assert!(is_tailscale_ipv4("100.64.0.1".parse().unwrap()));
    assert!(is_tailscale_ipv4("100.127.255.254".parse().unwrap()));
    assert!(!is_tailscale_ipv4("100.63.255.255".parse().unwrap()));
    assert!(!is_tailscale_ipv4("100.128.0.1".parse().unwrap()));
    assert!(is_tailscale_host("100.69.69.9"));
    assert!(is_tailscale_host("[fd7a:115c:a1e0::4b34:e419]"));
    assert!(is_tailscale_host("fold5.tail1234.ts.net"));
    assert!(is_tailscale_host("FOLD5.TAIL1234.TS.NET."));
    assert!(!is_tailscale_host("10.0.0.218"));
    assert!(!is_tailscale_host("ts.net"));
    assert!(!is_tailscale_host("evil-ts.net"));
}

#[test]
fn network_sample_deduplicates_addresses_without_including_tunnels() {
    let wireless = interface(
        InterfaceType::Wireless80211,
        &["203.0.113.1/24", "203.0.113.1/24"],
    );
    let tunnel = interface(InterfaceType::Tunnel, &["198.51.100.1/24"]);
    assert_eq!(
        select_lan_ipv4_addresses(&[wireless, tunnel]),
        ["203.0.113.1"]
    );
}

#[test]
fn android_network_facts_keep_lan_priority_and_exclude_vpn_interfaces() {
    let mut cellular = interface(InterfaceType::Unknown, &["192.0.2.1/24"]);
    cellular.name = "mobile".into();
    let mut ethernet = interface(InterfaceType::Unknown, &["198.51.100.1/24"]);
    ethernet.name = "wired".into();
    let mut wireless = interface(InterfaceType::Unknown, &["203.0.113.1/24"]);
    wireless.name = "radio".into();
    let mut vpn = interface(InterfaceType::Unknown, &["203.0.113.2/24"]);
    vpn.name = "private".into();
    let facts = plain_libs::serde_json::from_value(plain_libs::serde_json::json!([
        {"name":"mobile", "networkType":"CELLULAR", "vpn":false},
        {"name":"wired", "networkType":"ETHERNET", "vpn":false},
        {"name":"radio", "networkType":"WIFI", "vpn":false},
        {"name":"private", "networkType":"WIFI", "vpn":true},
    ]))
    .unwrap();
    let interfaces = apply_interface_facts(vec![cellular, ethernet, wireless, vpn], facts);
    assert_eq!(interfaces[0].if_type, InterfaceType::Cellular);
    assert_eq!(interfaces[1].if_type, InterfaceType::Ethernet);
    assert_eq!(interfaces[2].if_type, InterfaceType::Wireless80211);
    assert!(interfaces[3].tunnel);
    assert_eq!(
        select_lan_ipv4_addresses(&interfaces),
        ["203.0.113.1", "198.51.100.1", "192.0.2.1"]
    );
}

#[test]
fn android_network_facts_preserve_unregistered_addresses_and_native_flags() {
    let mut wireless = interface(InterfaceType::Unknown, &["203.0.113.1/24"]);
    wireless.name = "radio".into();
    wireless.tunnel = true;
    wireless.index = 17;
    wireless
        .ipv6
        .push(plain_libs::platform::network::AddressV6 {
            ip: "2001:db8::1".parse().unwrap(),
            index: 17,
        });
    let mut unregistered = interface(InterfaceType::Unknown, &["192.0.2.1/24"]);
    unregistered.name = "additional".into();
    let facts = plain_libs::serde_json::from_value(plain_libs::serde_json::json!([
        {"name":"radio", "networkType":"WIFI", "vpn":false},
        {"name":"disconnected", "networkType":"ETHERNET", "vpn":false},
    ]))
    .unwrap();
    let interfaces = apply_interface_facts(vec![wireless, unregistered], facts);
    assert_eq!(interfaces.len(), 2);
    assert!(interfaces[0].tunnel);
    assert_eq!(interfaces[0].index, 17);
    assert_eq!(interfaces[0].ipv6[0].index, 17);
    assert_eq!(interfaces[0].ipv6[0].ip.to_string(), "2001:db8::1");
    assert_eq!(interfaces[1].if_type, InterfaceType::Unknown);
    assert_eq!(select_lan_ipv4_addresses(&interfaces), ["192.0.2.1"]);
}

#[test]
fn android_network_facts_reject_missing_or_unknown_transport_fields() {
    for value in [
        plain_libs::serde_json::json!([{"name":"radio", "networkType":"WIFI"}]),
        plain_libs::serde_json::json!([{"name":"radio", "networkType":"invalid", "vpn":false}]),
    ] {
        assert!(plain_libs::serde_json::from_value::<Vec<NetworkInterfaceFacts>>(value).is_err());
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[test]
fn default_interface_classification_keeps_absence_distinct_from_other_networks() {
    for (kind, expected) in [
        (Some(InterfaceType::Wireless80211), NetworkType::Wifi),
        (Some(InterfaceType::Ethernet), NetworkType::Ethernet),
        (Some(InterfaceType::Cellular), NetworkType::Cellular),
        (Some(InterfaceType::Tunnel), NetworkType::Other),
        (Some(InterfaceType::Ppp), NetworkType::Other),
        (Some(InterfaceType::Unknown), NetworkType::Other),
        (None, NetworkType::None),
    ] {
        assert_eq!(classify_network(Ok(kind)).unwrap(), expected);
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[test]
fn native_query_errors_are_reported_instead_of_becoming_no_network() {
    let error = std::io::Error::new(std::io::ErrorKind::PermissionDenied, "network query denied");
    assert_eq!(
        classify_network(Err(error)).unwrap_err(),
        "network query denied"
    );
}
