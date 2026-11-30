use crate::features::discovery::nearby_devices::DiscoveryMethod;
use crate::features::services::discovery::nearby_devices::Context;
use crate::infrastructure::protocols::mdns::host_responder;
use crate::infrastructure::protocols::mdns::service_browser::MdnsServiceBrowser;
use crate::runtime::Runtime as CoreRuntime;
use plain_libs::anyhow::{Result, ensure};
use serde::Deserialize;
use plain_libs::serde_json::{Value, json};
use std::sync::{
    Arc, Mutex, RwLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
#[cfg(any(test, feature = "test-seams"))]
pub static TEST_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static OWNER: Mutex<Option<String>> = Mutex::new(None);
struct OwnerLease {
    id: String,
    host: Arc<crate::infrastructure::host::bridge::Host>,
    release_multicast: bool,
}
impl OwnerLease {
    fn new(host: Arc<crate::infrastructure::host::bridge::Host>) -> Result<Self> {
        ensure!(
            OWNER.lock().unwrap().is_none(),
            "mDNS is owned by another runtime"
        );
        Ok(Self {
            id: plain_libs::utils::uuid::Uuid::new_v4().into_string(),
            host,
            release_multicast: false,
        })
    }
    fn acquire_owner(&self) -> Result<()> {
        let mut owner = OWNER.lock().unwrap();
        ensure!(owner.is_none(), "mDNS is owned by another runtime");
        *owner = Some(self.id.clone());
        Ok(())
    }
    fn release_owner(&self) {
        let mut owner = OWNER.lock().unwrap();
        if owner.as_ref() == Some(&self.id) {
            host_responder::stop();
            crate::infrastructure::protocols::mdns::packet_capture::set_enabled(false);
            *owner = None;
        }
    }
    async fn close(mut self, host: &crate::infrastructure::host::bridge::Host) {
        self.release_owner();
        if self.release_multicast {
            let result = host
                .call("mdnsMulticast", json!({"acquire":false,"lease":self.id}))
                .await;
            self.release_multicast = false;
            if let Err(error) = result {
                log::warn!("mDNS multicast release failed: {error}");
            }
        }
    }
}
impl Drop for OwnerLease {
    fn drop(&mut self) {
        self.release_owner();
        if self.release_multicast {
            if let Err(error) = self
                .host
                .notify("mdnsMulticast", json!({"acquire":false,"lease":self.id}))
            {
                log::warn!("mDNS multicast release failed: {error}");
            }
        }
    }
}
struct Session {
    browser: MdnsServiceBrowser,
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    system_browser: crate::infrastructure::platform::discovery::apple_dns_sd::AppleDnsSdBrowser,
    hostname: Arc<RwLock<String>>,
    scanning: Arc<AtomicBool>,
    context: Context,
    published: bool,
    manual_scanning: bool,
    debug_sessions: std::collections::HashSet<plain_libs::utils::uuid::Uuid>,
    owner: Option<OwnerLease>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.scanning.store(false, Ordering::SeqCst);
        let _ = self
            .context
            .devices
            .scanning_modes(Some(false), None, vec![]);
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        self.system_browser.stop();
        self.browser.shutdown();
    }
}
impl Session {
    fn set_scanning(&self, active: bool) -> Result<bool> {
        if self.scanning.load(Ordering::SeqCst) == active {
            return Ok(false);
        }
        self.context.devices.scanning_modes(
            Some(active),
            None,
            if active {
                crate::infrastructure::db::chat_store::nearby::recent(
                    &self.context.db,
                    plain_libs::chrono::Utc::now(),
                )?
            } else {
                vec![]
            },
        )?;
        let previous = self.scanning.swap(active, Ordering::SeqCst);
        if previous == active {
            return Ok(false);
        }
        if active {
            self.browser.start();
        } else {
            self.browser.stop();
        }
        Ok(active)
    }
}
pub struct Runtime {
    requires_discovery_opt_in: bool,
    id: String,
    session: Mutex<Option<Session>>,
    operation: tokio::sync::Mutex<()>,
    revision: AtomicU64,
    network_restart: Mutex<Option<tokio::task::JoinHandle<()>>>,
    scan_timeout: Mutex<Option<tokio::task::JoinHandle<()>>>,
    #[cfg(any(test, feature = "test-seams"))]
    pub full_snapshot_count: AtomicU64,
}
impl Default for Runtime {
    fn default() -> Self {
        Self {
            requires_discovery_opt_in: cfg!(target_os = "ios"),
            id: plain_libs::utils::uuid::Uuid::new_v4().into_string(),
            session: Mutex::new(None),
            operation: tokio::sync::Mutex::new(()),
            revision: AtomicU64::new(0),
            network_restart: Mutex::new(None),
            scan_timeout: Mutex::new(None),
            #[cfg(any(test, feature = "test-seams"))]
            full_snapshot_count: AtomicU64::new(0),
        }
    }
}
#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "SCREAMING_SNAKE_CASE", deny_unknown_fields)]
pub enum Request {
    Receiver {},
    Start {},
    Stop {},
    Restart {},
    Publish {},
    Update {},
    Unpublish {},
    Snapshot {},
    DebugStart { token: String },
    DebugStop { token: String },
}
impl Runtime {
    pub async fn update_hostname(self: &Arc<Self>, state: &CoreRuntime) -> Result<()> {
        let hostname = state
            .prefs
            .get::<String>(crate::features::prefs::pref_keys::MDNS_HOSTNAME)?
            .ok_or_else(|| plain_libs::anyhow::anyhow!("Missing hostname"))?;
        {
            let guard = self.session.lock().unwrap();
            let Some(session) = guard.as_ref() else {
                return Ok(());
            };
            let mut current = session.hostname.write().unwrap();
            if *current != hostname {
                *current = hostname;
                session.browser.clear_instances();
                session.browser.send_ptr_query();
            }
        }
        self.execute(state, Request::Update {}).await?;
        Ok(())
    }

    pub fn browse_resident(&self) {
        if let Some(session) = self.session.lock().unwrap().as_ref() {
            session.browser.send_ptr_query();
        }
    }
    pub fn browser_activity(
        &self,
    ) -> Vec<crate::infrastructure::platform::discovery::MdnsActivity> {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            let guard = self.session.lock().unwrap();
            guard
                .as_ref()
                .map(|session| session.system_browser.activity())
                .unwrap_or_default()
        }
        #[cfg(not(any(target_os = "macos", target_os = "ios")))]
        {
            Vec::new()
        }
    }

    pub fn snapshot(&self) -> Value {
        self.snapshot_fields(true, true)
    }

    pub fn snapshot_fields(&self, include_services: bool, include_packets: bool) -> Value {
        #[cfg(any(test, feature = "test-seams"))]
        if include_packets {
            self.full_snapshot_count.fetch_add(1, Ordering::Relaxed);
        }
        let guard = self.session.lock().unwrap();
        let session = guard.as_ref();
        let (packets_in, packets_out) = if include_packets && session.is_some() {
            crate::infrastructure::protocols::mdns::packet_capture::snapshot()
        } else {
            (vec![], vec![])
        };
        let services = if include_services {
            session.map(browser_services).unwrap_or_default()
        } else {
            Vec::new()
        };
        json!({"runtimeId":self.id,"packetsIn":packets_in,"packetsOut":packets_out,"revision":self.revision.load(Ordering::SeqCst),"receiver":session.is_some(),"running":session.is_some() && host_responder::is_running(),"scanning":session.is_some_and(|s|s.scanning.load(Ordering::SeqCst)),"published":session.is_some_and(|s|s.published),"manualScanning":session.is_some_and(|s|s.manual_scanning),"debugSessionCount":session.map(|s|s.debug_sessions.len()).unwrap_or(0),"capturing":session.is_some_and(|s|!s.debug_sessions.is_empty()),"services":services})
    }
    async fn initialize(self: &Arc<Self>, state: &CoreRuntime) -> Result<()> {
        let lease = self
            .session
            .lock()
            .unwrap()
            .as_ref()
            .map(|session| session.owner.as_ref().unwrap().id.clone());
        if let Some(lease) = lease {
            ensure!(
                state
                    .host
                    .call("mdnsMulticast", json!({"acquire":true,"lease":lease}))
                    .await
                    .map_err(plain_libs::anyhow::Error::msg)?
                    .as_bool()
                    == Some(true),
                "Multicast permission unavailable"
            );
            return Ok(());
        }
        let mut owner = OwnerLease::new(state.host.clone())?;
        let id = state
            .prefs
            .get::<String>(crate::features::prefs::pref_keys::CLIENT_ID)?
            .unwrap_or_default();
        ensure!(!id.is_empty(), "Missing client identity");
        let hostname = Arc::new(RwLock::new(
            state
                .prefs
                .get::<String>(crate::features::prefs::pref_keys::MDNS_HOSTNAME)?
                .filter(|hostname| !hostname.is_empty())
                .ok_or_else(|| plain_libs::anyhow::anyhow!("Missing mDNS hostname"))?,
        ));
        let scanning = Arc::new(AtomicBool::new(false));
        let context = Context::from(state);
        let weak = Arc::downgrade(self);
        let observer = context.clone();
        let status = state.peer_status.clone();
        let status_db = state.db.clone();
        let status_events = state.events.clone();
        let visible = scanning.clone();
        let browser = MdnsServiceBrowser::new(id, hostname.clone(), move |found| {
            let Some(runtime) = weak.upgrade() else {
                return;
            };
            let guard = runtime.session.lock().unwrap();
            if guard.is_none() {
                return;
            }
            let id = found.id.clone();
            let device = crate::features::discovery::nearby_devices::Device {
                id: found.id,
                name: found.name,
                ips: found.ips.into_iter().chain(found.ipv6).collect(),
                port: found.port,
                device_type: plain_libs::serde_json::from_value(json!(found.device_type))
                    .unwrap_or(crate::features::chat::enums::DeviceType::Other),
                version: found.version,
                platform: found.platform,
                last_seen_at: crate::infrastructure::db::now_iso(),
                remote_access: found.remote_access,
                signature_public_key: found.signature_public_key,
                discovery_methods: vec![DiscoveryMethod::Lan],
            };
            match observer.seen(device, visible.load(Ordering::SeqCst), true) {
                Ok(true) => {
                    if visible.load(Ordering::SeqCst)
                        && status.connections.hint(&status_db, &id).unwrap_or(false)
                    {
                        let _ =
                            status_events.send(crate::infrastructure::events::WsEvent::broadcast(
                                crate::features::chat::events::WS_PEER_STATUS_UPDATED,
                                json!({"id":id,"online":true}).to_string(),
                            ));
                        let _=status_events.send(crate::infrastructure::events::WsEvent::broadcast("PEER_CONNECTIONS_UPDATED",json!({"runtimeId":status.connections.snapshot(&status_db)["runtimeId"]}).to_string()));
                    }
                    runtime.revision.fetch_add(1, Ordering::SeqCst);
                }
                Ok(false) => {}
                Err(error) => log::warn!("mDNS observation: {error}"),
            }
        });
        let addrs = crate::infrastructure::db::chat_store::peers::all(&state.db)?
            .into_iter()
            .flat_map(|p| p.ip.split(',').map(str::to_owned).collect::<Vec<_>>())
            .take(512)
            .collect::<Vec<_>>();
        owner.release_multicast = true;
        let permission = state
            .host
            .call("mdnsMulticast", json!({"acquire":true,"lease":owner.id}))
            .await
            .map_err(plain_libs::anyhow::Error::msg)?;
        owner.release_multicast = permission.as_bool() == Some(true);
        ensure!(owner.release_multicast, "Multicast permission unavailable");
        owner.acquire_owner()?;
        browser.seed_known_addrs(&addrs);
        browser.install_listener();
        // The system browser reports the same device shape as the sandboxed
        // one, so it feeds the same observer and the same event stream.
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        let system_browser = {
            let system_observer = context.clone();
            let system_visible = scanning.clone();
            let system_weak = Arc::downgrade(self);
            let system_events = state.events.clone();
            let system_status = state.peer_status.clone();
            let system_db = state.db.clone();
            let system_browser =
                crate::infrastructure::platform::discovery::apple_dns_sd::AppleDnsSdBrowser::new(
                    move |found| {
                        let Some(runtime) = system_weak.upgrade() else {
                            return;
                        };
                        if runtime.session.lock().unwrap().is_none() {
                            return;
                        }
                        let id = found.id.clone();
                        let device = crate::features::discovery::nearby_devices::Device {
                            id: found.id,
                            name: found.name,
                            ips: found.ips,
                            port: found.port,
                            device_type: plain_libs::serde_json::from_value(json!(found.device_type))
                                .unwrap_or(crate::features::chat::enums::DeviceType::Other),
                            version: found.version,
                            platform: found.platform,
                            last_seen_at: crate::infrastructure::db::now_iso(),
                            remote_access: found.remote_access,
                            signature_public_key: found.signature_public_key,
                            discovery_methods: vec![DiscoveryMethod::Lan],
                        };
                        match system_observer.seen(
                            device,
                            system_visible.load(Ordering::SeqCst),
                            true,
                        ) {
                            Ok(true) => {
                                if system_visible.load(Ordering::SeqCst)
                                    && system_status
                                        .connections
                                        .hint(&system_db, &id)
                                        .unwrap_or(false)
                                {
                                    let _ =
                                        system_events
                                            .send(crate::infrastructure::events::WsEvent::broadcast(
                                            crate::features::chat::events::WS_PEER_STATUS_UPDATED,
                                            json!({"id":id,"online":true}).to_string(),
                                        ));
                                }
                                runtime.revision.fetch_add(1, Ordering::SeqCst);
                            }
                            Ok(false) => {}
                            Err(error) => log::warn!("system DNS-SD observation: {error}"),
                        }
                    },
                );
            system_browser.start();
            system_browser
        };
        *self.session.lock().unwrap() = Some(Session {
            browser,
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            system_browser,
            hostname: hostname.clone(),
            scanning,
            context,
            published: false,
            manual_scanning: false,
            debug_sessions: std::collections::HashSet::new(),
            owner: Some(owner),
        });
        host_responder::ensure_started(&hostname.read().unwrap());
        Ok(())
    }
    pub async fn execute(self: &Arc<Self>, state: &CoreRuntime, request: Request) -> Result<Value> {
        if matches!(request, Request::Snapshot {}) {
            return Ok(self.snapshot());
        }
        let _operation = self.operation.lock().await;
        if matches!(
            request,
            Request::Stop {}
                | Request::Unpublish {}
                | Request::Restart {}
                | Request::Update {}
                | Request::DebugStop { .. }
        ) && self.session.lock().unwrap().is_none()
        {
            return Ok(self.snapshot());
        }
        if matches!(request, Request::Update {})
            && !self
                .session
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|session| session.published)
        {
            return Ok(self.snapshot());
        }
        if !matches!(
            request,
            Request::Stop {}
                | Request::Unpublish {}
                | Request::DebugStop { .. }
        ) {
            if self.requires_discovery_opt_in {
                let enabled = state.prefs
                    .get::<bool>(crate::features::prefs::pref_keys::LAN_DISCOVERY_ENABLED)?
                    .unwrap_or(false);
                if !enabled {
                    ensure!(matches!(request, Request::Receiver {}), "Local network discovery requires permission");
                    return Ok(self.snapshot());
                }
                let access = state.host.call("bonjourAccess", json!({})).await
                    .map_err(plain_libs::anyhow::Error::msg)?;
                ensure!(access == true, "Bonjour access unavailable");
            }
            self.initialize(state).await?;
        }
        let service = if matches!(request, Request::Publish {} | Request::Update {}) {
            Some(plain_libs::serde_json::from_value::<
                plain_libs::protocols::mdns::records::MdnsServiceInfo,
            >(
                crate::features::services::discovery::discovery_advertisement::execute(
                    state,
                    crate::features::services::discovery::discovery_advertisement::Request::Mdns {},
                )
                .await?,
            )?)
        } else {
            None
        };
        let mut started = false;
        {
            let mut guard = self.session.lock().unwrap();
            let session = guard.as_mut().unwrap();
            match request {
                Request::Receiver {} => {}
                Request::DebugStart { token } => {
                    let token = plain_libs::utils::uuid::Uuid::parse_str(&token)?;
                    ensure!(
                        session.debug_sessions.contains(&token)
                            || session.debug_sessions.len() < 16,
                        "Too many mDNS debug sessions"
                    );
                    started = session.set_scanning(true)?;
                    session.debug_sessions.insert(token);
                    crate::infrastructure::protocols::mdns::packet_capture::set_enabled(true);
                }
                Request::DebugStop { token } => {
                    let token = plain_libs::utils::uuid::Uuid::parse_str(&token)?;
                    if !session.manual_scanning
                        && !session.debug_sessions.iter().any(|existing| existing != &token)
                    {
                        session.set_scanning(false)?;
                    }
                    session.debug_sessions.remove(&token);
                    crate::infrastructure::protocols::mdns::packet_capture::set_enabled(
                        !session.debug_sessions.is_empty(),
                    );
                }
                Request::Start {} => {
                    started = session.set_scanning(true)?;
                    session.manual_scanning = true;
                    self.schedule_scan_timeout();
                }
                Request::Stop {} => {
                    session.set_scanning(false)?;
                    self.cancel_scan_timeout();
                    session.manual_scanning = false;
                }
                Request::Restart {} => {
                    host_responder::restart_socket();
                    host_responder::ensure_ipv6_started();
                }
                Request::Publish {} => {
                    let service = service.unwrap();
                    *session.hostname.write().unwrap() = service.target_hostname.clone();
                    host_responder::clear_service();
                    host_responder::start(&service.target_hostname, Some(service.clone()));
                    session.published = true;
                }
                Request::Update {} => {
                    let service = service.unwrap();
                    if session.published {
                        *session.hostname.write().unwrap() = service.target_hostname.clone();
                        host_responder::update_service(service);
                    }
                }
                Request::Unpublish {} => {
                    host_responder::clear_service();
                    session.published = false;
                }
                Request::Snapshot {} => unreachable!(),
            }
            self.revision.fetch_add(1, Ordering::SeqCst);
        }
        let mut snapshot = self.snapshot();
        snapshot["started"] = json!(started);
        Ok(snapshot)
    }
    fn schedule_scan_timeout(self: &Arc<Self>) {
        self.cancel_scan_timeout();
        let runtime = Arc::downgrade(self);
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(300);
        *self.scan_timeout.lock().unwrap() = Some(tokio::spawn(async move {
            tokio::time::sleep_until(deadline).await;
            let Some(runtime) = runtime.upgrade() else { return };
            let _operation = runtime.operation.lock().await;
            let mut guard = runtime.session.lock().unwrap();
            let Some(session) = guard.as_mut() else { return };
            match session.set_scanning(false) {
                Ok(_) => {
                    session.manual_scanning = false;
                    runtime.revision.fetch_add(1, Ordering::SeqCst);
                }
                Err(error) => log::warn!("Discovery timeout: {error}"),
            }
        }));
    }

    fn cancel_scan_timeout(&self) {
        if let Some(task) = self.scan_timeout.lock().unwrap().take() {
            task.abort();
        }
    }

    pub async fn host_connected(state: CoreRuntime, generation: u64) {
        if state.native_client_id().is_err() {
            return;
        }
        let mut stop = state.stop.clone();
        for _ in 0..8 {
            if *stop.borrow() || !state.host.is_current(generation) {
                return;
            }
            let result = tokio::select! {
                _ = stop.changed() => return,
                result = state.mdns.execute(&state, Request::Receiver {}) => result,
            };
            match result {
                Ok(_) => return,
                Err(error) if error.to_string().contains("capacity exceeded") => {
                    tokio::select! { _ = stop.changed() => return, _ = tokio::time::sleep(std::time::Duration::from_millis(250)) => {} }
                }
                Err(error) => {
                    log::warn!("mDNS receiver unavailable: {error}");
                    return;
                }
            }
        }
    }
    pub fn network_changed(self: &Arc<Self>, state: CoreRuntime) {
        if state.native_client_id().is_err() {
            return;
        }
        let runtime = self.clone();
        let stop = state.stop.clone();
        self.schedule_network_restart(stop, async move {
            let request = if runtime.session.lock().unwrap().is_some() {
                Request::Restart {}
            } else {
                Request::Receiver {}
            };
            if let Err(error) = runtime.execute(&state, request).await {
                log::debug!("mDNS network refresh failed: {error}");
            }
        });
    }
    pub async fn local_network_permission(&self, state: &CoreRuntime, granted: bool) -> Result<()> {
        if granted {
            if self.requires_discovery_opt_in {
                state.prefs.set(crate::features::prefs::pref_keys::LAN_DISCOVERY_ENABLED, true)?;
            }
            state.mdns.permissions_changed(state.clone());
        } else {
            self.close(&state.host).await;
        }
        Ok(())
    }

    pub fn permissions_changed(self: &Arc<Self>, state: CoreRuntime) {
        if self.session.lock().unwrap().is_some() {
            return;
        }
        self.network_changed(state);
    }
    fn schedule_network_restart<F>(
        &self,
        mut stop: tokio::sync::watch::Receiver<bool>,
        restart: F,
    ) -> bool
    where
        F: std::future::Future<Output = ()> + Send + 'static,
    {
        if *stop.borrow() {
            return false;
        }
        let mut pending = self.network_restart.lock().unwrap();
        if pending.as_ref().is_some_and(|task| !task.is_finished()) {
            return false;
        }
        *pending = Some(tokio::spawn(async move {
            tokio::select! {
                biased;
                _ = stop.changed() => {},
                _ = tokio::time::sleep(std::time::Duration::from_millis(800)) => {
                    tokio::select! {
                        biased;
                        _ = stop.changed() => {},
                        _ = restart => {},
                    }
                }
            }
        }));
        true
    }
    fn cancel_network_restart(&self) {
        if let Some(task) = self.network_restart.lock().unwrap().take() {
            task.abort();
        }
    }
    pub async fn close(&self, host: &crate::infrastructure::host::bridge::Host) {
        self.cancel_network_restart();
        let _operation = self.operation.lock().await;
        self.cancel_scan_timeout();
        let mut session = self.session.lock().unwrap().take();
        let owner = session.as_mut().and_then(|session| session.owner.take());
        drop(session);
        if let Some(owner) = owner {
            owner.close(host).await;
        }
    }
}
pub async fn control(state: &CoreRuntime, request: Request) -> Result<Value> {
    let mut stop = state.stop.clone();
    ensure!(!*stop.borrow(), "Server stopped");
    tokio::select! {
        _ = stop.changed() => Err(plain_libs::anyhow::anyhow!("Server stopped")),
        result = state.mdns.execute(state, request) => result,
    }
}

fn browser_services(
    session: &Session,
) -> Vec<crate::infrastructure::protocols::mdns::service_browser::MdnsServiceSnapshot> {
    #[allow(unused_mut)]
    let mut services = session.browser.snapshot();
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    services.extend(session.system_browser.snapshot());
    services
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/discovery/mdns_runtime.rs"]
mod tests;

#[cfg(any(test, feature = "test-seams"))]
impl Runtime {
    pub fn hostname_for_test(&self) -> String {
        self.session
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .hostname
            .read()
            .unwrap()
            .clone()
    }
}
