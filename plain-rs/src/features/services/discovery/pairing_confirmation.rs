use crate::features::peers::pairing::security::same_public_key;
use crate::features::services::discovery::pairing_error::PairingFailure;
use crate::features::peers::pairing::{
    peer_store::{self, Facts},
    prefer_sender_ip,
    protocol::{PairingAccept, PairingReply, PairingRequest},
    sessions::{RESPONSE_TIMEOUT, Target, Ticket},
};
use crate::features::services::discovery::{pairing, pairing_runtime};
use crate::runtime::Runtime as CoreRuntime;
use hmac::{Hmac, KeyInit, Mac};
use plain_libs::anyhow::{Result, ensure};
use plain_libs::utils::base64::base64_encode;
use sha2::{Digest, Sha256};
use tokio::sync::watch;
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Confirmations(Mutex<HashMap<String, Entry>>);
struct Entry {
    started: Instant,
    request: PairingRequest,
    previous_identity: Option<String>,
    phase: Phase,
}
enum Phase {
    Client {
        ticket: Ticket,
        pending: Option<(String, Facts)>,
        completed: bool,
    },
    Server {
        response: Option<PairingReply>,
        qr: Option<QrReply>,
    },
}
struct QrReply {
    display_id: String,
    sender: watch::Sender<Option<PairingReply>>,
}

fn derive(input: &[u8], salt: &[u8], info: &[u8]) -> [u8; 32] {
    let mut extract = Hmac::<sha2_mac::Sha256>::new_from_slice(salt).unwrap();
    extract.update(input);
    let mut expand =
        Hmac::<sha2_mac::Sha256>::new_from_slice(&extract.finalize().into_bytes()).unwrap();
    expand.update(info);
    expand.update(&[1]);
    expand.finalize().into_bytes().into()
}
pub(super) fn chat_key(
    shared: &[u8],
    request: &PairingRequest,
    response: &PairingAccept,
) -> [u8; 32] {
    let context = Sha256::digest(
        plain_libs::serde_json::json!([
            "pairing",
            request.signature_data(),
            request.payload.signature,
            response.signature_data(),
            response.signature
        ])
        .to_string()
        .as_bytes(),
    );
    derive(shared, &context, b"api")
}

pub(super) fn verification_code(request: &PairingRequest) -> String {
    let digest: [u8; 32] = Sha256::digest(request.payload.signature.as_bytes()).into();
    super::super::confirmation_channel::verification_code(&digest)
}

pub(super) fn save_peer(
    state: &CoreRuntime,
    facts: Facts,
    previous_identity: Option<&str>,
    ip: &str,
    request_id: Option<&str>,
) -> Result<()> {
    let peer = peer_store::save_confirmed(&state.db, facts, previous_identity, None)?;
    pairing_runtime::success(
        state,
        &plain_libs::serde_json::to_value(&peer)?,
        ip,
        request_id,
    );
    Ok(())
}

impl Confirmations {
    fn with<T>(&self, f: impl FnOnce(&mut HashMap<String, Entry>) -> Result<T>) -> Result<T> {
        let mut entries = self.0.lock().unwrap();
        entries.retain(|_, e| e.started.elapsed() < Duration::from_secs(610));
        f(&mut entries)
    }
    pub fn begin(
        &self,
        state: &CoreRuntime,
        request: &PairingRequest,
        ticket: &Ticket,
    ) -> Result<()> {
        let previous_identity =
            crate::infrastructure::db::chat_store::peers::get(&state.db, &ticket.target.device_id)?
                .map(|peer| peer.public_key);
        ensure!(
            previous_identity.as_deref().is_none_or(|key| {
                key.is_empty() || same_public_key(key, &ticket.target.device_public_key)
            }),
            "Pairing identity mismatch"
        );
        self.with(|entries| {
            ensure!(entries.len() < 128, "Pairing capacity exceeded");
            entries.insert(
                request.payload.request_id(),
                Entry {
                    started: Instant::now(),
                    request: request.clone(),
                    previous_identity,
                    phase: Phase::Client {
                        ticket: ticket.clone(),
                        pending: None,
                        completed: false,
                    },
                },
            );
            Ok(())
        })
    }
    pub fn register(&self, state: &CoreRuntime, request: &PairingRequest) -> Result<bool> {
        let previous_identity =
            crate::infrastructure::db::chat_store::peers::get(&state.db, &request.from_id)?
                .map(|p| p.public_key);
        ensure!(
            previous_identity.as_deref().is_none_or(|key| {
                key.is_empty() || same_public_key(key, &request.payload.signature_public_key)
            }),
            "Pairing identity mismatch"
        );
        self.with(|entries| {
            if entries.contains_key(&request.payload.request_id()) {
                return Ok(false);
            }
            ensure!(entries.len() < 128, "Pairing capacity exceeded");
            entries.insert(
                request.payload.request_id(),
                Entry {
                    started: Instant::now(),
                    request: request.clone(),
                    previous_identity,
                    phase: Phase::Server { response: None, qr: None },
                },
            );
            Ok(true)
        })
    }
    pub(super) fn register_qr(
        &self,
        state: &CoreRuntime,
        request: &PairingRequest,
        display_id: &str,
    ) -> Result<(watch::Receiver<Option<PairingReply>>, bool)> {
        let previous_identity =
            crate::infrastructure::db::chat_store::peers::get(&state.db, &request.from_id)?
                .map(|peer| peer.public_key);
        self.with(|entries| {
            let id = request.payload.request_id();
            if let Some(entry) = entries.get(&id) {
                ensure!(entry.request.signature_data() == request.signature_data(), "Pairing request changed");
                if let Phase::Server { qr: Some(qr), .. } = &entry.phase
                    && qr.display_id == display_id
                {
                    ensure!(
                        qr.sender.borrow().is_some() || qr.sender.receiver_count() == 0,
                        "Pairing request already waiting"
                    );
                    return Ok((qr.sender.subscribe(), false));
                }
                plain_libs::anyhow::bail!("Pairing request already used");
            }
            ensure!(entries.len() < 128, "Pairing capacity exceeded");
            let (sender, receiver) = watch::channel(None);
            entries.insert(id, Entry {
                started: Instant::now(),
                request: request.clone(),
                previous_identity,
                phase: Phase::Server {
                    response: None,
                    qr: Some(QrReply { display_id: display_id.to_owned(), sender }),
                },
            });
            Ok((receiver, true))
        })
    }

    pub fn awaiting_response(&self, state: &CoreRuntime, ticket: &Ticket) -> bool {
        if state
            .pairing
            .remaining_ms(&ticket.target.device_id, &ticket.generation)
            .is_none()
        {
            return false;
        }
        self.0
            .lock()
            .unwrap()
            .get(&crate::features::peers::pairing::protocol::request_id(
                &ticket.request_signature,
            ))
            .is_some_and(|e| {
                matches!(
                    e.phase,
                    Phase::Client {
                        completed: false,
                        ..
                    }
                )
            })
    }

    pub fn cached_response(&self, request: &PairingRequest) -> Result<Option<PairingReply>> {
        self.with(|entries| {
            Ok(entries
                .get(&request.payload.request_id())
                .filter(|e| e.request.signature_data() == request.signature_data())
                .and_then(|e| match &e.phase {
                    Phase::Server { response, qr: None } => response.clone(),
                    _ => None,
                }))
        })
    }
    pub fn respond(
        &self,
        state: &CoreRuntime,
        request: &PairingRequest,
        accepted: bool,
        device: pairing::Device,
    ) -> Result<(PairingReply, Option<Target>)> {
        let _commit = state.pairing_runtime.commit.lock().unwrap();
        self.with(|entries| {
            let e = entries
                .get_mut(&request.payload.request_id())
                .ok_or_else(|| plain_libs::anyhow::anyhow!("Pairing expired"))?;
            ensure!(e.started.elapsed() < RESPONSE_TIMEOUT, "Pairing expired");
            ensure!(
                e.request.signature_data() == request.signature_data(),
                "Pairing request changed"
            );
            let Phase::Server { response, qr } = &mut e.phase else {
                plain_libs::anyhow::bail!("Unexpected pairing role")
            };
            if let Some(reply) = response {
                return Ok((reply.clone(), qr.is_none().then(|| Target::from(&e.request))));
            }
            let target = state
                .pairing
                .incoming_target(&request.from_id, &request.payload.signature)
                .ok_or_else(|| {
                    plain_libs::anyhow::anyhow!("Pairing request expired or no longer available")
                })?;
            let (reply, shared) = if let Some(qr) = qr.as_ref() {
                ensure!(
                    state.pairing_runtime.displayed_qr.active().is_some_and(|(id, _)| id == qr.display_id)
                        && qr.sender.receiver_count() > 0,
                    "Pairing QR expired"
                );
                pairing::response_for_qr(&state.prefs, e.request.clone(), accepted, device)?
            } else {
                pairing::response(&state.prefs, e.request.clone(), accepted, device)?
            }.ok_or_else(|| plain_libs::anyhow::anyhow!("Invalid pairing request"))?;
            if let (PairingReply::Accept(accepted), Some(shared)) = (&reply, shared) {
                save_peer(
                    state,
                    Facts {
                        id: request.from_id.clone(),
                        name: request.payload.from_name.clone(),
                        ip: prefer_sender_ip(&request.payload.ips, &target.device_ip),
                        port: request.payload.port,
                        device_type: request.payload.device_type,
                        key: base64_encode(&chat_key(shared.as_ref(), &e.request, accepted)),
                        public_key: request.payload.signature_public_key.clone(),
                        encryption_public_key: request.payload.encryption_public_key.clone(),
                    },
                    e.previous_identity.as_deref(),
                    &target.device_ip,
                    qr.as_ref().map(|qr| qr.display_id.as_str()),
                )?;
            }
            *response = Some(reply.clone());
            state
                .pairing
                .take_incoming(&request.from_id, &request.payload.signature);
            if let Some(qr) = qr {
                qr.sender.send_replace(Some(reply.clone()));
                Ok((reply, None))
            } else {
                Ok((reply, Some(target)))
            }
        })
    }

    pub fn response(
        &self,
        state: &CoreRuntime,
        reply: &PairingReply,
        sender_ip: &str,
    ) -> Result<()> {
        let _commit = state.pairing_runtime.commit.lock().unwrap();
        self.with(|entries| {
            let e = entries
                .get_mut(reply.request_id())
                .ok_or_else(|| plain_libs::anyhow::anyhow!("Unknown pairing response"))?;
            let Phase::Client {
                ticket,
                pending,
                completed,
            } = &mut e.phase
            else {
                plain_libs::anyhow::bail!("Unexpected pairing role")
            };
            let public_key = &ticket.target.device_public_key;
            let valid = match reply {
                PairingReply::Accept(value) => {
                    value.signature_public_key.is_none()
                        && value.from_name.is_none()
                        && crate::features::peers::pairing::security::verify_accept(
                            value, public_key,
                        )
                }
                PairingReply::Reject(value) => {
                    crate::features::peers::pairing::security::verify_reject(value, public_key)
                }
            };
            ensure!(valid, "Pairing identity mismatch");
            if *completed {
                return Ok(());
            }
            ensure!(
                e.started.elapsed() < RESPONSE_TIMEOUT
                    && state
                        .pairing
                        .remaining_ms(&ticket.target.device_id, &ticket.generation)
                        .is_some(),
                "Pairing expired or canceled"
            );
            let response = match reply {
                PairingReply::Reject(_) => {
                    ensure!(pending.is_none(), "Pairing response changed");
                    state
                        .pairing
                        .cancel(&ticket.target.device_id, Some(&ticket.generation));
                    *completed = true;
                    pairing_runtime::failed(
                        state,
                        &ticket.target,
                        PairingFailure::Rejected,
                        Some(&ticket.generation),
                    );
                    return Ok(());
                }
                PairingReply::Accept(value) => value,
            };
            if let Some((signature, _)) = pending {
                ensure!(*signature == response.signature, "Pairing response changed");
            } else {
                let shared = state
                    .pairing
                    .shared_key(
                        &ticket.target.device_id,
                        &ticket.request_signature,
                        &response.kem_ciphertext,
                    )
                    .ok_or_else(|| plain_libs::anyhow::anyhow!("Invalid pairing key"))?;
                *pending = Some((
                    response.signature.clone(),
                    Facts {
                        id: ticket.target.device_id.clone(),
                        name: ticket.target.device_name.clone(),
                        ip: prefer_sender_ip(&response.ips, sender_ip),
                        port: response.port,
                        device_type: response.device_type,
                        key: base64_encode(&chat_key(shared.as_ref(), &e.request, response)),
                        public_key: public_key.to_owned(),
                        encryption_public_key: response.encryption_public_key.clone(),
                    },
                ));
            }
            Self::commit_client(state, e)
        })
    }

    fn commit_client(state: &CoreRuntime, e: &mut Entry) -> Result<()> {
        let Phase::Client {
            ticket,
            pending,
            completed,
        } = &mut e.phase
        else {
            plain_libs::anyhow::bail!("Unexpected pairing role")
        };
        if *completed {
            return Ok(());
        }
        ensure!(
            e.started.elapsed() < RESPONSE_TIMEOUT
                && state
                    .pairing
                    .remaining_ms(&ticket.target.device_id, &ticket.generation)
                    .is_some(),
            "Pairing expired or canceled"
        );
        let (_, facts) = pending
            .as_ref()
            .ok_or_else(|| plain_libs::anyhow::anyhow!("Pairing response required"))?;
        save_peer(
            state,
            facts.clone(),
            e.previous_identity.as_deref(),
            &ticket.target.device_ip,
            None,
        )?;
        *pending = None;
        *completed = true;
        state.pairing.take_response(
            &ticket.target.device_id,
            Some(&ticket.generation),
            &ticket.request_signature,
        );

        Ok(())
    }
}

pub async fn respond(state: &CoreRuntime, peer_id: &str, accepted: bool, local: bool) -> Result<()> {
    if state
        .pairing_runtime
        .attempts
        .awaiting_confirmation(peer_id)
    {
        if accepted {
            return state.pairing_runtime.attempts.confirm(peer_id);
        }
        super::pairing_attempts::cancel(state, peer_id).await?;
        return Ok(());
    }
    let request = state.pairing_runtime.confirmations.with(|entries| {
        Ok(entries
            .values()
            .find(|e| {
                e.request.from_id == peer_id
                    && matches!(e.phase, Phase::Server { .. })
                    && state
                        .pairing
                        .incoming_target(peer_id, &e.request.payload.signature)
                        .is_some()
            })
            .map(|entry| {
                ensure!(
                    local || !matches!(entry.phase, Phase::Server { qr: Some(_), .. }),
                    "QR pairing requires local confirmation"
                );
                Ok(entry.request.clone())
            })
            .transpose()?)
    })?;
    match request {
        Some(request) => pairing_runtime::respond_device(state, request, accepted).await.map(|_| ()),
        None if !accepted => Ok(()),
        None => plain_libs::anyhow::bail!("Pairing expired"),
    }
}

pub fn publish_notice(
    state: &CoreRuntime,
    peer_id: &str,
    name: &str,
    address: &str,
    device_type: crate::features::chat::enums::DeviceType,
    code: &str,
    identity_changed: bool,
) {
    pairing_runtime::event(
        state,
        crate::features::chat::events::WS_PAIRING_REQUESTED,
        plain_libs::serde_json::json!({"fromId":peer_id,"fromName":name,"fromIp":address,"deviceType":device_type,
            "verificationCode":code,"identityChanged":identity_changed}),
    );
}

pub fn publish(state: &CoreRuntime, request: PairingRequest) -> Result<()> {
    let changed = crate::infrastructure::db::chat_store::peers::get(&state.db, &request.from_id)?
        .is_some_and(|p| !same_public_key(&p.public_key, &request.payload.signature_public_key));
    publish_notice(
        state,
        &request.from_id,
        &request.payload.from_name,
        &request.from_ip,
        request.payload.device_type,
        &verification_code(&request),
        changed,
    );
    Ok(())
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/discovery/pairing_confirmation.rs"]
mod tests;
