#[cfg(not(target_os = "android"))]
use crate::features::services::casting::dlna_sender_runtime::acquire_permission;
#[cfg(not(target_os = "android"))]
use crate::features::services::casting::dlna_sender_runtime::release_permission;
use crate::runtime::Runtime as CoreRuntime;
use std::sync::atomic::Ordering;

fn active_port(state: &CoreRuntime) -> Option<u16> {
    if *state.stop.borrow() || !state.peer_status.public_active.load(Ordering::SeqCst) {
        return None;
    }
    u16::try_from(state.http_server.snapshot().http_port)
        .ok()
        .filter(|port| *port > 0)
}

pub async fn stop_locked(state: &CoreRuntime) {
    state.dlna.stop().await;
    state.dlna.set_retrying(false).await;
    #[cfg(not(target_os = "android"))]
    release_permission(state, &state.cast.receiver_lease).await;
}

async fn start_locked(state: &CoreRuntime, port: u16) -> Result<(), String> {
    let result: Result<(), String> = async {
        #[cfg(not(target_os = "android"))]
        acquire_permission(state, &state.cast.receiver_lease).await?;
        if active_port(state) != Some(port) {
            #[cfg(not(target_os = "android"))]
            release_permission(state, &state.cast.receiver_lease).await;
            return Err("Public HTTP listener changed".into());
        }
        #[cfg(not(target_os = "android"))]
        if state.dlna.is_running() && state.dlna.state.read().await.port != port {
            stop_locked(state).await;
            acquire_permission(state, &state.cast.receiver_lease).await?;
        }
        state.dlna.start(port).await;
        if !state.dlna.is_running() {
            #[cfg(not(target_os = "android"))]
            release_permission(state, &state.cast.receiver_lease).await;
            return Err(state.dlna.state.read().await.start_error.clone());
        }
        Ok(())
    }
    .await;
    if let Err(error) = &result {
        state.dlna.set_start_error(error.clone()).await;
    }
    result
}

pub(super) async fn reconcile_locked(state: &CoreRuntime, enabled: bool) -> Result<(), String> {
    if *state.stop.borrow() {
        return Err("Core stopped".into());
    }
    if enabled && crate::features::prefs::dlna::enabled(&state.prefs) {
        if let Some(port) = active_port(state) {
            #[cfg(target_os = "android")]
            if state.dlna.is_running() {
                if state.dlna.state.read().await.port == port {
                    return Ok(());
                }
                stop_locked(state).await;
            }
            return start_locked(state, port).await;
        }
    }
    let renderer = state.dlna.state.read().await;
    let needs_stop = renderer.is_running
        || !renderer.media_uri.is_empty()
        || renderer.pending_cast_request.is_some()
        || renderer.is_retrying
        || !renderer.start_error.is_empty();
    drop(renderer);
    #[cfg(not(target_os = "android"))]
    let needs_stop = needs_stop || state.cast.receiver_lease.lock().unwrap().is_some();
    if needs_stop {
        stop_locked(state).await;
    }
    Ok(())
}

#[cfg(not(target_os = "android"))]
pub async fn reconcile(state: &CoreRuntime) -> Result<(), String> {
    let _operation = state.cast.receiver_operations.lock().await;
    reconcile_locked(state, true).await
}

#[cfg(not(target_os = "android"))]
pub async fn retry_locked(state: &CoreRuntime) -> Result<(), String> {
    if !crate::features::prefs::dlna::enabled(&state.prefs) {
        return Err("DLNA receiver is disabled".into());
    }
    let port = active_port(state).ok_or("Public HTTP server is not running")?;
    stop_locked(state).await;
    state.dlna.set_retrying(true).await;
    let result = start_locked(state, port).await;
    state.dlna.set_retrying(false).await;
    result
}

#[cfg(not(target_os = "android"))]
pub async fn host_connected(state: CoreRuntime, generation: u64) {
    if !crate::features::prefs::dlna::enabled(&state.prefs) {
        return;
    }
    let _operation = state.cast.receiver_operations.lock().await;
    if *state.stop.borrow() || !state.host.is_current(generation) {
        return;
    }
    if let Err(error) = reconcile_locked(&state, true).await {
        log::warn!("DLNA receiver host recovery: {error}");
    }
}

#[cfg(test)]
#[path = "../../../../../../tests/plain-rs/unit/features/services/casting/receiver/lifecycle.rs"]
mod tests;
