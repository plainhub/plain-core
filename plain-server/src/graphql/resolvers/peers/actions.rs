use crate::server::ServerState;

fn changed(state: &ServerState, id: &str) {
    state.hardware_sharing.revoke(id);
    state.transport.forget(id);
    state.lan.forget(id);
    state.prewarmer.forget(id);
    if let Err(error) = state.peer_status.outgoing.reconnect(state) {
        log::warn!("Peer status reconnect after mutation: {error}");
    }
    plain_rs::features::services::peers::peer_transport::notify(state);
    plain_rs::features::services::peers::status_runtime::emit(state, id, false);
}

pub(crate) async fn remove(state: &ServerState, id: &str) -> plain_libs::anyhow::Result<bool> {
    let state = state.clone();
    let id = id.to_owned();
    let worker = state.clone();
    let changed = tokio::task::spawn_blocking(move || remove_record(&worker, &id)).await??;
    state.aware.refresh(&state).await?;
    Ok(changed)
}
fn remove_record(state: &ServerState, id: &str) -> plain_libs::anyhow::Result<bool> {
    let _commit = state.pairing_runtime.commit.lock().unwrap();
    state.pairing_runtime.attempts.cancel_peer(state, id);
    let removed = plain_rs::features::chat::attachments::app_file_store::chat_deletion::delete(
        &state.db,
        &state.directory,
        plain_rs::features::chat::attachments::app_file_store::chat_deletion::Selection::PeerRecord(
            id,
        ),
    )? != 0;
    if removed {
        changed(state, id);
        plain_rs::features::services::discovery::pairing_runtime::event(
            state,
            plain_rs::features::chat::events::WS_MESSAGE_DELETED,
            plain_libs::serde_json::json!(format!("peer:{id}")),
        );
    }
    Ok(removed)
}

pub(crate) async fn unpair(state: &ServerState, id: &str) -> plain_libs::anyhow::Result<bool> {
    let state = state.clone();
    let id = id.to_owned();
    let worker = state.clone();
    let changed = tokio::task::spawn_blocking(move || unpair_record(&worker, &id)).await??;
    state.aware.refresh(&state).await?;
    Ok(changed)
}
fn unpair_record(state: &ServerState, id: &str) -> plain_libs::anyhow::Result<bool> {
    let _commit = state.pairing_runtime.commit.lock().unwrap();
    state.pairing_runtime.attempts.cancel_peer(state, id);
    let changed_peer = plain_rs::infrastructure::db::chat_store::peers::unpair(&state.db, id)?;
    if changed_peer {
        changed(state, id);
    }
    Ok(changed_peer)
}

pub(crate) async fn update_address(
    state: &ServerState,
    id: &str,
    host: &str,
    port: i32,
) -> plain_libs::anyhow::Result<bool> {
    let (host, port) =
        plain_rs::features::services::discovery::pairing_attempts::normalize_address(host, port)?;
    let state = state.clone();
    let id = id.to_owned();
    tokio::task::spawn_blocking(move || {
        let _commit = state.pairing_runtime.commit.lock().unwrap();
        let updated = plain_rs::infrastructure::db::chat_store::peers::update_address(
            &state.db, &id, &host, port,
        )?;
        if updated {
            changed(&state, &id);
            let _ = state.events.send(
                plain_rs::infrastructure::events::WsEvent::broadcast(
                    plain_rs::features::chat::events::WS_PEER_UPDATED,
                    plain_libs::serde_json::json!({"id": id}).to_string(),
                ),
            );
        }
        Ok(updated)
    })
    .await?
}
