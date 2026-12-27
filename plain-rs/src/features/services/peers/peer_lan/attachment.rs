use super::{CoreRuntime, limited};
use crate::features::{access_error::AccessErrorCode, chat::enums::PeerStatus};
use crate::{
    features::services::peers::{
        managed_resources::{ROUTE_LIFETIME, decode_pin, pinned_client, recovery::tls_rejection},
        peer_address,
    },
    infrastructure::{db::DPeer, signature::SignaturePurpose},
};
use plain_libs::{
    anyhow::{Result, anyhow, ensure},
    protocols::http_client::{Client, RequestBuilder, Response, Url},
    serde_json::json,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

pub(super) type RouteSlot = Arc<tokio::sync::Mutex<Option<Arc<Route>>>>;

pub(super) struct Route {
    peer: DPeer,
    base: Url,
    pin: [u8; 32],
    client: Client,
    expires: Instant,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Proof {
    tls_certificate_sha256: String,
    tls_certificate_signature: String,
}

async fn verified_pin(state: &CoreRuntime, peer: &DPeer, base: &Url) -> Result<[u8; 32]> {
    let response = state
        .lan
        .client
        .post(base.join("/init")?)
        .header(
            "c-id",
            state
                .native_client_id()
                .map_err(plain_libs::anyhow::Error::msg)?,
        )
        .timeout(Duration::from_secs(5))
        .send()
        .await?;
    ensure!(
        response.status().is_success(),
        "Peer init HTTP {}",
        response.status()
    );
    let bytes = limited(response, 8192)
        .await
        .map_err(|error| anyhow!("Incomplete peer TLS proof: {error}"))?;
    let proof: Proof = plain_libs::serde_json::from_slice(&bytes)?;
    let pin = decode_pin(&proof.tls_certificate_sha256)?;
    let message = json!([
        SignaturePurpose::PeerTlsCertificate,
        proof.tls_certificate_sha256
    ])
    .to_string();
    ensure!(
        plain_libs::crypto::ed25519_verify(
            &peer.public_key,
            message.as_bytes(),
            &proof.tls_certificate_signature
        ),
        "Invalid peer TLS signature"
    );
    Ok(pin)
}

pub async fn get_attachment(
    state: &CoreRuntime,
    peer: &DPeer,
    channel: &str,
    headers_timeout: Duration,
    request: impl Fn(&Client, &Url) -> Result<RequestBuilder>,
) -> Result<Response> {
    if peer.public_key.is_empty()
        || !(peer.is_paired() || (peer.status == PeerStatus::Channel && !channel.is_empty()))
    {
        state.lan.attachments.lock().unwrap().remove(&peer.id);
        return Err(anyhow!("Attachment peer unavailable"));
    }
    let address = peer.base_url().ok_or_else(|| anyhow!("No peer address"))?;
    let base = Url::parse(&address)?;
    let slot = state
        .lan
        .attachments
        .lock()
        .unwrap()
        .entry(peer.id.clone())
        .or_default()
        .clone();
    let mut retry = false;
    loop {
        let mut cached = slot.lock().await;
        let previous = cached.take().filter(|route| {
            route.base == base
                && route.peer.ip == peer.ip
                && route.peer.port == peer.port
                && peer_address::same_identity(&route.peer, peer)
        });
        let (route, reused) = match previous {
            Some(route) if route.expires > Instant::now() => (route, true),
            previous => {
                let pin = match verified_pin(state, peer, &base).await {
                    Err(error) if retry => return Err(anyhow!("Peer TLS renewal failed: {error}")),
                    result => result?,
                };
                let client = match previous {
                    Some(route) if route.pin == pin => route.client.clone(),
                    _ => pinned_client(pin)?,
                };
                let route = Arc::new(Route {
                    peer: peer.clone(),
                    base: base.clone(),
                    pin,
                    client,
                    expires: Instant::now() + ROUTE_LIFETIME,
                });
                (route, false)
            }
        };
        let current = peer_address::current(&state.db, &peer.id, peer)
            .map_err(|_| AccessErrorCode::Forbidden)?;
        ensure!(
            current.base_url().as_deref() == Some(address.as_str()),
            AccessErrorCode::Forbidden
        );
        *cached = Some(route.clone());
        drop(cached);
        let outgoing = request(&route.client, &route.base)?;
        let result = tokio::time::timeout(headers_timeout, outgoing.send())
            .await?
            .map_err(Into::into);
        if !result.as_ref().is_err_and(tls_rejection) {
            return result;
        }
        let mut cached = slot.lock().await;
        if cached
            .as_ref()
            .is_some_and(|entry| Arc::ptr_eq(entry, &route))
        {
            *cached = None;
        }
        if !reused || retry {
            return result;
        }
        retry = true;
    }
}
