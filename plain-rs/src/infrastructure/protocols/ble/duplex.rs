use super::{Channel, HttpRequest, MAX_MESSAGE, write_uleb128};
use plain_libs::anyhow::{Result, ensure};
use std::collections::HashSet;

pub const STREAM_VERSION: u8 = 2;
pub const MARKER: u8 = 0x82;
pub(super) const HEADER_LENGTH: usize = 5;
const MAX_PENDING: usize = 16;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum DuplexDirection {
    Request = 0,
    Response = 1,
}

#[derive(Debug, Eq, PartialEq)]
pub struct DuplexFrame {
    pub direction: DuplexDirection,
    pub id: u32,
    pub payload: Vec<u8>,
}

#[derive(Debug, Eq, PartialEq)]
pub enum StreamFrame {
    Legacy(Channel, Vec<u8>),
    Duplex(DuplexFrame),
}

impl DuplexFrame {
    pub(super) fn decode(data: &[u8]) -> Result<Self> {
        ensure!(
            (HEADER_LENGTH + 1..=HEADER_LENGTH + MAX_MESSAGE).contains(&data.len()),
            "Invalid duplex payload size"
        );
        let direction = match data[0] {
            0 => DuplexDirection::Request,
            1 => DuplexDirection::Response,
            _ => plain_libs::anyhow::bail!("Invalid duplex direction"),
        };
        let id = u32::from_le_bytes(data[1..5].try_into()?);
        ensure!(id != 0, "Invalid duplex exchange ID");
        Ok(Self { direction, id, payload: data[5..].to_vec() })
    }

    pub fn encode(direction: DuplexDirection, id: u32, payload: &[u8]) -> Result<Vec<u8>> {
        ensure!(id != 0 && (1..=MAX_MESSAGE).contains(&payload.len()), "Invalid duplex exchange");
        let mut wire = Vec::with_capacity(HEADER_LENGTH + 6 + payload.len());
        wire.push(MARKER);
        write_uleb128(&mut wire, (HEADER_LENGTH + payload.len()) as u32);
        wire.push(direction as u8);
        wire.extend_from_slice(&id.to_le_bytes());
        wire.extend_from_slice(payload);
        Ok(wire)
    }
}

/// One state per live L2CAP stream. Both endpoints have independent exchange IDs.
/// Requests must be encoded and enqueued in the same serialized write order.
#[derive(Default)]
pub struct DuplexState {
    last_outgoing: u32,
    last_incoming: u32,
    outgoing: HashSet<u32>,
    incoming: HashSet<u32>,
    expected_peer: Option<String>,
    verified_peer: Option<String>,
}

impl DuplexState {
    pub fn expect_peer(&mut self, id: &str) -> Result<()> {
        ensure!(!id.is_empty(), "Missing BLE peer identity");
        ensure!(
            self.expected_peer.as_deref().is_none_or(|peer| peer == id)
                && self.verified_peer.as_deref().is_none_or(|peer| peer == id),
            "BLE duplex peer mismatch"
        );
        self.expected_peer = Some(id.to_owned());
        Ok(())
    }

    /// The caller must supply the identity from Core authentication, never discovery.
    pub fn bind_peer(&mut self, verified_id: &str) -> Result<()> {
        self.expect_peer(verified_id)?;
        self.verified_peer = Some(verified_id.to_owned());
        Ok(())
    }

    pub fn verified_peer(&self) -> Option<&str> {
        self.verified_peer.as_deref()
    }

    fn peer_request(&self, payload: &[u8]) -> Option<String> {
        let request = HttpRequest::decode(payload).ok()?;
        let mut ids = request.headers.iter().filter(|(key, _)| key == "c-id");
        let (_, id) = ids.next()?;
        if ids.next().is_some() { return None }
        let id = std::str::from_utf8(id).ok()?;
        if id.is_empty() { return None }
        // Only a direct signed peer GraphQL request can establish an association.
        // Core performs the authentication; this is only a transport scope check.
        match (request.method.as_str(), request.target.split('?').next().unwrap_or("")) {
            ("POST", "/peer_graphql") if self.verified_peer.is_some()
                || request.header_value("c-cid").is_none_or(|value| value.is_empty()) => {}
            ("GET" | "HEAD", "/fs") if self.verified_peer.is_some() => {}
            _ => return None,
        }
        Some(id.to_owned())
    }

    pub fn can_request(&self, payload: &[u8]) -> bool {
        self.peer_request(payload).is_some()
    }

    fn accepts_request(&self, payload: &[u8]) -> bool {
        self.peer_request(payload).is_some_and(|id| {
            self.expected_peer.as_deref().is_none_or(|peer| peer == id)
        })
    }

    pub fn request(&mut self, payload: &[u8]) -> Result<(u32, Vec<u8>)> {
        ensure!(self.can_request(payload), "BLE duplex request requires authenticated peer scope");
        ensure!(self.outgoing.len() < MAX_PENDING, "BLE duplex request capacity exceeded");
        let id = self.last_outgoing.checked_add(1)
            .ok_or_else(|| plain_libs::anyhow::anyhow!("BLE duplex exchange IDs exhausted"))?;
        let wire = DuplexFrame::encode(DuplexDirection::Request, id, payload)?;
        self.last_outgoing = id;
        self.outgoing.insert(id);
        Ok((id, wire))
    }

    /// A response matches only an outstanding local request. Requests arrive
    /// in stream order; a completed or duplicate ID can never be executed twice.
    pub fn accept(&mut self, frame: &DuplexFrame) -> bool {
        if frame.id == 0 {
            return false;
        }
        match frame.direction {
            DuplexDirection::Request => {
                if self.last_incoming >= frame.id {
                    return false;
                }
                self.last_incoming = frame.id;
                if self.incoming.len() >= MAX_PENDING || !self.accepts_request(&frame.payload) {
                    return false;
                }
                self.incoming.insert(frame.id)
            }
            DuplexDirection::Response => self.outgoing.remove(&frame.id),
        }
    }

    pub fn reply(&mut self, id: u32, payload: &[u8]) -> Result<Vec<u8>> {
        ensure!(self.incoming.contains(&id), "Unknown incoming duplex exchange");
        let wire = DuplexFrame::encode(DuplexDirection::Response, id, payload)?;
        self.incoming.remove(&id);
        Ok(wire)
    }

    pub fn is_idle(&self) -> bool {
        self.outgoing.is_empty() && self.incoming.is_empty()
    }

    pub fn cancel(&mut self, id: u32) {
        self.outgoing.remove(&id);
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/protocols/ble/duplex.rs"]
mod tests;
