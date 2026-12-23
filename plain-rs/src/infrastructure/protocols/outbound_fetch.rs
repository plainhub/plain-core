use plain_libs::anyhow::{Result, anyhow, bail};
use plain_libs::protocols::http_client;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Maximum redirects followed manually.
const MAX_REDIRECTS: usize = 5;

/// Whether `ip` is a public unicast address that untrusted URLs may reach.
fn is_public_address(ip: IpAddr) -> bool {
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

fn configured_address(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || is_public_v4(v4),
        IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local() || is_public_v6(v6),
    }
}

fn configured_dns_address(ip: IpAddr) -> bool {
    // VPNs can resolve configured hostnames to Fake-IP addresses in 198.18.0.0/15.
    configured_address(ip)
        || matches!(ip.to_canonical(), IpAddr::V4(v4) if matches!(v4.octets(), [198, 18 | 19, _, _]))
}

fn validate_url(url: &http_client::Url, configured: bool) -> Result<()> {
    if !matches!(url.scheme(), "http" | "https") {
        bail!("outbound URL scheme is not allowed");
    }
    if !url.username().is_empty() || url.password().is_some() {
        bail!("outbound URL credentials are not allowed");
    }
    let host = url
        .host_str()
        .ok_or_else(|| anyhow!("outbound URL has no host"))?;
    let host = host.trim_matches(['[', ']']).trim_end_matches('.');
    if !configured && (host == "localhost" || host.ends_with(".localhost")) {
        bail!("outbound URL targets a non-public address");
    }
    let allowed = if configured {
        configured_address
    } else {
        is_public_address
    };
    if let Ok(ip) = host.parse::<IpAddr>()
        && !allowed(ip)
    {
        bail!("outbound URL targets a disallowed address");
    }
    Ok(())
}

pub(crate) async fn get_asset(
    url: &str,
    source: Option<&str>,
    seconds: u64,
) -> Result<http_client::Response> {
    Client::shared()?
        .get(
            url,
            source,
            std::time::Duration::from_secs(seconds),
            "PlainHub",
        )
        .await
}

pub(crate) struct Client {
    public: http_client::Client,
    configured: http_client::Client,
}

impl Client {
    pub(crate) fn shared() -> Result<&'static Self> {
        static CLIENT: std::sync::OnceLock<Result<Client>> = std::sync::OnceLock::new();
        CLIENT
            .get_or_init(|| Self::new(http_client::builder()))
            .as_ref()
            .map_err(|e| anyhow!("{e}"))
    }

    pub(crate) fn new(public: http_client::ClientBuilder) -> Result<Self> {
        let build = |builder: http_client::ClientBuilder, allowed| {
            builder
                .no_proxy()
                .redirect(http_client::redirect::Policy::none())
                .dns_filter(allowed)
                .build()
        };
        Ok(Self {
            public: build(public, is_public_address)?,
            configured: build(http_client::builder(), configured_dns_address)?,
        })
    }

    pub(crate) async fn get(
        &self,
        url: &str,
        source: Option<&str>,
        timeout: std::time::Duration,
        user_agent: &str,
    ) -> Result<http_client::Response> {
        let mut current = http_client::Url::parse(url)?;
        let mut origin = source
            .map(http_client::Url::parse)
            .transpose()?
            .map(|u| u.origin());
        let deadline = tokio::time::Instant::now() + timeout;
        for _ in 0..=MAX_REDIRECTS {
            if origin
                .as_ref()
                .is_some_and(|allowed| *allowed != current.origin())
            {
                origin = None;
            }
            let client = if origin.is_some() {
                &self.configured
            } else {
                &self.public
            };
            validate_url(&current, origin.is_some())?;
            let response = client
                .get(current.clone())
                .header(http_client::header::USER_AGENT, user_agent)
                .timeout(deadline.saturating_duration_since(tokio::time::Instant::now()))
                .send()
                .await?;
            if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
                return Ok(response);
            }
            let Some(location) = response.headers().get(http_client::header::LOCATION) else {
                return Ok(response);
            };
            current = current.join(location.to_str()?)?;
        }
        bail!("too many redirects")
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/infrastructure/protocols/outbound_fetch.rs"]
mod tests;
