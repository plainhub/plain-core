//! BLE scan orchestration — Rust owns the scan session.
//!
//! The App remains the GATT radio driver (Android/iOS have no Rust BLE stack),
//! but everything above the radio now lives here:
//!
//! ```text
//! App scan loop:  for each advertisement -> bleScans.seen(client_id)
//! Rust:            Step::Read  -> enqueue (scan, client_id, generation)
//! Rust worker:     pop -> host.call("bleScanRead", {clientId, scan})
//!                       -> bleScans.reply(...)  (identity-checked)
//!                       -> nearby_devices::Context::seen(...)
//!                       -> update the nearby device cache
//! ```
//!
//! The App's scan loop therefore never decides *when* to do a GATT read and
//! never touches the discovered-device list. It only feeds advertised clientIds
//! and answers `bleScanRead` when asked.
//!
//! Reads run on a single worker so the BLE radio is driven by one GATT session
//! at a time. `bleScanRead` can block up to the GATT timeout (~120s), which is
//! far longer than the local `chat/nearby` HTTP client's 30s budget — hence
//! reads are decoupled from the `seen` request that schedules them.

use crate::features::discovery::nearby_devices::Device;
use crate::features::discovery::nearby_devices::DiscoveryMethod;
use crate::features::discovery::nearby_scan::Step;
use crate::features::discovery::nearby_wire::DiscoverReply;
use crate::features::services::discovery::nearby_devices::Context;
use crate::infrastructure::db::now_iso;
use crate::runtime::Runtime as CoreRuntime;
use plain_libs::serde_json::json;
use std::sync::Mutex;
use tokio::sync::Notify;

/// One pending GATT read: which scan session and which device.
#[derive(Clone)]
struct Pending {
    scan: String,
    client_id: String,
    generation: String,
}

/// Serial GATT-read work queue. A single worker drains it so the radio is never
/// driven by two concurrent GATT sessions.
#[derive(Default)]
pub struct Runtime {
    queue: Mutex<Vec<Pending>>,
    wake: Notify,
}

impl Runtime {
    /// Records that the scan state machine wants a GATT read for this device
    /// and wakes the worker. Safe to call from the synchronous `seen` request.
    fn schedule(&self, pending: Pending) {
        self.queue.lock().unwrap().push(pending);
        self.wake.notify_one();
    }

    fn take(&self) -> Option<Pending> {
        let mut queue = self.queue.lock().unwrap();
        if queue.is_empty() {
            return None;
        }
        Some(queue.remove(0))
    }
}

/// Handles the `ScanSeen` request from the App scan loop.
///
/// Returns the same step the App already understands, so the existing
/// `chat/nearby` contract is unchanged. The only behavioural change is that a
/// `Read` step now also schedules the GATT read on the Rust worker; the App no
/// longer performs the read itself.
pub async fn seen(state: &CoreRuntime, id: &str, client_id: &str) -> plain_libs::anyhow::Result<Step> {
    let step = state.ble_scans.seen(id, client_id)?;
    match &step {
        Step::Read { generation } => state.ble_scan.schedule(Pending {
            scan: id.to_string(),
            client_id: client_id.to_string(),
            generation: generation.clone(),
        }),
        Step::Emit { reply } => publish(state, reply.clone(), false),
        Step::Wait => {}
    }
    Ok(step)
}

async fn run(state: CoreRuntime, pending: Pending) {
    if *state.stop.borrow() {
        return;
    }
    let Some(owner) =
        state
            .ble_scans
            .pending_owner(&pending.scan, &pending.client_id, &pending.generation)
    else {
        return;
    };
    let result = read_payload(&state, owner, &pending.client_id).await;
    if *state.stop.borrow() || !state.host.is_current(owner) {
        return;
    }
    let payload = match result {
        Ok(payload) => payload,
        Err(error) => {
            log::debug!("bleScanRead {} failed: {error}", pending.client_id);
            None
        }
    };
    let reply = match state.ble_scans.reply(
        &pending.scan,
        &pending.client_id,
        &pending.generation,
        payload.as_deref(),
    ) {
        Ok(Some(reply)) => reply,
        Ok(None) => return,
        Err(error) => {
            log::debug!("ble scan reply {} rejected: {error}", pending.client_id);
            return;
        }
    };
    publish(&state, reply, true);
}

fn publish(state: &CoreRuntime, reply: DiscoverReply, fresh: bool) {
    let device = Device {
        id: reply.id,
        name: reply.name,
        ips: reply.ips,
        port: reply.port,
        device_type: reply.device_type,
        version: reply.version,
        platform: reply.platform,
        last_seen_at: now_iso(),
        remote_access: reply.remote_access,
        signature_public_key: reply.signature_public_key,
        discovery_methods: vec![DiscoveryMethod::Ble],
    };
    let context = Context::from(state);
    let result = if fresh {
        context.seen(device, true, false).map(|_| ())
    } else {
        context.refresh_ble(device)
    };
    if let Err(error) = result {
        log::debug!("Publishing Bluetooth discovery failed: {error}");
    }
}

pub async fn read_payload(
    state: &CoreRuntime,
    owner: u64,
    client_id: &str,
) -> Result<Option<String>, String> {
    let request = crate::infrastructure::protocols::ble::nearby_message(
        &[],
        crate::features::discovery::nearby_wire::DISCOVER_REQUEST.as_bytes(),
    )
    .map_err(|error| error.to_string())?;
    let reply = state
        .host
        .call_current(
            owner,
            "bleScanRead",
            json!({
                "clientId": client_id,
                "request": plain_libs::utils::base64::base64_encode(&request),
            }),
        )
        .await?;
    Ok(reply
        .get("payload")
        .and_then(plain_libs::serde_json::Value::as_str)
        .map(str::to_owned))
}

/// The single serial read worker. Started once at server bring-up.
pub fn start(state: CoreRuntime) {
    tokio::spawn(work(state));
}

async fn work(state: CoreRuntime) {
    let mut stop = state.stop.clone();
    loop {
        if *stop.borrow() {
            break;
        }
        let operation = async {
            match state.ble_scan.take() {
                Some(pending) => run(state.clone(), pending).await,
                None => state.ble_scan.wake.notified().await,
            }
        };
        tokio::select! {
            biased;
            _ = stop.changed() => break,
            _ = operation => {},
        }
    }
    state.ble_scan.queue.lock().unwrap().clear();
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/discovery/ble_scan.rs"]
mod tests;
