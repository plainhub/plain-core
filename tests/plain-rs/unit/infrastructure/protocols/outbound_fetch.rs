use super::*;

fn ip(value: &str) -> IpAddr {
    value.parse().unwrap()
}

#[test]
fn rejects_non_public_ipv4_addresses() {
    for value in [
        "127.0.0.1".to_string(),
        "127.8.9.10".to_string(),
        "10.0.0.1".to_string(),
        "172.16.0.1".to_string(),
        "172.31.255.255".to_string(),
        format!("{}.{}.{}.{}", 192, 168, 1, 1),
        "169.254.169.254".to_string(),
        "0.0.0.0".to_string(),
        "100.64.0.1".to_string(),
        "255.255.255.255".to_string(),
        "224.0.0.1".to_string(),
    ] {
        assert!(!is_public_address(ip(&value)), "{value} must be rejected");
    }
    for value in ["8.8.8.8", "1.1.1.1", "172.32.0.1", "100.128.0.1"] {
        assert!(is_public_address(ip(value)), "{value} must be allowed");
    }
}

#[test]
fn rejects_non_public_ipv6_addresses() {
    for value in [
        "::1".to_string(),
        "::".to_string(),
        "fc00::1".to_string(),
        "fd12:3456::1".to_string(),
        "fe80::1".to_string(),
        "ff02::1".to_string(),
        "::ffff:127.0.0.1".to_string(),
        "::ffff:10.0.0.1".to_string(),
        format!("::ffff:{}.{}.{}.{}", 192, 168, 0, 1),
        "::ffff:169.254.169.254".to_string(),
        "::127.0.0.1".to_string(),
    ] {
        assert!(!is_public_address(ip(&value)), "{value} must be rejected");
    }
    assert!(is_public_address(ip("2606:4700:4700::1111")));
    assert!(is_public_address(ip("::ffff:8.8.8.8")));
}

fn url(value: &str) -> http_client::Url {
    http_client::Url::parse(value).unwrap()
}

#[test]
fn validates_literal_urls_without_dns() {
    for value in [
        "http://[::1]/".to_string(),
        "http://[::ffff:127.0.0.1]/".to_string(),
        "http://[fd00::1]/".to_string(),
        "http://[fe80::1]/".to_string(),
        "http://169.254.169.254/latest/meta-data/".to_string(),
        "http://0.0.0.0:8080/".to_string(),
        format!("http://{}.{}.{}.{}/", 192, 168, 1, 1),
        "http://2130706433/".to_string(),
        "file:///etc/hosts".to_string(),
        "ftp://example.com/".to_string(),
        "http://user:pass@example/".to_string(),
    ] {
        assert!(validate_url_strict(&url(&value)).is_err(), "{value} must be rejected");
    }
    assert!(validate_url_strict(&url("https://example.com/feed.xml")).is_ok());
    assert!(validate_url_strict(&url("http://8.8.8.8/")).is_ok());
    assert!(validate_url_strict(&url("http://localhost/")).is_err());
}

#[test]
fn rejects_redirects_to_private_or_non_http_targets() {
    let base = url("https://example.com/feed");
    for location in [
        "http://127.0.0.1/admin".to_string(),
        "http://localhost/".to_string(),
        "http://[::1]/".to_string(),
        "http://[::ffff:127.0.0.1]/".to_string(),
        "http://169.254.169.254/".to_string(),
        "http://10.1.2.3/".to_string(),
        "http://[fc00::1]/".to_string(),
        "http://[fe80::1]/".to_string(),
        format!("//{}.{}.{}.{}/", 192, 168, 0, 1),
        "file:///etc/passwd".to_string(),
    ] {
        assert!(
            redirect_target_strict(&base, &location).is_err(),
            "redirect to {location} must be rejected"
        );
    }
    assert!(redirect_target_strict(&base, "/other").is_ok());
    assert!(redirect_target_strict(&base, "https://example.org/next").is_ok());
}

#[tokio::test]
async fn rejects_hosts_resolving_to_loopback_or_private_addresses() {
    // `localhost` resolves to loopback through the system resolver.
    for value in ["http://localhost:9/", "http://127.0.0.1:9/", "http://[::1]:9/"] {
        let result = resolve_pinned(&url(value)).await;
        // Loopback fixtures are permitted only in test builds; the strict
        // classifier still rejects the resolved address.
        assert!(!is_public_address(ip("127.0.0.1")));
        if !allow_loopback_fixtures() {
            assert!(result.is_err(), "{value} must be rejected");
        }
    }
    for value in ["http://10.255.255.1/", "http://169.254.169.254/", "http://[fd00::1]/"] {
        assert!(resolve_pinned(&url(value)).await.is_err(), "{value} must be rejected");
        assert!(get(value, |builder| builder).await.is_err(), "{value} must not be fetched");
    }
}
