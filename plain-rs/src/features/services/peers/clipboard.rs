use crate::features::access::AccessFeature;
use crate::features::capability::Capability;
use crate::features::clipboard;
use crate::features::services::peers::management::{Identity, current_peer};
use crate::infrastructure::db::DPeer;
use crate::infrastructure::db::chat_store::peers;
use crate::infrastructure::events::WsEvent;
use crate::runtime::Runtime;
use plain_libs::anyhow::{Result, ensure};
use plain_libs::serde_json::json;
use tokio::sync::watch;

#[derive(serde::Deserialize)]
pub(crate) struct Change {
    pub text: String,
    pub sensitive: bool,
}

// A device with its own grant pushes directly; otherwise its paired manager may subscribe.
pub fn can_publish(state: &Runtime, peer_id: &str) -> Result<bool> {
    let Some(peer) = peers::get(&state.db, peer_id)? else {
        return Ok(false);
    };
    Ok(peer.is_paired()
        && !is_managed(&peer)
        && clipboard::sync::configured_direction(&state.prefs, peer_id)?
            .is_none_or(clipboard::sync::Direction::sends)
        && state
            .db
            .session_get(peer_id)?
            .is_some_and(|session| session.r#type == crate::features::sessions::SessionType::Login))
}

fn is_managed(peer: &DPeer) -> bool {
    peer.is_paired() && crate::features::sessions::token_key(&peer.token).is_ok()
}

pub(super) async fn push_local_changes(
    state: &Runtime,
    peer_id: &str,
    identity: &Identity,
    canceled: &watch::Receiver<bool>,
    mut changes: tokio::sync::broadcast::Receiver<WsEvent>,
) {
    let Ok(base) = identity.http_url() else {
        return;
    };
    let Ok(client_id) = state.native_client_id() else {
        return;
    };
    let key = plain_libs::utils::base64::base64_decode(&identity.token);
    loop {
        match changes.recv().await {
            Ok(event) if event.event_type == "CLIPBOARD_CHANGED" => {
                let result = async {
                    if !clipboard::sync::direction(&state.prefs, peer_id)?.sends()
                        || !peers::get(&state.db, peer_id)?.is_some_and(|peer| is_managed(&peer))
                        || !current_peer(state, peer_id, identity, canceled).await?
                        || !clipboard::sync::direction(&state.prefs, peer_id)?.sends()
                        || !crate::features::services::device::access::is_enabled(
                            &state.prefs,
                            &[AccessFeature::Clipboard],
                        )
                    {
                        return Ok(());
                    }
                    let change: Change = plain_libs::serde_json::from_str(&event.payload)?;
                    if change.sensitive {
                        return Ok(());
                    }
                    let data = super::management_http::query(
                        state,
                        &base,
                        &client_id,
                        &key,
                        json!({
                            "query": "mutation($text:String!){setClipboard(text:$text)}",
                            "variables": {"text": change.text},
                        }),
                        65536,
                    )
                    .await?;
                    ensure!(
                        data["setClipboard"].as_bool() == Some(true),
                        "Clipboard write failed"
                    );
                    Ok::<_, plain_libs::anyhow::Error>(())
                }
                .await;
                if let Err(error) = result {
                    log::debug!("Managed clipboard send failed: {error}");
                }
            }
            Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
        }
    }
}

pub(super) fn may_receive(state: &Runtime, peer_id: &str) -> Result<bool> {
    Ok(
        clipboard::sync::direction(&state.prefs, peer_id)?.receives()
            && crate::features::services::device::access::is_enabled(
                &state.prefs,
                &[AccessFeature::Clipboard],
            )
            && peers::get(&state.db, peer_id)?.is_some_and(|peer| is_managed(&peer)),
    )
}

pub(super) async fn receive(
    state: &Runtime,
    peer_id: &str,
    identity: &Identity,
    canceled: &watch::Receiver<bool>,
    change: Change,
) -> Result<()> {
    if change.sensitive || !may_receive(state, peer_id)? {
        return Ok(());
    }
    clipboard::validate_text(&change.text).map_err(plain_libs::anyhow::Error::msg)?;
    let Some(host_generation) = state.host.generation() else {
        return Ok(());
    };
    let capabilities = crate::features::services::capabilities::snapshot(&state.host).await?;
    if !capabilities.contains(&Capability::Clipboard)
        || !crate::features::services::device::access::granted(
            &state.host,
            &[AccessFeature::Clipboard],
        )
        .await?
        || !current_peer(state, peer_id, identity, canceled).await?
        || !may_receive(state, peer_id)?
    {
        return Ok(());
    }
    let _receipt = state.clipboard_writes.begin(&change.text);
    let written = state
        .host
        .call_current(
            host_generation,
            "systemSetClipboard",
            json!({"text":&change.text,"label":"","sensitive":false}),
        )
        .await
        .map_err(plain_libs::anyhow::Error::msg)?;
    ensure!(written.as_bool() == Some(true), "Clipboard write failed");
    crate::features::services::clipboard::record_write(
        &state.db,
        &state.host,
        &change.text,
        peer_id,
        "",
        false,
    )?;
    Ok(())
}
