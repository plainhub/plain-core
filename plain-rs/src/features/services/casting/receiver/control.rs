use crate::features::prefs::pref_keys::{DLNA_ALLOWED_SENDERS, DLNA_DENIED_SENDERS};
use crate::features::services::casting::receiver::renderer_state::DlnaRendererState;
use crate::runtime::Runtime as CoreRuntime;
use serde::Deserialize;
use plain_libs::serde_json::{Value, json};

pub fn snapshot(state: &DlnaRendererState) -> Value {
    json!({
        "version": state.version,
        "isRunning": state.is_running,
        "isRetrying": state.is_retrying,
        "mediaUri": state.media_uri,
        "mediaTitle": state.media_title,
        "mediaAlbumArtUri": state.media_album_art_uri,
        "mediaType": state.media_type,
        "playbackState": state.playback_state,
        "port": state.port,
        "currentPositionMs": state.current_position_ms,
        "durationMs": state.duration_ms,
        "seekTargetMs": state.seek_target_ms,
        "pendingCastRequest": state.pending_cast_request,
        "startError": state.start_error,
    })
}

pub fn emit(state: &CoreRuntime, renderer: &DlnaRendererState) {
    if state
        .host
        .notify("dlnaRendererChanged", snapshot(renderer))
        .is_err()
    {
        state.host.invalidate("dlnaRendererRefresh");
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "SCREAMING_SNAKE_CASE", deny_unknown_fields)]
pub enum Request {
    #[cfg(not(target_os = "android"))]
    Retry {},
    #[cfg(target_os = "android")]
    Reconcile { enabled: bool },
    Snapshot {},
    Rules {},
    RemoveRule { ip: String, allowed: bool },
    Accept { remember: bool },
    Reject { remember: bool },
}

pub async fn execute(state: &CoreRuntime, request: Request) -> Result<Value, String> {
    let mut stopped = state.stop.clone();
    if *stopped.borrow_and_update() {
        return Err("Core stopped".into());
    }
    let _guard = state.cast.receiver_operations.lock().await;
    let engine = &state.dlna;
    match request {
        Request::Rules {} => Ok(rules(state)),
        Request::RemoveRule { ip, allowed } => {
            crate::features::prefs::dlna::remove_sender(
                &state.prefs,
                if allowed {
                    DLNA_ALLOWED_SENDERS
                } else {
                    DLNA_DENIED_SENDERS
                },
                &ip,
            );
            Ok(rules(state))
        }
        #[cfg(not(target_os = "android"))]
        Request::Retry {} => {
            crate::features::services::casting::receiver::lifecycle::retry_locked(state).await?;
            Ok(snapshot(&engine.snapshot().await))
        }
        #[cfg(target_os = "android")]
        Request::Reconcile { enabled } => {
            super::lifecycle::reconcile_locked(state, enabled).await?;
            Ok(snapshot(&engine.snapshot().await))
        }
        Request::Snapshot {} => Ok(snapshot(&engine.snapshot().await)),
        Request::Accept { remember } => {
            let before = engine.snapshot().await.pending_cast_request;
            engine.accept_cast(remember, &state.prefs).await;
            let after = engine.snapshot().await;
            if before.is_some() {
                emit(state, &after);
            }
            Ok(snapshot(&after))
        }
        Request::Reject { remember } => {
            let before = engine.snapshot().await.pending_cast_request;
            engine.reject_cast(remember, &state.prefs).await;
            let after = engine.snapshot().await;
            if before.is_some() {
                emit(state, &after);
            }
            Ok(snapshot(&after))
        }
    }
}

pub fn follow_changes(state: &CoreRuntime) {
    let mut changes = state.dlna.changes();
    let state = state.clone();
    tokio::spawn(async move {
        let mut stop = state.stop.clone();
        loop {
            if *stop.borrow() {
                break;
            }
            tokio::select! {
                _ = stop.changed() => break,
                result = changes.recv() => {
                    if matches!(result, Err(tokio::sync::broadcast::error::RecvError::Closed)) { break; }
                    let renderer = state.dlna.snapshot().await;
                    emit(&state, &renderer);
                }
            }
        }
    });
}

fn rules(state: &CoreRuntime) -> Value {
    let entries = |key| {
        crate::features::prefs::dlna::senders(&state.prefs, key)
            .into_iter()
            .map(|entry| {
                let (ip, name) = crate::features::prefs::dlna::decode_sender_entry(&entry);
                json!({"ip":ip,"name":name})
            })
            .collect::<Vec<_>>()
    };
    json!({"allowed":entries(DLNA_ALLOWED_SENDERS),"denied":entries(DLNA_DENIED_SENDERS)})
}

#[cfg(test)]
#[path = "../../../../../../tests/plain-rs/unit/features/services/casting/receiver/control.rs"]
mod tests;
