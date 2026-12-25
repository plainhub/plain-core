mod duplex;
mod http;
pub mod print;
pub use duplex::{DuplexDirection, DuplexFrame, DuplexState, MARKER as DUPLEX_MARKER, STREAM_VERSION, StreamFrame};
pub use http::{HttpRequest, HttpResponse};
use plain_libs::anyhow::{Result, bail, ensure};
use std::time::{Duration, Instant};

/// Readable GATT characteristic whose value is the little-endian L2CAP PSM.
pub const PSM_CHAR_UUID: &str = "d8d5c4a0-8f0a-4e7d-b9e1-706c70616915";
/// Characteristic carrying Nearby discovery/pairing messages when L2CAP is unavailable.
pub const NEARBY_CHAR_UUID: &str = "d8d5c4a0-8f0a-4e7d-b9e1-706c70616911";
/// Characteristic carrying HTTP request and reply messages when L2CAP is unavailable.
pub const HTTP_CHAR_UUID: &str = "d8d5c4a0-8f0a-4e7d-b9e1-706c70616913";
/// Bluetooth SIG Client Characteristic Configuration descriptor.
pub const CCC_DESCRIPTOR_UUID: &str = "00002902-0000-1000-8000-00805f9b34fb";

const VERSION: u8 = 2;
const START: u8 = 1;
const END: u8 = 2;
const MIN_HEADER: usize = 3;
pub const MIN_FRAME_LIMIT: usize = 8;

pub const MAX_BODY: usize = 4 * 1024 * 1024;
const MAX_FIELDS: usize = 64 * 1024;
const MAX_LENGTH_PREFIX: usize = 3 + 4;
pub const MAX_MESSAGE: usize = MAX_LENGTH_PREFIX + MAX_FIELDS + MAX_BODY;

pub fn nearby_message(metadata: &[u8], body: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        metadata.len() <= MAX_FIELDS && body.len() <= MAX_BODY,
        "BLE message exceeds limit"
    );
    let mut out = Vec::with_capacity(MAX_LENGTH_PREFIX + metadata.len() + body.len());
    write_uleb128(&mut out, metadata.len() as u32);
    write_uleb128(&mut out, body.len() as u32);
    out.extend_from_slice(metadata);
    out.extend_from_slice(body);
    Ok(out)
}
fn nearby_lengths(data: &[u8]) -> Result<Option<(usize, usize, usize)>> {
    let Some((metadata, metadata_width)) = read_uleb128(data)? else {
        return Ok(None);
    };
    ensure!(
        metadata as usize <= MAX_FIELDS,
        "Invalid BLE Nearby sender length"
    );
    let Some((body, body_width)) = read_uleb128(&data[metadata_width..])? else {
        return Ok(None);
    };
    ensure!(body as usize <= MAX_BODY, "Invalid BLE body length");
    Ok(Some((
        metadata_width + body_width,
        metadata as usize,
        body as usize,
    )))
}

pub fn nearby_parts(data: &[u8]) -> Result<(&[u8], &[u8])> {
    let Some((prefix, metadata, body)) = nearby_lengths(data)? else {
        bail!("Missing BLE message prefix");
    };
    ensure!(
        data.len() == prefix + metadata + body,
        "Invalid BLE message length"
    );
    Ok(data[prefix..].split_at(metadata))
}
pub fn nearby_body(data: &[u8]) -> Result<&[u8]> {
    let (metadata, body) = nearby_parts(data)?;
    ensure!(metadata.is_empty(), "Invalid Nearby metadata");
    Ok(body)
}

/// One GATT ATT value used when the peer cannot open an L2CAP channel.
pub fn frame(data: &[u8], id: u32, sequence: u32, limit: usize) -> Result<Option<Vec<u8>>> {
    ensure!(
        !data.is_empty() && data.len() <= MAX_MESSAGE,
        "Invalid BLE message size"
    );
    let id = u8::try_from(id)?;
    ensure!(
        id != 0 && (MIN_FRAME_LIMIT..=512).contains(&limit),
        "Invalid BLE frame parameters"
    );
    let sequence_number = u64::from(sequence);
    let overhead: u64 = [7, 14, 21, 28]
        .into_iter()
        .map(|bits| sequence_number.saturating_sub(1 << bits))
        .sum();
    let start = sequence_number * (limit - MIN_HEADER) as u64 - overhead;
    if start >= data.len() as u64 {
        return Ok(None);
    }
    let start = start as usize;
    let mut out = Vec::with_capacity(limit.min(data.len() - start + 7));
    out.extend_from_slice(&[VERSION << 4, id]);
    write_uleb128(&mut out, sequence);
    let end = (start + limit - out.len()).min(data.len());
    out[0] |= if sequence == 0 { START } else { 0 } | if end == data.len() { END } else { 0 };
    out.extend_from_slice(&data[start..end]);
    Ok(Some(out))
}

#[derive(Default)]
pub struct Assembler {
    id: u8,
    next: u32,
    data: Vec<u8>,
    last: Option<Instant>,
    first: Option<Instant>,
}

impl Assembler {
    pub fn info(&self) -> u64 {
        u64::from(self.id)
    }

    pub fn push(&mut self, frame: &[u8]) -> Result<Option<Vec<u8>>> {
        let result = self.push_inner(frame);
        if result.is_err() {
            self.data.clear();
            self.last = None;
            self.first = None;
            self.next = 0;
        }
        result
    }

    fn push_inner(&mut self, frame: &[u8]) -> Result<Option<Vec<u8>>> {
        ensure!(
            (MIN_HEADER + 1..=512).contains(&frame.len())
                && frame[0] >> 4 == VERSION
                && frame[0] & 0x0c == 0,
            "Invalid BLE frame"
        );
        let flags = frame[0];
        let id = frame[1];
        let Some((sequence, width)) = read_uleb128(&frame[2..])? else {
            bail!("Truncated BLE sequence");
        };
        let payload = &frame[2 + width..];
        ensure!(!payload.is_empty(), "Empty BLE fragment");
        ensure!(
            id != 0 && (flags & START != 0) == (sequence == 0),
            "Invalid BLE START"
        );
        if let Some(last) = self.last {
            ensure!(
                self.first
                    .is_some_and(|first| first.elapsed() < Duration::from_secs(120)),
                "BLE message deadline exceeded"
            );
            ensure!(
                last.elapsed() < Duration::from_secs(15),
                "BLE assembly timed out"
            );
            ensure!(
                sequence == self.next && id == self.id,
                "Unexpected BLE fragment"
            );
        } else {
            ensure!(sequence == 0, "Missing BLE START");
            self.id = id;
            self.first = Some(Instant::now());
        }
        ensure!(
            self.data.len() + payload.len() <= MAX_MESSAGE,
            "BLE assembly exceeds limit"
        );
        self.data.extend_from_slice(payload);
        self.next = sequence
            .checked_add(1)
            .ok_or_else(|| plain_libs::anyhow::anyhow!("BLE sequence overflow"))?;
        self.last = Some(Instant::now());
        if flags & END == 0 {
            return Ok(None);
        }
        self.last = None;
        self.first = None;
        self.next = 0;
        Ok(Some(std::mem::take(&mut self.data)))
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Channel {
    Nearby = 1,
    Http = 2,
}

impl Channel {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Nearby => "nearby",
            Self::Http => "http",
        }
    }

    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "nearby" => Ok(Self::Nearby),
            "http" => Ok(Self::Http),
            _ => bail!("Invalid BLE channel"),
        }
    }
}

impl TryFrom<u8> for Channel {
    type Error = plain_libs::anyhow::Error;

    fn try_from(value: u8) -> Result<Self> {
        match value {
            1 => Ok(Self::Nearby),
            2 => Ok(Self::Http),
            _ => bail!("Invalid BLE channel"),
        }
    }
}

/// One L2CAP payload: channel byte, ULEB128 length, then the message.
pub fn encode(channel: Channel, payload: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        !payload.is_empty() && payload.len() <= MAX_MESSAGE,
        "Invalid BLE message size"
    );
    let mut out = Vec::with_capacity(6 + payload.len());
    out.push(channel as u8);
    write_uleb128(&mut out, payload.len() as u32);
    out.extend_from_slice(payload);
    Ok(out)
}

#[derive(Default)]
pub struct Decoder {
    pending: Vec<u8>,
}

impl Decoder {
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<StreamFrame>> {
        let result = self.push_inner(bytes);
        if result.is_err() {
            self.pending.clear();
        }
        result
    }

    fn push_inner(&mut self, bytes: &[u8]) -> Result<Vec<StreamFrame>> {
        self.pending.extend_from_slice(bytes);
        let mut messages = Vec::new();
        loop {
            if self.pending.is_empty() {
                break;
            }
            let header_kind = self.pending[0];
            let is_duplex = header_kind == duplex::MARKER;
            let limit = if is_duplex { MAX_MESSAGE + duplex::HEADER_LENGTH } else {
                Channel::try_from(header_kind)?;
                MAX_MESSAGE
            };
            let Some((length, width)) = read_uleb128(&self.pending[1..])? else {
                break;
            };
            let length = length as usize;
            ensure!(
                (1..=limit).contains(&length),
                "Invalid BLE message size"
            );
            let header = 1 + width;
            let end = header + length;
            if self.pending.len() < end {
                break;
            }
            let data = &self.pending[header..end];
            let frame = if is_duplex {
                StreamFrame::Duplex(DuplexFrame::decode(data)?)
            } else {
                StreamFrame::Legacy(Channel::try_from(header_kind)?, data.to_vec())
            };
            messages.push(frame);
            self.pending.drain(..end);
        }
        Ok(messages)
    }
}

fn write_uleb128(out: &mut Vec<u8>, mut value: u32) {
    while value >= 128 {
        out.push((value as u8 & 0x7f) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn read_uleb128(encoded: &[u8]) -> Result<Option<(u32, usize)>> {
    let mut value = 0;
    for (index, &byte) in encoded.iter().take(5).enumerate() {
        ensure!(index != 4 || byte <= 0x0f, "BLE ULEB128 overflow");
        value |= u32::from(byte & 0x7f) << (index * 7);
        if byte & 0x80 == 0 {
            ensure!(index == 0 || byte != 0, "Non-canonical BLE ULEB128");
            return Ok(Some((value, index + 1)));
        }
    }
    Ok(None)
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/protocols/ble/mod.rs"]
mod tests;
