use super::hardware_sharing::{Error, SpeakerSession, SpeakerSessions};
use crate::features::{access::AccessFeature, prefs::Prefs};
use parking_lot::Mutex;
use std::{sync::Arc, time::Instant};
use tokio::sync::broadcast;

pub struct HardwareSharing {
    prefs: Arc<Prefs>,
    sessions: Mutex<SpeakerSessions>,
    changes: broadcast::Sender<SpeakerSession>,
}

impl HardwareSharing {
    pub fn new(prefs: Arc<Prefs>) -> Self {
        Self {
            prefs,
            sessions: Mutex::default(),
            changes: broadcast::channel(16).0,
        }
    }

    pub fn sync_access(&self) {
        self.with_sessions(|_| ());
    }

    pub fn start(self: &Arc<Self>, peer_id: String) -> Result<SpeakerSession, Error> {
        let session = self.with_sessions(|sessions| {
            let session = sessions.start(
                plain_libs::utils::uuid::Uuid::new_v4().into_string(),
                peer_id,
                Instant::now(),
            )?;
            self.publish(Some(session.clone()));
            Ok(session)
        })?;
        let runtime = Arc::downgrade(self);
        let duration = super::hardware_sharing::CONNECT_TIMEOUT;
        tokio::spawn(async move {
            tokio::time::sleep(duration).await;
            if let Some(runtime) = runtime.upgrade() {
                runtime.with_sessions(|_| ());
            }
        });
        Ok(session)
    }

    pub fn stop(&self, id: &str, peer_id: Option<&str>) -> bool {
        self.with_sessions(|sessions| {
            let stopped = sessions.stop(id, peer_id);
            let existed = stopped.is_some();
            self.publish(stopped);
            existed
        })
    }

    pub fn claim(&self, id: &str, peer_id: &str) -> Result<SpeakerSession, Error> {
        self.with_sessions(|sessions| {
            let session = sessions.claim(id, peer_id, Instant::now())?;
            self.publish(Some(session.clone()));
            Ok(session)
        })
    }

    pub fn disconnected(&self, id: &str, peer_id: &str) {
        self.with_sessions(|sessions| self.publish(sessions.disconnected(id, peer_id)));
    }

    pub fn revoke(&self, peer_id: &str) {
        self.with_sessions(|sessions| self.publish(sessions.revoke(peer_id)));
    }

    pub fn snapshot(&self, peer_id: Option<&str>) -> Option<SpeakerSession> {
        self.with_sessions(|sessions| sessions.snapshot(peer_id))
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SpeakerSession> {
        self.changes.subscribe()
    }

    fn with_sessions<T>(&self, run: impl FnOnce(&mut SpeakerSessions) -> T) -> T {
        let mut sessions = self.sessions.lock();
        let enabled = self.prefs.get_or("remote_access", true)
            && super::device::access::is_enabled(&self.prefs, &[AccessFeature::HardwareSpeaker]);
        self.publish(sessions.set_enabled(enabled));
        self.publish(sessions.expire(Instant::now()));
        run(&mut sessions)
    }

    fn publish(&self, session: Option<SpeakerSession>) {
        if let Some(session) = session {
            let _ = self.changes.send(session);
        }
    }
}
