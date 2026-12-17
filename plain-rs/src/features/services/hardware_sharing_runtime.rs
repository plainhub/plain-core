use super::hardware_sharing::{
    CameraFacing, CameraRequest, Error, HardwareType, Session, Sessions,
};
use crate::features::{access::AccessFeature, prefs::Prefs};
use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};
use tokio::sync::{broadcast, mpsc, oneshot};

pub struct HardwareSharing {
    // The single camera slot cannot change lenses during a host control call.
    pub camera_commands: tokio::sync::RwLock<()>,
    prefs: Arc<Prefs>,
    sessions: Mutex<[Sessions; 3]>,
    changes: broadcast::Sender<Session>,
}

impl HardwareSharing {
    pub fn new(prefs: Arc<Prefs>) -> Self {
        Self {
            camera_commands: tokio::sync::RwLock::new(()),
            prefs,
            sessions: Mutex::new(
                [
                    HardwareType::Speaker,
                    HardwareType::Microphone,
                    HardwareType::Camera,
                ]
                .map(Sessions::new),
            ),
            changes: broadcast::channel(16).0,
        }
    }

    pub fn sync_access(&self) {
        self.with_sessions(|_| ());
    }

    pub fn start(self: &Arc<Self>, peer_id: String, kind: HardwareType) -> Result<Session, Error> {
        let session = self.with_sessions(|sessions| {
            let session = sessions
                .iter_mut()
                .find(|slot| slot.kind == kind)
                .ok_or(Error::Unavailable)?
                .start(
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
            let stopped = sessions.iter_mut().find_map(|s| s.stop(id, peer_id));
            let existed = stopped.is_some();
            self.publish(stopped);
            existed
        })
    }

    pub fn claim(&self, id: &str, peer_id: &str) -> Result<Session, Error> {
        self.with_sessions(|sessions| {
            let session = sessions
                .iter_mut()
                .find_map(|s| s.claim(id, peer_id, Instant::now()).ok())
                .ok_or(Error::Unavailable)?;
            // Camera readiness is published when the first lens is confirmed.
            if session.kind != HardwareType::Camera {
                self.publish(Some(session.clone()));
            }
            Ok(session)
        })
    }

    fn with_camera<T>(
        &self,
        run: impl FnOnce(&mut Sessions) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.with_sessions(|slots| {
            run(slots
                .iter_mut()
                .find(|s| s.kind == HardwareType::Camera)
                .ok_or(Error::Unavailable)?)
        })
    }

    pub fn attach_camera(
        &self,
        id: &str,
        peer: &str,
        facings: Vec<CameraFacing>,
    ) -> Result<mpsc::Receiver<CameraRequest>, Error> {
        let (tx, rx) = mpsc::channel(1);
        self.with_camera(|slot| slot.attach_camera(id, peer, facings, tx))?;
        Ok(rx)
    }

    pub fn camera_frame(
        &self,
        id: &str,
        peer: &str,
        facing: CameraFacing,
    ) -> Result<Session, Error> {
        self.with_camera(|slot| {
            let session = slot.camera_frame(id, peer, facing)?;
            self.publish(Some(session.clone()));
            Ok(session)
        })
    }

    pub async fn set_camera_facing(
        &self,
        id: &str,
        peer: &str,
        facing: CameraFacing,
    ) -> Result<Session, Error> {
        let (reply, result) = oneshot::channel();
        self.with_camera(|slot| slot.request_camera(id, peer, CameraRequest { facing, reply }))?;
        tokio::time::timeout(std::time::Duration::from_secs(4), result)
            .await
            .map_err(|_| Error::Unavailable)?
            .map_err(|_| Error::Unavailable)
    }

    pub fn disconnected(&self, id: &str, peer_id: &str) {
        self.with_sessions(|sessions| {
            self.publish(
                sessions
                    .iter_mut()
                    .find_map(|s| s.disconnected(id, peer_id)),
            )
        });
    }

    pub fn revoke(&self, peer_id: &str) {
        self.with_sessions(|sessions| {
            sessions
                .iter_mut()
                .for_each(|s| self.publish(s.revoke(peer_id)))
        });
    }

    pub fn snapshot(&self, peer_id: Option<&str>) -> Vec<Session> {
        self.with_sessions(|sessions| {
            sessions
                .iter()
                .filter_map(|s| s.snapshot(peer_id))
                .collect()
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Session> {
        self.changes.subscribe()
    }

    fn with_sessions<T>(&self, run: impl FnOnce(&mut [Sessions]) -> T) -> T {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let access: Vec<AccessFeature> = self.prefs.get_or(
            crate::features::prefs::pref_keys::API_PERMISSIONS,
            Vec::new(),
        );
        let remote = self.prefs.get_or("remote_access", true);
        let now = Instant::now();
        for slot in sessions.iter_mut() {
            self.publish(slot.set_enabled(remote && access.contains(&slot.kind.access())));
            self.publish(slot.expire(now));
        }
        run(&mut *sessions)
    }

    fn publish(&self, session: Option<Session>) {
        if let Some(session) = session {
            let _ = self.changes.send(session);
        }
    }
}
