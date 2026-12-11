use super::{
    pairing::{self, Device},
    pairing_confirmation::{chat_key, save_peer, verification_code},
    pairing_error::PairingFailure,
    pairing_runtime::{self, local_device},
};
use crate::features::{
    discovery::{
        nearby_devices::{Device as NearbyDevice, ScannedQr},
        nearby_http, nearby_wire::Message, pairing_code,
    },
    peers::pairing::{
        peer_store::{self, Facts}, prefer_sender_ip,
        protocol::{PairingAccept, PairingRequest},
        security::{same_public_key, verify_reject},
        sessions::{RESPONSE_TIMEOUT, Target},
    },
    prefs::security::signing_keypair,
};
use crate::infrastructure::{signature::SignaturePurpose, transport::lan};
use crate::runtime::Runtime;
use hmac::{Hmac, KeyInit, Mac};
use plain_libs::anyhow::{Result, ensure};
use plain_libs::{
    crypto::ed25519_verify,
    utils::{base64::base64_encode, uuid::Uuid},
};
use serde::Serialize;
use std::{net::IpAddr, sync::Mutex, time::Instant};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Display {
    pub payload: String,
    pub request_id: String,
}

#[derive(Default)]
pub(super) struct DisplayedQr(Mutex<Option<(String, Instant)>>);

impl DisplayedQr {
    pub(super) fn active(&self) -> Option<(String, Instant)> {
        self.0.lock().unwrap().as_ref()
            .filter(|(_, started)| started.elapsed() < RESPONSE_TIMEOUT)
            .cloned()
    }
}

pub(super) fn response_input(request: &PairingRequest, response: &PairingAccept, sender_id: &str) -> Vec<u8> {
    let mut mac = Hmac::<sha2_mac::Sha256>::new_from_slice(request.payload.signature.as_bytes()).unwrap();
    mac.update(
        plain_libs::serde_json::json!(["qr-pair-accept", sender_id, response.signature_data()])
            .to_string()
            .as_bytes(),
    );
    plain_libs::serde_json::json!([SignaturePurpose::QrPairAccept, base64_encode(&mac.finalize().into_bytes())])
        .to_string()
        .into_bytes()
}

pub async fn display(state: &Runtime) -> Result<Display> {
    let id = state.native_client_id().map_err(plain_libs::anyhow::Error::msg)?;
    let mut device = local_device(state).await?;
    device.ips.retain(|ip| {
        ip.parse::<IpAddr>().is_ok_and(|ip| !ip.is_loopback() && !ip.is_unspecified())
    });
    ensure!(device.port != 0 && !device.ips.is_empty(), "Reachable pairing address and active listener required");
    create_display(state, id, device)
}

pub fn create_display(state: &Runtime, id: String, device: Device) -> Result<Display> {
    let key = signing_keypair(&state.prefs)?;
    let payload = pairing_code::format(&pairing_code::Payload {
        device_id: id,
        ips: device.ips,
        port: device.port,
        signature_public_key_fingerprint: pairing_code::fingerprint(key[32..].try_into().unwrap()),
    })?;
    let request_id = Uuid::new_v4().into_string();
    let _commit = state.pairing_runtime.commit.lock().unwrap();
    *state.pairing_runtime.displayed_qr.0.lock().unwrap() = Some((request_id.clone(), Instant::now()));
    Ok(Display { payload, request_id })
}

pub(super) async fn receive(state: &Runtime, request: PairingRequest) -> Result<Message> {
    ensure!(request.payload.port != 0 && !request.payload.from_name.trim().is_empty(), "Invalid pairing device");
    let peer_id = &request.from_id;
    let signature = &request.payload.signature;
    let (mut replies, started) = {
        let _commit = state.pairing_runtime.commit.lock().unwrap();
        let (qr_id, started) = state.pairing_runtime.displayed_qr.active().ok_or(PairingFailure::Timeout)?;
        let (replies, is_new) = state.pairing_runtime.confirmations.register_qr(state, &request, &qr_id)?;
        if is_new {
            ensure!(state.pairing.receive(&request), "Pairing request superseded");
            super::pairing_confirmation::publish(state, request.clone())?;
        }
        (replies, started)
    };
    let remaining = RESPONSE_TIMEOUT.saturating_sub(started.elapsed());
    let mut stop = state.stop.clone();
    let response = tokio::select! {
        response = tokio::time::timeout(remaining, replies.wait_for(Option::is_some)) => {
            response.map_err(|_| PairingFailure::Timeout).and_then(|value| {
                value.map_err(|_| PairingFailure::Canceled).map(|value| value.clone().unwrap())
            })
        }
        _ = stop.changed() => Err(PairingFailure::Canceled),
    };
    state.pairing.take_incoming(peer_id, signature);
    Ok(response?.into())
}

pub(super) async fn respond(
    state: &Runtime,
    peer_id: &str,
    nearby: Option<&NearbyDevice>,
    qr: &ScannedQr,
) -> Result<()> {
    let interfaces = lan::local_interfaces();
    let (address, port) = nearby
        .filter(|device| {
            device.port != 0 && device.discovery_methods.iter().any(|method| method.is_lan())
        })
        .map(|device| (lan::best(&device.ips, &interfaces), device.port))
        .filter(|(address, _)| !address.is_empty())
        .unwrap_or_else(|| (lan::best_host(&qr.ips, &interfaces), qr.port));
    ensure!(!address.is_empty(), "No reachable pairing address");
    let target = Target {
        device_id: peer_id.into(),
        device_name: address.clone(),
        device_ip: address.clone(),
        device_port: port,
        device_public_key: qr.fingerprint.clone(),
    };
    let previous = crate::infrastructure::db::chat_store::peers::get(&state.db, peer_id)?;
    if let Some(peer) = previous.as_ref().filter(|peer| !peer.public_key.is_empty()) {
        let key = peer_store::signature_key(&peer.public_key)?;
        ensure!(same_public_key(&pairing_code::fingerprint(&key), &target.device_public_key), PairingFailure::PeerIdentityChanged);
    }
    let device = local_device(state).await?;
    ensure!(device.port != 0, "Active listener required");
    let (request, key) = pairing::request(&state.prefs, device, &target)?;
    pairing_runtime::event(
        state, crate::features::chat::events::WS_PAIRING_STARTED,
        plain_libs::serde_json::json!({
            "deviceId":target.device_id, "deviceName":target.device_name,
            "verificationCode":verification_code(&request)
        }),
    );
    let message = Message::PairRequest(request.payload.clone());
    let response = nearby_http::exchange(&address, port, &message, &request.from_id, RESPONSE_TIMEOUT).await?;
    let response = match response {
        Message::PairingAccept(value) => value,
        Message::PairingReject(value) => {
            ensure!(value.request_id == request.payload.request_id(), "Wrong pairing response");
            if let Some(peer) = previous.as_ref().filter(|peer| !peer.public_key.is_empty()) {
                ensure!(verify_reject(&value, &peer.public_key), "Invalid pairing rejection");
            }
            return Err(PairingFailure::Rejected.into());
        }
        _ => plain_libs::anyhow::bail!("Invalid pairing response"),
    };
    let public_key = response.signature_public_key.as_deref().unwrap_or_default();
    let public = peer_store::signature_key(public_key)?;
    ensure!(
        response.request_id == request.payload.request_id()
            && same_public_key(&pairing_code::fingerprint(&public), &target.device_public_key)
            && response.port != 0
            && response.has_kem_ciphertext()
            && response.from_name.as_deref().is_some_and(|name| !name.trim().is_empty())
            && ed25519_verify(public_key, &response_input(&request, &response, peer_id), &response.signature),
        "Invalid pairing response"
    );
    let shared = key.decapsulate(&response.kem_ciphertext)?;
    let _commit = state.pairing_runtime.commit.lock().unwrap();
    ensure!(
        state.pairing_runtime.attempts.contains(peer_id),
        PairingFailure::Canceled
    );
    save_peer(
        state,
        Facts {
            id: peer_id.into(),
            name: response.from_name.clone().unwrap_or_default(),
            ip: prefer_sender_ip(&response.ips, &address),
            port: response.port,
            device_type: response.device_type,
            key: base64_encode(&chat_key(shared.as_ref(), &request, &response)),
            public_key: public_key.to_owned(),
            encryption_public_key: response.encryption_public_key.clone(),
        },
        previous.as_ref().map(|p| p.public_key.as_str()),
        &address,
        None,
    )?;
    state.nearby_devices.finish_qr_pairing(peer_id, qr);
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/discovery/pairing_qr.rs"]
mod tests;
