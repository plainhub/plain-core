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
        assert!(
            validate_url(&url(&value), false).is_err(),
            "{value} must be rejected"
        );
    }
    assert!(validate_url(&url("https://example.com/feed.xml"), false).is_ok());
    assert!(validate_url(&url("http://8.8.8.8/"), false).is_ok());
    assert!(validate_url(&url("http://localhost/"), false).is_err());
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
            base.join(&location)
                .map_err(Into::into)
                .and_then(|url| validate_url(&url, false))
                .is_err(),
            "redirect to {location} must be rejected"
        );
    }
    assert!(validate_url(&base.join("/other").unwrap(), false).is_ok());
    assert!(validate_url(&base.join("https://example.org/next").unwrap(), false).is_ok());
}

#[test]
fn configured_sources_allow_private_addresses_but_not_link_local_or_special_ranges() {
    for host in ["10.0.0.1", "[fd00::1]", "127.0.0.1", "[::1]"] {
        let target = url(&format!("http://{host}/"));
        assert!(validate_url(&target, true).is_ok());
        assert!(validate_url(&target, false).is_err());
    }
    for host in ["169.254.169.254", "[fe80::1]", "0.0.0.0", "224.0.0.1"] {
        assert!(validate_url(&url(&format!("http://{host}/")), true).is_err());
    }
}

#[test]
fn vpn_addresses_are_only_allowed_for_configured_dns() {
    for host in ["198.18.0.0", "198.19.255.255", "[::ffff:198.19.0.1]"] {
        let address = ip(host.trim_matches(['[', ']']));
        assert!(configured_dns_address(address));
        assert!(!is_public_address(address));
        assert!(validate_url(&url(&format!("https://{host}/")), true).is_err());
    }
    for host in ["169.254.169.254", "198.51.100.1", "0.0.0.0", "ff02::1"] {
        assert!(!configured_dns_address(ip(host)));
    }
}

#[tokio::test]
async fn configured_feed_uses_remaining_approved_addresses() {
    let mut addresses = tokio::net::lookup_host(("localhost", 0)).await.unwrap();
    let first = addresses.next().unwrap();
    let endpoint = addresses
        .find(|address| address.is_ipv4() != first.is_ipv4())
        .unwrap_or(first);
    let listener = tokio::net::TcpListener::bind(endpoint).await.unwrap();
    let url = format!(
        "http://localhost:{}/",
        listener.local_addr().unwrap().port()
    );
    let server = plain_libs::axum::Router::new()
        .route("/", plain_libs::axum::routing::get(|| async { "feed" }));
    let task =
        tokio::spawn(async move { plain_libs::axum::serve(listener, server).await.unwrap() });
    let client = Client::shared().unwrap();
    assert!(client.public.get(&url).send().await.is_err());
    let result = crate::features::services::feeds::fetch_text(&url, 64).await;
    task.abort();
    assert_eq!(result.unwrap(), "feed");
}

#[tokio::test]
async fn configured_bookmark_cannot_redirect_to_another_local_origin() {
    use plain_libs::axum::{Router, response::Redirect, routing::get};
    let other = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = format!("http://{}/", other.local_addr().unwrap());
    let server = Router::new().route("/", get(|| async { "<title>Other</title>" }));
    let second = tokio::spawn(async move { plain_libs::axum::serve(other, server).await.unwrap() });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/", listener.local_addr().unwrap());
    let redirect = Router::new().route(
        "/",
        get(move || async move { Redirect::temporary(&target) }),
    );
    let first =
        tokio::spawn(async move { plain_libs::axum::serve(listener, redirect).await.unwrap() });
    let result = crate::features::services::bookmarks::fetch_page_metadata(&url).await;
    first.abort();
    second.abort();
    assert!(result.err().unwrap().to_string().contains("disallowed address"));
}
