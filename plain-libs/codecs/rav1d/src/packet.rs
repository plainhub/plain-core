use std::ops::{Deref, Range};
use std::sync::Arc;

#[derive(Clone)]
pub(crate) struct Packet {
    // Keep the original allocation even when the input has spare capacity.
    bytes: Arc<Vec<u8>>,
    range: Range<usize>,
}

impl Packet {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self {
            range: 0..bytes.len(),
            bytes: Arc::new(bytes),
        }
    }

    pub fn advance(&mut self, count: usize) {
        assert!(count <= self.len());
        self.range.start += count;
    }

    pub fn truncate(&mut self, len: usize) {
        assert!(len <= self.len());
        self.range.end = self.range.start + len;
    }

    pub fn split_at(mut self, mid: usize) -> (Self, Self) {
        let mut prefix = self.clone();
        prefix.truncate(mid);
        self.advance(mid);
        (prefix, self)
    }
}

impl Deref for Packet {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[self.range.clone()]
    }
}

#[cfg(test)]
#[path = "../tests/unit/src/packet.rs"]
mod tests;
