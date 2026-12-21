use crate::infrastructure::db::key_blob;
use crate::infrastructure::db::DPeer;
use crate::infrastructure::db::chat_store::peers;
use crate::runtime::Runtime as CoreRuntime;
use futures_util::{SinkExt, StreamExt};
use plain_libs::anyhow::{Result, anyhow, ensure};
use plain_libs::protocols::http_client;
use plain_libs::rusqlite::OptionalExtension;
use plain_libs::tokio_tungstenite::tungstenite::Message;
use std::{collections::HashMap, sync::Mutex, time::Duration};
use tokio::{sync::watch, task::JoinHandle};

#[derive(Clone, PartialEq, Eq)]
pub struct Identity {
    pub url: String,
    pub token: String,
    pub ip: String,
    pub port: Option<u16>,
}

impl Identity {
    pub fn http_url(&self) -> Result<http_client::Url> {
        let mut url = http_client::Url::parse(&self.url)?;
        url.set_scheme("https")
            .map_err(|_| anyhow!("Invalid management address"))?;
        url.set_query(None);
        Ok(url)
    }
}

struct Worker {
    identity: Identity,
    cancel: watch::Sender<bool>,
    job: JoinHandle<()>,
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel.send_replace(true);
        self.job.abort();
    }
}

#[derive(Default)]
pub struct Runtime {
    coordinator: Mutex<Option<(watch::Sender<bool>, JoinHandle<()>)>>,
    pub notifications: crate::features::services::peers::notifications::Store,
    clipboard_delivery: Mutex<bool>,
}

impl Runtime {
    pub fn notify_clipboard_snapshot(
        &self,
        host: &crate::infrastructure::host::bridge::Host,
    ) -> Result<(), String> {
        let _delivery = self.clipboard_delivery.lock().unwrap();
        host.notify(
            "peerClipboardChanged",
            plain_libs::serde_json::json!({"peerIds":[],"refreshAll":true}),
        )
    }

    fn notify_clipboard(state: &CoreRuntime, peer_id: &str) {
        let mut recovering = state.management.clipboard_delivery.lock().unwrap();
        if let Err(error) = state.host.notify(
            "peerClipboardChanged",
            plain_libs::serde_json::json!({"peerIds":[peer_id],"refreshAll":false}),
        ) {
            log::warn!("Peer clipboard callback: {error}");
            if *recovering || !state.host.connected() {
                return;
            }
            *recovering = true;
            let state = state.clone();
            tokio::spawn(async move {
                let permit = state.host.reserve_callback().await;
                let mut recovering = state.management.clipboard_delivery.lock().unwrap();
                if let Ok(permit) = permit {
                    if let Err(error) = state.host.notify_reserved_callback(
                        "peerClipboardChanged",
                        plain_libs::serde_json::json!({"peerIds":[],"refreshAll":true}),
                        permit,
                    ) {
                        log::warn!("Peer clipboard recovery callback: {error}");
                    }
                }
                *recovering = false;
            });
        }
    }
    pub fn start(&self, state: CoreRuntime) -> Result<()> {
        let actor = state
            .native_client_id()
            .map_err(plain_libs::anyhow::Error::msg)?;
        let mut slot = self
            .coordinator
            .lock()
            .map_err(|_| anyhow!("Management runtime unavailable"))?;
        ensure!(slot.is_none(), "Management runtime already started");
        let mut changed = state.db.peer_changes();
        let mut network = state.network_revision.subscribe();
        let (cancel, mut canceled) = watch::channel(false);
        let coordinator = tokio::spawn(async move {
            let mut stop = state.stop.clone();
            let mut workers = HashMap::new();
            loop {
                if *stop.borrow() || *canceled.borrow() {
                    break;
                }
                let wanted = tokio::select! {
                    biased;
                    _ = stop.changed() => break,
                    _ = canceled.changed() => break,
                    wanted = desired(&state, &actor) => wanted,
                };
                let retry = match wanted {
                    Ok((peers, wanted)) => {
                        state
                            .management
                            .notifications
                            .reconcile(&peers, &wanted, &state.host);
                        reconcile(&state, &mut workers, wanted).await;
                        false
                    }
                    Err(error) => {
                        log::warn!("Management peer reconciliation: {error}");
                        true
                    }
                };
                let retry_delay = tokio::time::sleep(Duration::from_secs(5));
                tokio::pin!(retry_delay);
                let again = loop {
                    tokio::select! {
                        biased;
                        _ = stop.changed() => break false,
                        _ = canceled.changed() => break false,
                        result = changed.changed() => break result.is_ok(),
                        _ = &mut retry_delay, if retry => break true,
                        result = network.changed() => break result.is_ok(),
                    }
                };
                if !again {
                    break;
                }
            }
            retire(&mut workers).await;
        });
        *slot = Some((cancel, coordinator));
        Ok(())
    }

    pub async fn shutdown(&self) {
        let coordinator = self.coordinator.lock().unwrap().take();
        if let Some((cancel, coordinator)) = coordinator {
            cancel.send_replace(true);
            let _ = coordinator.await;
        }
    }
}

pub fn identity(peer: &DPeer, actor: &str, base: &str) -> Option<Identity> {
    if peer.id == actor
        || peer.port.is_none_or(|port| port == 0)
        || actor.is_empty()
        || plain_libs::utils::base64::base64_decode(&peer.token).len() != 32
    {
        return None;
    }
    let mut url = http_client::Url::parse(base).ok()?;
    if url.scheme() != "https" || url.host_str().is_none() {
        return None;
    }
    url.set_scheme("wss").ok()?;
    url.set_path("/");
    url.set_query(None);
    url.set_fragment(None);
    url.query_pairs_mut().append_pair("cid", actor);
    Some(Identity {
        url: url.to_string(),
        token: peer.token.clone(),
        ip: peer.ip.clone(),
        port: peer.port,
    })
}

async fn desired(
    state: &CoreRuntime,
    actor: &str,
) -> Result<(Vec<DPeer>, HashMap<String, Identity>)> {
    let state = state.clone();
    let actor = actor.to_owned();
    tokio::task::spawn_blocking(move || -> Result<(Vec<DPeer>, HashMap<String, Identity>)> {
        let peers = peers::all(&state.db)?;
        let wanted = peers
            .iter()
            .filter_map(|peer| {
                identity(peer, &actor, &peer.base_url().unwrap_or_default())
                    .map(|identity| (peer.id.clone(), identity))
            })
            .collect();
        Ok((peers, wanted))
    })
    .await?
}

async fn reconcile(
    state: &CoreRuntime,
    workers: &mut HashMap<String, Worker>,
    wanted: HashMap<String, Identity>,
) {
    let removed: Vec<_> = workers
        .iter()
        .filter(|(id, worker)| {
            worker.job.is_finished()
                || wanted
                    .get(*id)
                    .is_none_or(|identity| identity != &worker.identity)
        })
        .map(|(id, _)| id.clone())
        .collect();
    for id in removed {
        if let Some(mut worker) = workers.remove(&id) {
            worker.cancel.send_replace(true);
            worker.job.abort();
            let _ = (&mut worker.job).await;
        }
    }
    for (id, identity) in wanted {
        workers.entry(id.clone()).or_insert_with(|| {
            let (cancel, canceled) = watch::channel(false);
            let context = state.clone();
            let connection = identity.clone();
            let job = tokio::spawn(async move {
                run(context, id, connection, canceled).await;
            });
            Worker {
                identity,
                cancel,
                job,
            }
        });
    }
}

async fn retire(workers: &mut HashMap<String, Worker>) {
    for (_, mut worker) in workers.drain() {
        worker.cancel.send_replace(true);
        worker.job.abort();
        let _ = (&mut worker.job).await;
    }
}

async fn publish_clipboard_change(
    state: &CoreRuntime,
    peer_id: &str,
    identity: &Identity,
    canceled: &watch::Receiver<bool>,
) -> Result<bool> {
    let state = state.clone();
    let peer_id = peer_id.to_owned();
    let identity = identity.clone();
    let canceled = canceled.clone();
    tokio::task::spawn_blocking(move || {
        state.db.with_conn(|connection| -> Result<bool> {
            if !current(connection, &state, &peer_id, &identity, &canceled)? {
                return Ok(false);
            }
            Runtime::notify_clipboard(&state, &peer_id);
            Ok(true)
        })
    })
    .await?
}

pub fn current(
    connection: &plain_libs::rusqlite::Connection,
    state: &CoreRuntime,
    peer_id: &str,
    identity: &Identity,
    canceled: &watch::Receiver<bool>,
) -> Result<bool> {
    let current = connection
        .query_row(
            "SELECT manage_token,ip,port FROM peers WHERE id=?1",
            [peer_id],
            |row| {
                Ok((
                    key_blob::read_optional(row, 0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<u16>>(2)?,
                ))
            },
        )
        .optional()?;
    Ok(!*canceled.borrow()
        && !*state.stop.borrow()
        && current.as_ref().is_some_and(|(token, ip, port)| {
            token == &identity.token && ip == &identity.ip && port == &identity.port
        }))
}

pub async fn current_peer(
    state: &CoreRuntime,
    peer_id: &str,
    identity: &Identity,
    canceled: &watch::Receiver<bool>,
) -> Result<bool> {
    let (state, peer_id, identity, canceled) = (
        state.clone(),
        peer_id.to_owned(),
        identity.clone(),
        canceled.clone(),
    );
    tokio::task::spawn_blocking(move || {
        state
            .db
            .with_conn(|connection| current(connection, &state, &peer_id, &identity, &canceled))
    })
    .await?
}

pub fn next_delay(delay: Duration) -> Duration {
    (delay * 2).min(Duration::from_secs(30))
}

pub async fn refresh_data(
    state: &CoreRuntime,
    id: &str,
    identity: &Identity,
    canceled: &watch::Receiver<bool>,
) -> Result<()> {
    let app =
        match crate::features::services::peers::metadata::refresh(state, id, identity, canceled)
            .await
        {
            Ok(Some(app)) => Ok(app),
            Ok(None) => return Ok(()),
            Err(error) => Err(error),
        };
    crate::features::services::peers::notifications::refresh_from_app(
        state, id, identity, canceled, app,
    )
    .await
}

async fn follow_data(
    state: &CoreRuntime,
    id: &str,
    identity: &Identity,
    canceled: &watch::Receiver<bool>,
    changed: &tokio::sync::Notify,
) {
    let mut interval = tokio::time::interval_at(
        tokio::time::Instant::now() + Duration::from_secs(60),
        Duration::from_secs(60),
    );
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        if let Err(error) = refresh_data(state, id, identity, canceled).await {
            log::debug!("Peer data refresh failed: {error}");
        }
        tokio::select! {
            _ = interval.tick() => {},
            _ = changed.notified() => {},
        }
    }
}

async fn run(
    state: CoreRuntime,
    id: String,
    identity: Identity,
    mut canceled: watch::Receiver<bool>,
) {
    let changed = tokio::sync::Notify::new();
    let mut stop = state.stop.clone();
    let publication_canceled = canceled.clone();
    tokio::select! {
        biased;
        _ = stop.wait_for(|stopped| *stopped) => {},
        _ = canceled.wait_for(|canceled| *canceled) => {},
        _ = follow_data(&state, &id, &identity, &publication_canceled, &changed) => {},
        _ = super::clipboard::push_local_changes(&state, &id, &identity, &publication_canceled, state.events.subscribe()) => {},
        _ = connection_loop(state.clone(), id.clone(), identity.clone(), publication_canceled.clone(), &changed) => {},
    }
}

async fn connection_loop(
    state: CoreRuntime,
    id: String,
    identity: Identity,
    mut canceled: watch::Receiver<bool>,
    data_changed: &tokio::sync::Notify,
) {
    let key = plain_libs::utils::base64::base64_decode(&identity.token);
    let mut stop = state.stop.clone();
    let mut delay = Duration::from_secs(1);
    loop {
        if *stop.borrow() || *canceled.borrow() {
            break;
        }
        let connected = tokio::select! {
            biased;
            _ = stop.changed() => break,
            _ = canceled.changed() => break,
            connected = tokio::time::timeout(Duration::from_secs(10), crate::features::services::peers::status_socket::connect_management(&identity.url)) => connected,
        };
        if let Ok(Ok(mut socket)) = connected {
            let publication_canceled = canceled.clone();
            let exchange = async {
                use crate::features::services::peers::management_wire;
                use crate::features::services::peers::management_wire::Incoming;
                use crate::infrastructure::protocols::graphql::messages::ClientMessage;
                use crate::infrastructure::protocols::websocket;
                let url = http_client::Url::parse(&identity.url)?;
                let client = url
                    .query_pairs()
                    .find(|(name, _)| name == "cid")
                    .map(|(_, value)| value.into_owned())
                    .ok_or_else(|| anyhow!("Management client missing"))?;
                let registration = websocket::registration(&key, &client, "/graphql")
                    .ok_or_else(|| anyhow!("Invalid management session key"))?;
                socket
                    .send(Message::Binary(registration.clone().into()))
                    .await?;
                let ack = tokio::time::timeout(Duration::from_secs(10), socket.next())
                    .await?
                    .ok_or_else(|| anyhow!("Management handshake closed"))??;
                let Message::Binary(ack) = ack else {
                    return Err(anyhow!("Encrypted management acknowledgement required"));
                };
                let mut stream =
                    websocket::acknowledge(&key, &client, "/graphql", &registration, &ack)
                        .ok_or_else(|| anyhow!("Invalid management acknowledgement"))?;
                let confirmation = stream
                    .encode(&[], &key)
                    .ok_or_else(|| anyhow!("Invalid management confirmation"))?;
                socket.send(Message::Binary(confirmation.into())).await?;
                let peer = peers::get(&state.db, &id)?
                    .filter(|peer| peer.token == identity.token && peer.ip == identity.ip && peer.port == identity.port)
                    .ok_or_else(|| anyhow!("Management peer changed"))?;
                let _presence = if peer.is_paired() {
                    match super::status_runtime::ConnectionGuard::admit(&state, peer) {
                        Ok(guard) => Some(guard),
                        Err(error) => {
                            log::warn!("Could not register management connection: {error}");
                            None
                        }
                    }
                } else {
                    None
                };
                let mut local_events = state.events.subscribe();
                let clipboard_spec = management_wire::operations()
                    .find(|spec| spec.event == "CLIPBOARD_CHANGED")
                    .expect("registered clipboard event");
                for spec in
                    management_wire::operations().filter(|spec| spec.event != "CLIPBOARD_CHANGED")
                {
                    let message = management_wire::subscribe(spec, spec.field.into());
                    socket
                        .send(Message::Binary(
                            management_wire::encode(&message, &key, &mut stream)?.into(),
                        ))
                        .await?;
                }
                let messages = async {
                    let mut rejected = std::collections::HashSet::new();
                    let mut clipboard_id = None;
                    let mut clipboard_sequence = 0_u64;
                    let mut clipboard_update = true;
                    let mut heartbeat = tokio::time::interval_at(
                        tokio::time::Instant::now() + Duration::from_secs(20),
                        Duration::from_secs(20),
                    );
                    let mut pong_deadline = None;
                    loop {
                        if std::mem::take(&mut clipboard_update) {
                            let permitted =
                                super::clipboard::may_receive(&state, &id).unwrap_or(false);
                            let command = match (permitted, clipboard_id.as_ref()) {
                                (true, None) => {
                                    clipboard_sequence += 1;
                                    let operation =
                                        format!("{}:{clipboard_sequence}", clipboard_spec.field);
                                    clipboard_id = Some(operation.clone());
                                    Some(management_wire::subscribe(clipboard_spec, operation))
                                }
                                (false, Some(_)) => Some(ClientMessage::Complete {
                                    id: clipboard_id.take().unwrap(),
                                }),
                                _ => None,
                            };
                            if let Some(command) = command {
                                socket
                                    .send(Message::Binary(
                                        management_wire::encode(&command, &key, &mut stream)?
                                            .into(),
                                    ))
                                    .await?;
                            }
                        }
                        let message = tokio::select! {
                            event = local_events.recv() => {
                                clipboard_update = match event {
                                    Ok(event) => matches!(event.event_type, "PREFS_UPDATED" | "ACCESS_UPDATED" | "PEER_UPDATED"),
                                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => true,
                                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                                };
                                continue;
                            },
                            _ = heartbeat.tick() => {
                                socket.send(Message::Binary(management_wire::encode(&ClientMessage::Ping { payload: None }, &key, &mut stream)?.into())).await?;
                                pong_deadline = Some(tokio::time::Instant::now() + Duration::from_secs(10));
                                continue;
                            },
                            _ = async { if let Some(deadline) = pong_deadline { tokio::time::sleep_until(deadline).await } else { std::future::pending::<()>().await } } => return Err(anyhow!("Management heartbeat timeout")),
                            message = socket.next() => message,
                        };
                        let Some(message) = message else {
                            break;
                        };
                        match message? {
                            Message::Binary(frame) => {
                                match management_wire::event(&frame, &key, &mut stream)? {
                                    Incoming::Pong => pong_deadline = None,
                                    Incoming::Ready => {
                                        data_changed.notify_one();
                                    }
                                    Incoming::Rejected { id, reason } => {
                                        log::debug!("Management subscription rejected: {id}: {reason}");
                                        if clipboard_id.as_ref() == Some(&id) {
                                            clipboard_id = None;
                                        } else if let Some(spec) = management_wire::operations()
                                            .find(|spec| spec.field == id)
                                        {
                                            rejected.insert(spec.field);
                                        }
                                    }
                                    Incoming::Clipboard(operation, change) => {
                                        if clipboard_id.as_ref() != Some(&operation) {
                                            continue;
                                        }
                                        if !publish_clipboard_change(
                                            &state,
                                            &id,
                                            &identity,
                                            &publication_canceled,
                                        )
                                        .await?
                                        {
                                            break;
                                        }
                                        if let Err(error) = super::clipboard::receive(
                                            &state,
                                            &id,
                                            &identity,
                                            &publication_canceled,
                                            change,
                                        )
                                        .await
                                        {
                                            log::debug!(
                                                "Managed clipboard receive failed: {error}"
                                            );
                                        }
                                        delay = Duration::from_secs(1);
                                    }
                                    Incoming::ClipboardComplete(operation) => {
                                        if clipboard_id.as_ref() == Some(&operation) {
                                            return Err(anyhow!(
                                                "Managed clipboard subscription completed"
                                            ));
                                        }
                                    }
                                    Incoming::Event(kind) => {
                                        data_changed.notify_one();
                                        delay = Duration::from_secs(1);
                                        if kind == "ACCESS_UPDATED" {
                                            clipboard_update = true;
                                            for spec in management_wire::operations()
                                                .filter(|spec| rejected.remove(spec.field))
                                            {
                                                let message = management_wire::subscribe(spec, spec.field.into());
                                                let frame = management_wire::encode(&message, &key, &mut stream)?;
                                                socket.send(Message::Binary(frame.into())).await?;
                                            }
                                        }
                                    }
                                }
                            }
                            Message::Ping(bytes) => socket.send(Message::Pong(bytes)).await?,
                            Message::Close(_) => break,
                            Message::Pong(_) => {}
                            _ => return Err(anyhow!("Invalid management subscription frame")),
                        }
                    }
                    Ok::<_, plain_libs::anyhow::Error>(())
                };
                messages.await
            };
            tokio::select! {
                biased;
                _ = stop.changed() => break,
                _ = canceled.changed() => break,
                result = exchange => if let Err(error) = result { log::debug!("Management peer connection ended: {error}"); },
            }
        }
        tokio::select! {
            biased;
            _ = stop.changed() => break,
            _ = canceled.changed() => break,
            _ = tokio::time::sleep(delay) => {},
        }
        delay = next_delay(delay);
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/peers/management.rs"]
mod tests;
