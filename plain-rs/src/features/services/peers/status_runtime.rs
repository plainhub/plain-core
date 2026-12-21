use crate::runtime::Runtime as CoreRuntime;
use plain_libs::serde_json::json;
use std::sync::Arc;
pub struct Runtime {
    pub connections: crate::features::peers::status::Connections,
    pub outgoing: Arc<crate::features::services::peers::status_outgoing::Outgoing>,
    pub control: tokio::sync::Mutex<()>,
    pub public_active: std::sync::atomic::AtomicBool,
}
impl Runtime {
    pub fn snapshot(&self, db: &crate::infrastructure::db::Db) -> plain_libs::serde_json::Value {
        let mut row = self.connections.snapshot(db);
        row["outgoing"] = self.outgoing.snapshot();
        row
    }
}
impl Default for Runtime {
    fn default() -> Self {
        Self {
            connections: Default::default(),
            control: tokio::sync::Mutex::new(()),
            public_active: std::sync::atomic::AtomicBool::new(false),
            outgoing: Arc::new(crate::features::services::peers::status_outgoing::Outgoing::new()),
        }
    }
}
pub fn emit(state: &CoreRuntime, id: &str, online: bool) {
    if !id.is_empty() {
        let _ = state
            .events
            .send(crate::infrastructure::events::WsEvent::broadcast(
                crate::features::chat::events::WS_PEER_STATUS_UPDATED,
                json!({"id":id,"online":online}).to_string(),
            ));
    }
    let _=state.events.send(crate::infrastructure::events::WsEvent::broadcast("PEER_CONNECTIONS_UPDATED",json!({"id":id,"online":online,"runtimeId":state.peer_status.snapshot(&state.db)["runtimeId"]}).to_string()));
}
pub struct ConnectionGuard {
    pub state: CoreRuntime,
    pub lease: String,
}
impl ConnectionGuard {
    pub fn admit(
        state: &CoreRuntime,
        peer: crate::infrastructure::db::DPeer,
    ) -> plain_libs::anyhow::Result<Self> {
        let id = peer.id.clone();
        let (lease, changed) = state.peer_status.connections.admit(&state.db, peer)?;
        let guard = Self { state: state.clone(), lease };
        if changed {
            emit(state, &id, true);
        }
        Ok(guard)
    }
}
impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        if let Some((peer, online)) = self
            .state
            .peer_status
            .connections
            .close(&self.state.db, &self.lease)
        {
            emit(&self.state, &peer, online);
        }
    }
}
