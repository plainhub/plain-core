use crate::features::peers::pairing::security::same_public_key;
use crate::features::peers::pairing::protocol::{PairingAccept, PairingReject, PairingReply};
use crate::features::peers::pairing::protocol::{PairingRequest, PairingRequestPayload};
use crate::features::peers::pairing::security;
use crate::features::prefs::Prefs;
use crate::features::prefs::security::signing_keypair;
use plain_libs::anyhow::{Result, bail};
use plain_libs::crypto::ml_kem::{self, PairingKey, SharedSecret};
use serde::Deserialize;
use plain_libs::serde_json::{Value, json};
#[derive(Deserialize)]
pub struct Device {
    pub name: String,
    pub port: u16,
    pub device_type: crate::features::chat::enums::DeviceType,
    pub ips: Vec<String>,
    pub aware_supported: bool,
    pub remote_access: bool,
}
fn actor(prefs: &Prefs) -> Result<String> {
    prefs
        .get::<String>(crate::features::prefs::pref_keys::CLIENT_ID)?
        .filter(|s| !s.is_empty())
        .ok_or_else(|| plain_libs::anyhow::anyhow!("Missing pairing identity"))
}
pub(super) fn request(
    prefs: &Prefs,
    device: Device,
    target: &Target,
 ) -> Result<(PairingRequest, PairingKey)> {
    let kp = signing_keypair(prefs)?;
    let kem_key = PairingKey::generate()?;
    let mut request = PairingRequest {
        to_id: target.device_id.clone(),
        target_public_key: target.device_public_key.clone(),
        from_id: actor(prefs)?,
        from_ip: String::new(),
        payload: PairingRequestPayload {
            from_name: device.name,
            port: device.port,
            device_type: device.device_type,
            kem_public_key: kem_key.public_key()?,
            signature_public_key: plain_libs::utils::base64::base64_encode(&kp[32..]),
            encryption_public_key: plain_libs::utils::base64::base64_encode(
                &crate::features::prefs::security::encryption_public_key(prefs)?,
            ),
            timestamp: plain_libs::utils::dbtime::try_now_millis()? as i64,
            ips: device.ips,
            signature: String::new(),
            aware_supported: device.aware_supported,
            remote_access: device.remote_access,
        },
    };
    request.payload.signature =
        plain_libs::crypto::ed25519_sign(&kp, request.signature_data().as_bytes());
    if !security::verify_request(&request) {
        bail!("Invalid pairing signing identity");
    }
    Ok((request, kem_key))
}
pub(super) fn response(
    prefs: &Prefs,
    request: PairingRequest,
    accepted: bool,
    device: Device,
) -> Result<Option<(PairingReply, Option<SharedSecret>)>> {
    response_for(prefs, request, accepted, device, false)
}

pub(super) fn response_for_qr(
    prefs: &Prefs,
    request: PairingRequest,
    accepted: bool,
    device: Device,
) -> Result<Option<(PairingReply, Option<SharedSecret>)>> {
    response_for(prefs, request, accepted, device, true)
}

fn response_for(
    prefs: &Prefs,
    request: PairingRequest,
    accepted: bool,
    device: Device,
    qr: bool,
) -> Result<Option<(PairingReply, Option<SharedSecret>)>> {
    if !security::verify_request(&request) {
        return Ok(None);
    }
    let kp = signing_keypair(prefs)?;
    let public: &[u8; 32] = kp[32..].try_into().unwrap();
    let local_key = plain_libs::utils::base64::base64_encode(public);
    let target_key = if qr {
        crate::features::discovery::pairing_code::fingerprint(public)
    } else {
        local_key.clone()
    };
    plain_libs::anyhow::ensure!(
        request.to_id == actor(prefs)?
            && same_public_key(&request.target_public_key, &target_key),
        "Pairing target identity mismatch"
    );
    if !accepted {
        let mut reply = PairingReject { request_id: request.payload.request_id(), signature: String::new() };
        reply.signature = plain_libs::crypto::ed25519_sign(&kp, reply.signature_data().as_bytes());
        return Ok(Some((PairingReply::Reject(reply), None)));
    }
    let (kem_ciphertext, shared) = ml_kem::encapsulate(&request.payload.kem_public_key)?;
    let mut response = PairingAccept {
        request_id: request.payload.request_id(),
        signature_public_key: qr.then_some(local_key),
        encryption_public_key: plain_libs::utils::base64::base64_encode(
            &crate::features::prefs::security::encryption_public_key(prefs)?,
        ),
        from_name: qr.then_some(device.name),
        port: device.port,
        device_type: device.device_type,
        kem_ciphertext,
        ips: device.ips,
        signature: String::new(),
        aware_supported: device.aware_supported,
    };
    let signed = if qr {
        super::pairing_qr::response_input(&request, &response, &request.to_id)
    } else {
        response.signature_data().into_bytes()
    };
    response.signature = plain_libs::crypto::ed25519_sign(&kp, &signed);
    Ok(Some((PairingReply::Accept(response), Some(shared))))
}
use crate::features::peers::pairing::protocol::PairingCancel;
use crate::features::peers::pairing::sessions::Sessions;
use crate::features::peers::pairing::sessions::Target;
#[cfg(test)]
pub fn start(prefs: &Prefs, sessions: &Sessions, target: Target, device: Device) -> Result<Value> {
    start_generation(prefs, sessions, target, device, None)
}
pub fn start_generation(
    prefs: &Prefs,
    sessions: &Sessions,
    target: Target,
    device: Device,
    generation: Option<String>,
) -> Result<Value> {
    if target.device_id.is_empty() {
        bail!("Missing pairing target");
    }
    let (request, kem_key) = request(prefs, device, &target)?;
    let ticket = match generation {
        Some(generation) => sessions.start_generation(target, kem_key, generation),
        None => sessions.start(target, kem_key),
    };
    let ticket = sessions
        .bind_request(
            &ticket.target.device_id,
            &ticket.generation,
            &request.payload.signature,
        )
        .ok_or_else(|| plain_libs::anyhow::anyhow!("Pairing replaced"))?;
    Ok(json!({"request":request,"ticket":ticket}))
}
pub fn cancel(
    prefs: &Prefs,
    sessions: &Sessions,
    id: &str,
    generation: Option<&str>,
) -> Result<Value> {
    let from_id = actor(prefs)?;
    let Some(ticket) = sessions.cancel(id, generation) else {
        return Ok(Value::Null);
    };
    let keypair = signing_keypair(prefs)?;
    let mut cancel = PairingCancel {
        from_id,
        to_id: id.into(),
        request_signature: ticket.request_signature.clone(),
        signature_public_key: plain_libs::utils::base64::base64_encode(&keypair[32..]),
        timestamp: plain_libs::utils::dbtime::try_now_millis()? as i64,
        signature: String::new(),
    };
    cancel.signature =
        plain_libs::crypto::ed25519_sign(&keypair, cancel.signature_data().as_bytes());
    Ok(json!({"ticket":ticket,"cancel":cancel}))
}
#[cfg(test)]
pub fn receive_request(sessions: &Sessions, request: &PairingRequest) -> Option<bool> {
    security::verify_request(request).then(|| sessions.receive(request))
}
pub fn receive_cancel(prefs: &Prefs, sessions: &Sessions, cancel: PairingCancel) -> Result<Value> {
    if !security::verify_cancel(&cancel, &actor(prefs)?) {
        return Ok(Value::Null);
    }
    Ok(plain_libs::serde_json::to_value(sessions.receive_cancel(&cancel))?)
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/discovery/pairing.rs"]
mod tests;
