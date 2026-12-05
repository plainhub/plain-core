//! Peer authentication for HTTP reads whose transport needs an encrypted reply.
use crate::features::chat::channels::state::require_joined;
use crate::features::prefs::security;
use crate::infrastructure::db::{DPeer, chat_store::peers};
use crate::infrastructure::protocols::ble::HttpRequest;
use crate::infrastructure::transport::{auth, contract::PeerDispatch};
use crate::runtime::Runtime;
use plain_libs::anyhow::{Result, anyhow, ensure};

pub(super) fn identity_headers<'a>(
    actor: &'a str,
    channel: &'a str,
) -> impl Iterator<Item = (&'static str, &'a str)> {
    std::iter::once(("c-id", actor)).chain((!channel.is_empty()).then_some(("c-cid", channel)))
}

pub(super) fn prepare(
    state: &Runtime,
    peer: &DPeer,
    actor: &str,
    channel: &str,
    mut request: HttpRequest,
) -> Result<(Vec<u8>, [u8; 32])> {
    ensure!(request.body.is_empty(), "Expected an HTTP read");
    for (name, value) in identity_headers(actor, channel) {
        request = request.header(name, value);
    }
    let key = peer.outgoing_key(channel).map_err(|e| anyhow!(e))?;
    if channel.is_empty() {
        return Ok((request.encode()?, key));
    }
    require_joined(&state.db, channel, actor, &peer.id)?;
    let signing_key = security::signing_keypair(&state.prefs)?;
    let dispatch = PeerDispatch {
        peer,
        client_id: actor,
        channel_id: channel,
        key: &key,
        signing_key: &signing_key,
        message_id: None,
    };
    let (proof, reply_key) = dispatch
        .channel_proof(&request.encode_head()?)
        .map_err(|e| anyhow!(e))?;
    request.body = proof;
    Ok((request.encode()?, reply_key))
}

pub fn reply_key(state: &Runtime, request: &HttpRequest) -> Result<Vec<u8>> {
    let actor = std::str::from_utf8(request.header_value("c-id").unwrap_or_default())?;
    ensure!(!actor.is_empty(), "Missing peer ID");
    let channel = std::str::from_utf8(request.header_value("c-cid").unwrap_or_default())?;
    if channel.is_empty() {
        ensure!(request.body.is_empty(), "Unexpected peer request body");
        let peer = peers::get(&state.db, actor)?.ok_or_else(|| anyhow!("Unknown peer"))?;
        return Ok(peer.chat_key().map_err(|e| anyhow!(e))?.to_vec());
    }
    let recipient = state.native_client_id().map_err(|e| anyhow!(e))?;
    require_joined(&state.db, channel, actor, &recipient)?;
    let verified = auth::authenticate_bound(
        &state.db,
        &state.prefs,
        actor,
        channel,
        &request.body,
        &request.encode_head()?,
    )
    .map_err(|e| anyhow!(e.reason()))?;
    ensure!(verified.message_id.is_none(), "Unexpected delivery proof");
    Ok(verified.key)
}
