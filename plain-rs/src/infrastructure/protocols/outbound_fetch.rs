use plain_libs::anyhow::{Result, anyhow, bail};
use plain_libs::protocols::http_client;

/// Maximum redirects followed manually.
const MAX_REDIRECTS: usize = 5;

fn validate_url(url: &http_client::Url) -> Result<()> {
    if !matches!(url.scheme(), "http" | "https") {
        bail!("outbound URL scheme is not allowed");
    }
    if !url.username().is_empty() || url.password().is_some() {
        bail!("outbound URL credentials are not allowed");
    }
    if url.host_str().is_none() {
        bail!("outbound URL has no host");
    }
    Ok(())
}

pub(crate) async fn get_asset(url: &str, seconds: u64) -> Result<http_client::Response> {
    Client::shared()?
        .get(url, std::time::Duration::from_secs(seconds), "PlainHub")
        .await
}

pub(crate) struct Client(http_client::Client);

impl Client {
    pub(crate) fn shared() -> Result<&'static Self> {
        static CLIENT: std::sync::OnceLock<Result<Client>> = std::sync::OnceLock::new();
        CLIENT
            .get_or_init(|| Self::new(http_client::builder()))
            .as_ref()
            .map_err(|e| anyhow!("{e}"))
    }

    pub(crate) fn new(builder: http_client::ClientBuilder) -> Result<Self> {
        Ok(Self(
            builder
                .no_proxy()
                .redirect(http_client::redirect::Policy::none())
                .build()?,
        ))
    }

    pub(crate) async fn get(
        &self,
        url: &str,
        timeout: std::time::Duration,
        user_agent: &str,
    ) -> Result<http_client::Response> {
        let mut current = http_client::Url::parse(url)?;
        let deadline = tokio::time::Instant::now() + timeout;
        for _ in 0..=MAX_REDIRECTS {
            validate_url(&current)?;
            let response = self
                .0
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
