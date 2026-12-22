//! Outbound HTTP(S) fetches of untrusted URLs (feeds, feed/bookmark assets,
//! chat link previews) with SSRF protection.
//!
//! Each hop resolves the host, rejects the request when any resolved address
//! is loopback, private, link-local, unique-local, multicast, unspecified or
//! otherwise non-public, pins the connection to the validated address (no
//! second DNS lookup, so no rebinding window), disables proxies and automatic
//! redirects, and re-validates every redirect target before following it.

use plain_libs::anyhow::{Result, anyhow, bail};
use plain_libs::protocols::http_client;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// Maximum redirects followed manually.
pub const MAX_REDIRECTS: usize = 5;

/// Whether `ip` is a public unicast address that untrusted URLs may reach.
pub fn is_public_address(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => is_public_v4(ip),
        IpAddr::V6(ip) => is_public_v6(ip),
    }
}

fn is_public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_unspecified()
        || a == 0
        // 100.64.0.0/10 shared address space (CGNAT)
        || (a == 100 && (64..=127).contains(&b))
        // 192.0.0.0/24 IETF protocol assignments, 192.0.2.0/24 TEST-NET-1
        || (a == 192 && b == 0 && (c == 0 || c == 2))
        // 198.18.0.0/15 benchmarking
        || (a == 198 && (b == 18 || b == 19))
        // 198.51.100.0/24 TEST-NET-2, 203.0.113.0/24 TEST-NET-3
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113)
        // 240.0.0.0/4 reserved
        || a >= 240)
}

fn is_public_v6(ip: Ipv6Addr) -> bool {
    let segments = ip.segments();
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_unique_local()
        || ip.is_unicast_link_local()
        || ip.is_multicast()
        // Deprecated IPv4-compatible form ::a.b.c.d
        || segments[..6].iter().all(|segment| *segment == 0)
        // 2001:db8::/32 documentation
        || (segments[0] == 0x2001 && segments[1] == 0x0db8))
}

fn allow_loopback_fixtures() -> bool {
    cfg!(any(test, feature = "test-seams"))
}

fn address_allowed(ip: IpAddr) -> bool {
    is_public_address(ip) || (allow_loopback_fixtures() && ip.to_canonical().is_loopback())
}

/// Validate scheme, credentials and literal-IP hosts of `url` without DNS.
pub fn validate_url(url: &http_client::Url) -> Result<()> {
    validate_url_with(url, allow_loopback_fixtures())
}

fn validate_url_with(url: &http_client::Url, allow_loopback: bool) -> Result<()> {
    if !matches!(url.scheme(), "http" | "https") {
        bail!("outbound URL scheme is not allowed");
    }
    if !url.username().is_empty() || url.password().is_some() {
        bail!("outbound URL credentials are not allowed");
    }
    let Some(host) = url.host_str() else {
        bail!("outbound URL has no host");
    };
    let host = host.trim_matches(['[', ']']);
    if host.is_empty() {
        bail!("outbound URL has no host");
    }
    if let Ok(ip) = host.parse::<IpAddr>()
        && !(is_public_address(ip) || (allow_loopback && ip.to_canonical().is_loopback()))
    {
        bail!("outbound URL targets a non-public address");
    }
    let lowered = host.trim_end_matches('.').to_ascii_lowercase();
    if !allow_loopback && (lowered == "localhost" || lowered.ends_with(".localhost")) {
        bail!("outbound URL targets a non-public address");
    }
    Ok(())
}

/// Strict (production) literal validation, independent of test fixtures.
#[cfg(test)]
pub fn validate_url_strict(url: &http_client::Url) -> Result<()> {
    validate_url_with(url, false)
}

#[cfg(test)]
pub fn redirect_target_strict(
    base: &http_client::Url,
    location: &str,
) -> Result<http_client::Url> {
    redirect_target_with(base, location, false)
}

async fn resolve_pinned(url: &http_client::Url) -> Result<SocketAddr> {
    validate_url(url)?;
    let host = url
        .host_str()
        .ok_or_else(|| anyhow!("outbound URL has no host"))?
        .trim_matches(['[', ']'])
        .to_owned();
    let port = url
        .port_or_known_default()
        .ok_or_else(|| anyhow!("outbound URL has no port"))?;
    let addresses: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), port))
        .await
        .map_err(|error| anyhow!("DNS: {error}"))?
        .collect();
    if addresses.is_empty() {
        bail!("DNS: no addresses for outbound host");
    }
    if addresses.iter().any(|address| !address_allowed(address.ip())) {
        bail!("outbound host resolves to a non-public address");
    }
    Ok(addresses[0])
}

fn is_redirect(status: http_client::StatusCode) -> bool {
    matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308)
}

/// GET `url` with SSRF checks on the initial URL and on every redirect hop.
/// `configure` customizes each per-hop client (timeouts, user agent).
pub async fn get(
    url: &str,
    configure: impl Fn(http_client::ClientBuilder) -> http_client::ClientBuilder,
) -> Result<http_client::Response> {
    get_with_fallback(url, None, configure).await
}

async fn get_with_fallback(
    url: &str,
    fallback: Option<&http_client::Client>,
    configure: impl Fn(http_client::ClientBuilder) -> http_client::ClientBuilder,
) -> Result<http_client::Response> {
    let mut current = http_client::Url::parse(url).map_err(|error| anyhow!("invalid URL: {error}"))?;
    for _ in 0..=MAX_REDIRECTS {
        let pinned = match resolve_pinned(&current).await {
            Ok(pinned) => Some(pinned),
            Err(error) => {
                // Test fixtures use names such as `fixture.example` that only
                // the injected test client's custom resolver knows.
                if allow_loopback_fixtures() && fallback.is_some() && validate_url(&current).is_ok() {
                    None
                } else {
                    return Err(error);
                }
            }
        };
        let response = match (pinned, fallback) {
            (None, Some(client)) => client.get(current.clone()).send().await?,
            (pinned, _) => {
                let mut builder = http_client::builder()
                    .no_proxy()
                    .redirect(http_client::redirect::Policy::none());
                if let Some(address) = pinned {
                    builder = builder.resolve(
                        current.host_str().unwrap_or_default().trim_matches(['[', ']']),
                        address,
                    );
                }
                configure(builder).build()?.get(current.clone()).send().await?
            }
        };
        if !is_redirect(response.status()) {
            return Ok(response);
        }
        let Some(location) = response
            .headers()
            .get(http_client::header::LOCATION)
            .and_then(|value| value.to_str().ok())
        else {
            return Ok(response);
        };
        current = redirect_target(&current, location)?;
    }
    bail!("too many redirects")
}

/// Like [`get`], but lets unit-test fixtures serve from a custom client.
pub async fn get_with_client(
    client: &http_client::Client,
    url: &str,
    configure: impl Fn(http_client::ClientBuilder) -> http_client::ClientBuilder,
) -> Result<http_client::Response> {
    get_with_fallback(url, Some(client), configure).await
}

/// Resolve a redirect `Location` against `base` and validate it (no DNS).
pub fn redirect_target(base: &http_client::Url, location: &str) -> Result<http_client::Url> {
    redirect_target_with(base, location, allow_loopback_fixtures())
}

fn redirect_target_with(
    base: &http_client::Url,
    location: &str,
    allow_loopback: bool,
) -> Result<http_client::Url> {
    let next = base
        .join(location)
        .map_err(|error| anyhow!("invalid redirect target: {error}"))?;
    validate_url_with(&next, allow_loopback)?;
    Ok(next)
}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/infrastructure/protocols/outbound_fetch.rs"]
mod tests;
