use super::{managed_resources::recovery::tls_rejection, peer_address, peer_http, peer_lan};
use crate::features::services::peers::peer_transport::Pending;
use crate::infrastructure::transport::router::Outcome;
use crate::infrastructure::transport::router::TransportType;
use crate::runtime::Runtime as CoreRuntime;
use futures_util::StreamExt;
use plain_libs::anyhow::{Result, ensure};
use plain_libs::protocols::http_client;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

pub struct Task {
    pub id: String,
    pub file_id: String,
    pub channel_id: String,
    pub peer: crate::infrastructure::db::DPeer,
    pub total: u64,
    pub generation: String,
}

pub async fn run(
    state: &CoreRuntime,
    task: &Task,
    path: &str,
    attempt: crate::infrastructure::transport::router::Attempt,
) -> Result<()> {
    let peer = crate::features::services::peers::peer_address::current_identity(
        &state.db,
        &task.peer.id,
        &task.peer,
    )?;
    let file_id = task.file_id.as_str();
    let mut available = vec![TransportType::Lan];
    available.extend(
        crate::features::services::peers::peer_transport::capabilities(&state.host)
            .await
            .map_err(plain_libs::anyhow::Error::msg)?
            .into_iter()
            .filter(|kind| *kind != TransportType::Lan),
    );
    let current_peer = crate::features::services::peers::peer_address::current_identity(
        &state.db, &peer.id, &peer,
    )?;
    let step = state
        .transport
        .begin_with_attempt(&current_peer, &available, attempt)?;
    let ticket = step.ticket.ok_or_else(|| {
        plain_libs::anyhow::anyhow!(step.error.unwrap_or_else(|| "No peer transport".into()))
    })?;
    let mut pending = Pending {
        state,
        router: &state.transport,
        ticket,
    };
    let permit = state.lan.capacity.clone().acquire_owned().await?;
    let actor = state.native_client_id().map_err(plain_libs::anyhow::Error::msg)?;
    let mut file = open_ticket(path).await?;
    let mut bytes = 0u64;
    loop {
        crate::features::services::peers::peer_transport::notify(state);
        let peer = crate::features::services::peers::peer_address::current_identity(
            &state.db, &peer.id, &peer,
        )?;
        let unavailable = match pending.ticket.transport {
            TransportType::Lan => {
                let response = peer_lan::get_attachment(
                    state,
                    &peer,
                    &task.channel_id,
                    Duration::from_secs(10),
                    |client, base| {
                        let mut request = client.get(base.join(&peer_address::download_target(file_id))?);
                        for (name, value) in peer_http::identity_headers(&actor, &task.channel_id) {
                            request = request.header(name, value);
                        }
                        Ok(request)
                    },
                )
                .await;
                match response {
                    Ok(response) if response.status().is_success() => {
                        state
                            .transport
                            .finish(&pending.ticket, Outcome::Connected)?;
                        let mut chunks = response.bytes_stream();
                        while let Some(chunk) = chunks.next().await {
                            write(state, task, &mut file, &mut bytes, &chunk?).await?;
                        }
                        None
                    }
                    Ok(response) => Some(format!("Peer HTTP {}", response.status())),
                    Err(error)
                        if !tls_rejection(&error)
                            && (error.is::<http_client::Error>()
                                || error.is::<tokio::time::error::Elapsed>()) =>
                    {
                        Some(error.to_string())
                    }
                    Err(error) => return Err(error),
                }
            }
            TransportType::Aware => {
                let path = super::peer_address::download_target(file_id);
                let response = tokio::time::timeout(
                    Duration::from_secs(15),
                    crate::features::services::peers::peer_sdk::aware(
                        state,
                        &peer,
                        "GET",
                        &path,
                        &task.channel_id,
                        vec![],
                    ),
                )
                .await;
                match response {
                    Ok(Ok(response)) if (200..300).contains(&response.status) => {
                        state
                            .transport
                            .finish(&pending.ticket, Outcome::Connected)?;
                        let _lease = response.lease;
                        let mut chunks =
                            crate::features::services::peers::peer_lan::incoming_chunks(
                                response.body,
                            );
                        while let Some(chunk) =
                            tokio::time::timeout(Duration::from_secs(30), chunks.next()).await?
                        {
                            write(state, task, &mut file, &mut bytes, &chunk?).await?;
                        }
                        None
                    }
                    Ok(Ok(response)) => Some(format!("Peer HTTP {}", response.status)),
                    Ok(Err(crate::features::services::peers::peer_lan::Failure::Unavailable(
                        error,
                    ))) => Some(error),
                    Ok(Err(crate::features::services::peers::peer_lan::Failure::Fatal(error))) => {
                        return Err(plain_libs::anyhow::anyhow!(error));
                    }
                    Err(error) => Some(error.to_string()),
                }
            }
            TransportType::Ble => {
                const CHUNK_BYTES: u64 = 8192;
                let connection = if peer.is_paired() {
                    let key = peer.chat_key().map_err(|e| plain_libs::anyhow::anyhow!(e))?;
                    let signing_key = crate::features::prefs::security::signing_keypair(&state.prefs)?;
                    let dispatch = crate::infrastructure::transport::contract::PeerDispatch {
                        peer: &peer, client_id: &actor, channel_id: "", key: &key, signing_key: &signing_key,
                    };
                    super::peer_sdk::ble_authenticate_link(state, &dispatch).await.map_err(|error| {
                        match error {
                            super::peer_lan::Failure::Fatal(message) | super::peer_lan::Failure::Unavailable(message) => plain_libs::anyhow::anyhow!(message),
                        }
                    })?
                } else { None };
                let path = super::peer_address::download_target(file_id);
                loop {
                    crate::features::services::peers::peer_address::current_identity(
                        &state.db, &peer.id, &peer,
                    )?;
                    let offset = bytes;
                    let end = offset.saturating_add(CHUNK_BYTES - 1);
                    let request = crate::infrastructure::protocols::ble::HttpRequest::new(
                        "GET", path.as_str(), Vec::new(),
                    ).header("range", format!("bytes={offset}-{end}"));
                    let (wire, key) = super::peer_http::prepare(state, &peer, &actor, &task.channel_id, request)?;
                    let binding = crate::infrastructure::transport::http_response::Context::new(&wire);
                    let response = state.ble_transport.exchange_bound(state, &peer.id, wire, connection.as_ref()).await?;
                    let plaintext = binding.decrypt_with_aad(&key, &response)
                        .ok_or_else(|| plain_libs::anyhow::anyhow!("Invalid encrypted HTTP reply"))?;
                    let reply = crate::infrastructure::protocols::ble::HttpResponse::decode(&plaintext)?;
                    let expected_len = (task.total - offset).min(CHUNK_BYTES);
                    let mut ranges = reply.headers.iter().filter(|(name, _)| name == "content-range")
                        .map(|(_, value)| value.as_slice());
                    let range = ranges.next();
                    ensure!(ranges.next().is_none(), "Duplicate Content-Range");
                    if expected_len == 0 {
                        ensure!(
                            reply.status == 200 && reply.body.is_empty() && range.is_none(),
                            "Invalid empty file response"
                        );
                        break;
                    }
                    ensure!(reply.status == 206, "BLE file HTTP failure");
                    let last = offset + (expected_len - 1);
                    let expected_range = format!("bytes {offset}-{last}/{}", task.total);
                    ensure!(range == Some(expected_range.as_bytes()) && reply.body.len() as u64 == expected_len,
                        "Invalid BLE file range");
                    write(state, task, &mut file, &mut bytes, reply.body).await?;
                    if bytes == task.total {
                        break;
                    }
                }
                state
                    .transport
                    .finish(&pending.ticket, Outcome::Connected)?;
                None
            }
        };
        match unavailable {
            None => break,
            Some(error) => {
                let step = state
                    .transport
                    .finish(&pending.ticket, Outcome::Unavailable { error })?;
                pending.ticket = step.ticket.ok_or_else(|| {
                    plain_libs::anyhow::anyhow!(
                        step.error.unwrap_or_else(|| "Peer unavailable".into())
                    )
                })?;
            }
        }
    }
    ensure!(bytes == task.total, "Attachment byte count mismatch");
    crate::features::services::peers::peer_address::current_identity(&state.db, &peer.id, &peer)?;
    file.flush().await?;
    file.sync_all().await?;
    drop(file);
    drop(permit);
    Ok(())
}
async fn write(
    state: &CoreRuntime,
    task: &Task,
    file: &mut tokio::fs::File,
    bytes: &mut u64,
    chunk: &[u8],
) -> Result<()> {
    *bytes = bytes
        .checked_add(chunk.len() as u64)
        .ok_or_else(|| plain_libs::anyhow::anyhow!("Attachment size overflow"))?;
    ensure!(*bytes <= task.total, "Attachment exceeds declared size");
    file.write_all(chunk).await?;
    state
        .downloads
        .progress(&task.id, &task.generation, *bytes)?;
    Ok(())
}

async fn open_ticket(path: &str) -> std::io::Result<tokio::fs::File> {
    tokio::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(path)
        .await
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/peers/peer_download.rs"]
mod tests;
