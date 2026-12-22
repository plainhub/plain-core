use crate::features::access_error::AccessErrorCode;
use crate::features::capability::Capability;
use crate::features::chat::enums::DeviceType;
use crate::features::services::files::content::Action;
use crate::features::services::notifications::types::Notification;
use crate::features::services::peers::management::Identity;
use crate::features::services::peers::management::current_peer;
use crate::features::services::peers::metadata::AppSnapshot;
use crate::infrastructure::db::DPeer;
use crate::runtime::Runtime as CoreRuntime;
use plain_libs::anyhow::{Result, ensure};
use plain_libs::protocols::http_client;
use plain_libs::serde_json::json;
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{Arc, Mutex},
};
use tokio::sync::watch;

const LIMIT: usize = 200;

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[serde(flatten)]
    notification: Notification,
    icon: String,
}

#[derive(Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Group {
    peer_id: String,
    name: String,
    device_type: DeviceType,
    online: bool,
    loading: bool,
    loaded: bool,
    capabilities: Option<Vec<Capability>>,
    access: Vec<crate::features::access::AccessFeature>,
    items: Vec<Item>,
}

struct Peer {
    identity: Identity,
    group: Group,
    baseline: bool,
    url_token: String,
    icons: HashMap<String, String>,
}

#[derive(Default)]
struct State {
    revision: u64,
    peers: BTreeMap<String, Peer>,
    recovery_pending: bool,
    missed_alerts: Vec<Item>,
    missed_access_changed: bool,
}

#[derive(Default)]
pub struct Store(Arc<Mutex<State>>);

fn allowed(app: &AppSnapshot) -> bool {
    app.capabilities.contains(&Capability::Notifications)
        && app
            .access
            .contains(&crate::features::access::AccessFeature::Notifications)
}

impl State {
    fn snapshot(&self) -> plain_libs::serde_json::Value {
        let groups: Vec<_> = self.peers.values().map(|peer| &peer.group).collect();
        json!({"revision":self.revision,"groups":groups})
    }
}

impl Store {
    fn publish(
        &self,
        state: &mut State,
        id: &str,
        alerts: Vec<Item>,
        access_changed: bool,
        host: &Arc<crate::infrastructure::host::bridge::Host>,
    ) {
        state.revision += 1;
        if state.recovery_pending {
            state.missed_alerts.extend(alerts);
            state.missed_access_changed |= access_changed;
            return;
        }
        if !host.connected() {
            return;
        }
        let group = state.peers.get(id).map(|peer| &peer.group);
        let params = json!({"revision":state.revision,"peerId":id,"group":group,"alerts":alerts,"accessChanged":access_changed});
        if let Err(error) = host.notify("peerNotificationsChanged", params) {
            log::warn!("Peer notifications callback: {error}");
            state.missed_alerts.extend(alerts);
            state.missed_access_changed |= access_changed;
            state.recovery_pending = true;
            let shared = self.0.clone();
            let host = host.clone();
            tokio::spawn(async move {
                let permit = host.reserve_callback().await;
                let mut state = shared.lock().unwrap();
                if let Ok(permit) = permit {
                    let mut snapshot = state.snapshot();
                    snapshot["alerts"] = json!(state.missed_alerts);
                    snapshot["accessChanged"] = json!(state.missed_access_changed);
                    match host.notify_reserved_callback(
                        "peerNotificationsChanged",
                        snapshot,
                        permit,
                    ) {
                        Ok(()) => {
                            state.missed_alerts.clear();
                            state.missed_access_changed = false;
                        }
                        Err(error) => log::warn!("Peer notifications snapshot callback: {error}"),
                    }
                }
                state.recovery_pending = false;
            });
        }
    }

    pub fn reconcile(
        &self,
        peers: &[DPeer],
        wanted: &HashMap<String, Identity>,
        host: &Arc<crate::infrastructure::host::bridge::Host>,
    ) {
        let mut state = self.0.lock().unwrap();
        let removed: Vec<_> = state
            .peers
            .keys()
            .filter(|id| !wanted.contains_key(*id))
            .cloned()
            .collect();
        for id in removed {
            state.peers.remove(&id);
            self.publish(&mut state, &id, vec![], false, host);
        }
        for peer in peers {
            let Some(identity) = wanted.get(&peer.id) else {
                continue;
            };
            if state
                .peers
                .get(&peer.id)
                .is_none_or(|old| old.identity.token != identity.token)
            {
                state.peers.insert(
                    peer.id.clone(),
                    Peer {
                        identity: identity.clone(),
                        group: Group {
                            peer_id: peer.id.clone(),
                            name: peer.name.clone(),
                            device_type: peer.device_type,
                            online: false,
                            loading: true,
                            loaded: false,
                            capabilities: None,
                            access: vec![],
                            items: vec![],
                        },
                        baseline: false,
                        url_token: String::new(),
                        icons: HashMap::new(),
                    },
                );
                self.publish(&mut state, &peer.id, vec![], false, host);
            } else if let Some(old) = state.peers.get_mut(&peer.id) {
                if old.identity != *identity {
                    old.identity = identity.clone();
                    old.icons.clear();
                }
                if old.group.name != peer.name || old.group.device_type != peer.device_type {
                    old.group.name = peer.name.clone();
                    old.group.device_type = peer.device_type;
                    self.publish(&mut state, &peer.id, vec![], false, host);
                }
            }
        }
    }

    pub(super) fn disconnected(
        &self,
        id: &str,
        identity: &Identity,
        host: &Arc<crate::infrastructure::host::bridge::Host>,
    ) {
        let mut state = self.0.lock().unwrap();
        if let Some(peer) = state.peers.get_mut(id)
            && peer.identity == *identity
            && (peer.group.online || peer.group.loading)
        {
            peer.group.online = false;
            peer.group.loading = false;
            peer.group.loaded = true;
            self.publish(&mut state, id, vec![], false, host);
        }
    }

    pub fn snapshot(&self) -> plain_libs::serde_json::Value {
        self.0.lock().unwrap().snapshot()
    }

    pub fn notify_snapshot(
        &self,
        host: &crate::infrastructure::host::bridge::Host,
    ) -> Result<(), String> {
        let mut state = self.0.lock().unwrap();
        let mut snapshot = state.snapshot();
        if !state.missed_alerts.is_empty() {
            snapshot["alerts"] = json!(state.missed_alerts);
        }
        if state.missed_access_changed {
            snapshot["accessChanged"] = json!(true);
        }
        host.notify("peerNotificationsChanged", snapshot)?;
        state.missed_alerts.clear();
        state.missed_access_changed = false;
        Ok(())
    }

    fn apply(
        &self,
        client_id: &str,
        id: &str,
        identity: &Identity,
        result: Result<(AppSnapshot, Vec<Notification>, http_client::Url)>,
        host: &Arc<crate::infrastructure::host::bridge::Host>,
    ) -> Result<()> {
        let mut state = self.0.lock().unwrap();
        let Some(peer) = state
            .peers
            .get_mut(id)
            .filter(|peer| peer.identity == *identity)
        else {
            return Ok(());
        };
        let before = peer.group.clone();
        let mut alerts = vec![];
        match result {
            Ok((app, items, base)) => {
                validate_snapshot(&app, &items)?;
                let is_allowed = allowed(&app);
                if peer.url_token != app.url_token {
                    peer.icons.clear();
                    peer.url_token = app.url_token;
                }
                let mut projected = Vec::with_capacity(items.len());
                if is_allowed {
                    let previous: HashSet<_> = peer
                        .group
                        .items
                        .iter()
                        .map(|item| item.notification.id.as_str().to_owned())
                        .collect();
                    for notification in items {
                        let icon = match peer.icons.get(notification.app_id.as_str()) {
                            Some(icon) => icon.clone(),
                            None => {
                                let file_id = crate::features::files::resource_link::seal(
                                    &crate::features::files::resource_link::Scope::Session(
                                        client_id.into(),
                                    ),
                                    &plain_libs::utils::base64::base64_decode(&peer.url_token),
                                    &crate::features::files::resource_link::Resource::reference(&format!(
                                        "pkgicon://{}",
                                        notification.app_id.as_str()
                                    )),
                                )?;
                                let mut url = base.join("/fs")?;
                                url.query_pairs_mut()
                                    .append_pair("id", &file_id)
                                    .append_pair("action", Action::Preview.as_str());
                                let icon = url.to_string();
                                peer.icons
                                    .insert(notification.app_id.to_string(), icon.clone());
                                icon
                            }
                        };
                        let fresh = !previous.contains(notification.id.as_str());
                        let item = Item { notification, icon };
                        if peer.baseline && fresh && !item.notification.silent {
                            alerts.push(item.clone());
                        }
                        projected.push(item);
                    }
                }
                peer.baseline = is_allowed;
                peer.group.items = projected;
                peer.group.capabilities = Some(app.capabilities);
                peer.group.access = app.access;
                peer.group.online = true;
            }
            Err(error)
                if matches!(
                    error.downcast_ref::<AccessErrorCode>(),
                    Some(AccessErrorCode::RemoteAccessDisabled | AccessErrorCode::NoPermission)
                ) =>
            {
                peer.group.items.clear();
                peer.group
                    .access
                    .retain(|feature| *feature != crate::features::access::AccessFeature::Notifications);
                peer.baseline = false;
                peer.group.online = true;
            }
            Err(error)
                if matches!(
                    error.downcast_ref::<AccessErrorCode>(),
                    Some(AccessErrorCode::Unauthorized)
                ) =>
            {
                peer.group.items.clear();
                peer.baseline = false;
                peer.group.online = false;
            }
            Err(error) => {
                log::debug!("Peer notification refresh failed: {error}");
                peer.group.online = false;
            }
        }
        peer.group.loading = false;
        peer.group.loaded = true;
        if peer.group != before || !alerts.is_empty() {
            let access_changed = peer.group.access != before.access;
            self.publish(&mut state, id, alerts, access_changed, host);
        }
        Ok(())
    }
}

fn validate_snapshot(app: &AppSnapshot, items: &[Notification]) -> Result<()> {
    ensure!(items.len() <= LIMIT, "Invalid notification snapshot");
    let mut ids = HashSet::new();
    ensure!(
        items
            .iter()
            .all(|item| !item.id.as_str().is_empty() && ids.insert(item.id.as_str())),
        "Invalid notification identities"
    );
    ensure!(
        !allowed(app)
            || items.is_empty()
            || plain_libs::utils::base64::base64_decode(&app.url_token).len() == 32,
        "Invalid notification icon key"
    );
    Ok(())
}

pub async fn refresh_from_app(
    state: &CoreRuntime,
    id: &str,
    identity: &Identity,
    canceled: &watch::Receiver<bool>,
    app: Result<AppSnapshot>,
) -> Result<()> {
    if !current_peer(state, id, identity, canceled).await? {
        return Ok(());
    }
    let base = identity.http_url()?;
    let client_id = state
        .native_client_id()
        .map_err(plain_libs::anyhow::Error::msg)?;
    let key = plain_libs::utils::base64::base64_decode(&identity.token);
    let result = async {
        let app = app?;
        let items: Vec<Notification> = if allowed(&app) {
            let data = crate::features::services::peers::management_http::query(state, &base, &client_id, &key,
                json!({"query":"{ notifications(query:\"\",offset:0,limit:200) { id onlyOnce isClearable appId appName postedAt silent title body actions replyActions } }"}), 4 * 1024 * 1024).await?;
            plain_libs::serde_json::from_value(data["notifications"].clone())?
        } else { vec![] };
        validate_snapshot(&app, &items)?;
        Ok((app, items, base))
    }.await;
    let state = state.clone();
    let id = id.to_owned();
    let identity = identity.clone();
    let canceled = canceled.clone();
    tokio::task::spawn_blocking(move || {
        state.db.with_conn(|connection| {
            if super::management::current(connection, &state, &id, &identity, &canceled)? {
                state.management.notifications.apply(
                    &client_id,
                    &id,
                    &identity,
                    result,
                    &state.host,
                )?;
            }
            Ok(())
        })
    })
    .await?
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/peers/notifications.rs"]
mod tests;
