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
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Busy,
    InvalidIdentity,
    PermissionDisabled,
    Unavailable,
}

struct Entry {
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
        };
        self.current = Some(Entry {
            session: session.clone(),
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
