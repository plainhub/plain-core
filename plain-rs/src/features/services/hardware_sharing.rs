use std::time::{Duration, Instant};

pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CloseReason {
    Timeout,
    Stopped,
    Disconnected,
    Revoked,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Status {
    Ready,
    Active,
    Closed(CloseReason),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Session {
    pub kind: HardwareKind,
    pub id: String,
    pub peer_id: String,
    pub status: Status,
    pub camera_facing: Option<CameraFacing>,
    pub available_camera_facings: Vec<CameraFacing>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Busy,
    InvalidIdentity,
    PermissionDisabled,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(feature = "graphql", derive(plain_graphql::Enum))]
pub enum CameraFacing {
    Front,
    Back,
}

pub struct CameraRequest {
    pub facing: CameraFacing,
    pub reply: tokio::sync::oneshot::Sender<Session>,
}

struct Entry {
    camera: Option<tokio::sync::mpsc::Sender<CameraRequest>>,
    session: Session,
    deadline: Instant,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[cfg_attr(feature = "graphql", derive(plain_graphql::Enum))]
pub enum HardwareKind {
    Speaker,
    Microphone,
    Camera,
}

impl HardwareKind {
    pub fn access(self) -> crate::features::access::AccessFeature {
        use crate::features::access::AccessFeature::*;
        match self {
            Self::Speaker => HardwareSpeaker,
            Self::Microphone => HardwareMicrophone,
            Self::Camera => HardwareCamera,
        }
    }
}

pub struct Sessions {
    pub kind: HardwareKind,

    current: Option<Entry>,
    enabled: bool,
}

impl Sessions {
    pub fn new(kind: HardwareKind) -> Self {
        Self {
            kind,
            current: None,
            enabled: false,
        }
    }

    /// Only the local device's Access Settings may change this gate.
    /// Turning it off returns the revoked session for immediate stream teardown.
    pub fn set_enabled(&mut self, enabled: bool) -> Option<Session> {
        self.enabled = enabled;
        if enabled {
            None
        } else {
            self.close(CloseReason::Revoked)
        }
    }

    pub fn start(
        &mut self,
        id: String,
        verified_peer_id: String,
        now: Instant,
    ) -> Result<Session, Error> {
        if !self.enabled {
            return Err(Error::PermissionDisabled);
        }
        if id.is_empty() || verified_peer_id.is_empty() {
            return Err(Error::InvalidIdentity);
        }
        if self.current.is_some() {
            return Err(Error::Busy);
        }
        let session = Session {
            kind: self.kind,
            id,
            peer_id: verified_peer_id,
            status: Status::Ready,
            camera_facing: None,
            available_camera_facings: Vec::new(),
        };
        self.current = Some(Entry {
            session: session.clone(),
            camera: None,
            deadline: now + CONNECT_TIMEOUT,
        });
        Ok(session)
    }

    /// Call only after the media connection has authenticated the paired peer.
    pub fn claim(
        &mut self,
        id: &str,
        verified_peer_id: &str,
        now: Instant,
    ) -> Result<Session, Error> {
        let entry = self
            .current
            .as_mut()
            .filter(|entry| {
                entry.session.id == id
                    && entry.session.peer_id == verified_peer_id
                    && entry.session.status == Status::Ready
                    && now < entry.deadline
            })
            .ok_or(Error::Unavailable)?;
        entry.session.status = Status::Active;
        Ok(entry.session.clone())
    }

    fn active_camera(&mut self, id: &str, peer: &str) -> Result<&mut Entry, Error> {
        self.current
            .as_mut()
            .filter(|entry| {
                let session = &entry.session;
                session.kind == HardwareKind::Camera
                    && session.status == Status::Active
                    && session.id == id
                    && session.peer_id == peer
            })
            .ok_or(Error::Unavailable)
    }

    pub(super) fn attach_camera(
        &mut self,
        id: &str,
        peer: &str,
        facings: Vec<CameraFacing>,
        commands: tokio::sync::mpsc::Sender<CameraRequest>,
    ) -> Result<(), Error> {
        let entry = self.active_camera(id, peer)?;
        entry.session.available_camera_facings = facings;
        entry.camera = Some(commands);
        Ok(())
    }

    pub(super) fn camera_frame(
        &mut self,
        id: &str,
        peer: &str,
        facing: CameraFacing,
    ) -> Result<Session, Error> {
        let entry = self.active_camera(id, peer)?;
        if !entry.session.available_camera_facings.contains(&facing) {
            return Err(Error::Unavailable);
        }
        entry.session.camera_facing = Some(facing);
        Ok(entry.session.clone())
    }

    pub(super) fn request_camera(
        &mut self,
        id: &str,
        peer: &str,
        request: CameraRequest,
    ) -> Result<(), Error> {
        let entry = self.active_camera(id, peer)?;
        if entry.session.camera_facing.is_none()
            || !entry
                .session
                .available_camera_facings
                .contains(&request.facing)
        {
            return Err(Error::Unavailable);
        }
        entry
            .camera
            .as_ref()
            .ok_or(Error::Unavailable)?
            .try_send(request)
            .map_err(|_| Error::Busy)
    }

    pub fn snapshot(&self, verified_peer_id: Option<&str>) -> Option<Session> {
        self.current
            .as_ref()
            .filter(|entry| verified_peer_id.is_none_or(|peer| peer == entry.session.peer_id))
            .map(|entry| entry.session.clone())
    }

    /// Here None denotes the local device, not an unauthenticated remote.
    pub fn stop(&mut self, id: &str, verified_peer_id: Option<&str>) -> Option<Session> {
        self.finish(id, verified_peer_id, CloseReason::Stopped)
    }

    pub fn disconnected(&mut self, id: &str, verified_peer_id: &str) -> Option<Session> {
        self.current
            .as_ref()
            .filter(|entry| entry.session.status == Status::Active)?;
        self.finish(id, Some(verified_peer_id), CloseReason::Disconnected)
    }

    pub fn revoke(&mut self, verified_peer_id: &str) -> Option<Session> {
        self.current
            .as_ref()
            .filter(|entry| entry.session.peer_id == verified_peer_id)?;
        self.close(CloseReason::Revoked)
    }

    pub fn expire(&mut self, now: Instant) -> Option<Session> {
        self.current
            .as_ref()
            .filter(|entry| entry.session.status != Status::Active && now >= entry.deadline)?;
        self.close(CloseReason::Timeout)
    }

    fn finish(&mut self, id: &str, peer: Option<&str>, reason: CloseReason) -> Option<Session> {
        self.current.as_ref().filter(|entry| {
            entry.session.id == id && peer.is_none_or(|peer| peer == entry.session.peer_id)
        })?;
        self.close(reason)
    }

    fn close(&mut self, reason: CloseReason) -> Option<Session> {
        let mut session = self.current.take()?.session;
        session.status = Status::Closed(reason);
        Some(session)
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/services/hardware_sharing.rs"]
mod tests;
