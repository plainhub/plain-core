pub mod print;
use plain_libs::anyhow::{Result, bail, ensure};
use std::time::{Duration, Instant};

/// Characteristic carrying Nearby discovery/pairing messages.
pub const NEARBY_CHAR_UUID: &str = "d8d5c4a0-8f0a-4e7d-b9e1-706c70616911";
/// Characteristic carrying peer GraphQL / file-chunk traffic.
pub const HTTP_CHAR_UUID: &str = "d8d5c4a0-8f0a-4e7d-b9e1-706c70616913";
/// Bluetooth SIG Client Characteristic Configuration descriptor (standard value,
/// not Plain-owned; duplicated in the platform layer that writes it).
pub const CCC_DESCRIPTOR_UUID: &str = "00002902-0000-1000-8000-00805f9b34fb";

const VERSION: u8 = 1;
const START: u8 = 1;
const END: u8 = 2;
const MIN_HEADER: usize = 3;
pub const MIN_FRAME_LIMIT: usize = 8;
pub const MAX_BODY: usize = 4 * 1024 * 1024;
const MAX_METADATA: usize = 64 * 1024;
const MAX_LENGTH_PREFIX: usize = 3 + 4;
pub const MAX_MESSAGE: usize = MAX_LENGTH_PREFIX + MAX_METADATA + MAX_BODY;

pub fn message(metadata: &[u8], body: &[u8]) -> Result<Vec<u8>> {
    ensure!(
        metadata.len() <= MAX_METADATA && body.len() <= MAX_BODY,
        "BLE message exceeds limit"
    );
    let mut out = Vec::with_capacity(MAX_LENGTH_PREFIX + metadata.len() + body.len());
    write_uleb128(&mut out, metadata.len() as u32);
    write_uleb128(&mut out, body.len() as u32);
    out.extend_from_slice(metadata);
    out.extend_from_slice(body);
    Ok(out)
}
fn message_lengths(data: &[u8]) -> Result<Option<(usize, usize, usize)>> {
    let Some((metadata, metadata_width)) = read_uleb128(data)? else {
        return Ok(None);
    };
    ensure!(
        metadata as usize <= MAX_METADATA,
        "Invalid BLE metadata length"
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

pub fn parts(data: &[u8]) -> Result<(&[u8], &[u8])> {
    let Some((prefix, metadata, body)) = message_lengths(data)? else {
        bail!("Missing BLE message prefix");
    };
    ensure!(
        data.len() == prefix + metadata + body,
        "Invalid BLE message length"
    );
    Ok(data[prefix..].split_at(metadata))
}
pub fn nearby_body(data: &[u8]) -> Result<&[u8]> {
    let (metadata, body) = parts(data)?;
    ensure!(metadata.is_empty(), "Invalid Nearby metadata");
    Ok(body)
}
fn string(out: &mut Vec<u8>, value: &str) -> Result<()> {
    ensure!(value.len() <= u16::MAX as usize, "BLE string exceeds limit");
    out.extend_from_slice(&(value.len() as u16).to_le_bytes());
    out.extend_from_slice(value.as_bytes());
    Ok(())
}
struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        ensure!(self.0.len() >= n, "Truncated BLE metadata");
        let (data, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(data)
    }
    fn string(&mut self) -> Result<String> {
        let n = u16::from_le_bytes(self.take(2)?.try_into()?) as usize;
        Ok(std::str::from_utf8(self.take(n)?)?.to_owned())
    }
}
#[derive(Debug, PartialEq)]
pub enum Request {
    PeerGraphql {
        client_id: String,
        channel_id: String,
        body: Vec<u8>,
    },
    FileChunk {
        client_id: String,
        file_id: String,
        offset: u64,
        length: u32,
    },
}
impl Request {
    pub fn encode(&self) -> Result<Vec<u8>> {
        let mut m = Vec::new();
        let body = match self {
            Self::PeerGraphql {
                client_id,
                channel_id,
                body,
            } => {
                ensure!(!client_id.is_empty(), "Missing BLE client ID");
                m.push(1);
                string(&mut m, client_id)?;
                string(&mut m, channel_id)?;
                body.as_slice()
            }
            Self::FileChunk {
                client_id,
                file_id,
                offset,
                length,
            } => {
                ensure!(
                    !client_id.is_empty() && !file_id.is_empty(),
                    "Missing BLE file identity"
                );
                ensure!(
                    (1..=8192).contains(length) && offset.checked_add(*length as u64).is_some(),
                    "Invalid BLE file range"
                );
                m.push(2);
                string(&mut m, client_id)?;
                string(&mut m, file_id)?;
                m.extend_from_slice(&offset.to_le_bytes());
                m.extend_from_slice(&length.to_le_bytes());
                &[]
            }
        };
        message(&m, body)
    }
    pub fn decode(data: &[u8]) -> Result<Self> {
        let (metadata, body) = parts(data)?;
        let mut r = Reader(metadata);
        let operation = r.take(1)?[0];
        let client_id = r.string()?;
        ensure!(!client_id.is_empty(), "Missing BLE client ID");
        let result = match operation {
            1 => Self::PeerGraphql {
                client_id,
                channel_id: r.string()?,
                body: body.to_vec(),
            },
            2 => {
                let file_id = r.string()?;
                let offset = u64::from_le_bytes(r.take(8)?.try_into()?);
                let length = u32::from_le_bytes(r.take(4)?.try_into()?);
                ensure!(
                    !file_id.is_empty()
                        && body.is_empty()
                        && (1..=8192).contains(&length)
                        && offset.checked_add(length as u64).is_some(),
                    "Invalid BLE file request"
                );
                Self::FileChunk {
                    client_id,
                    file_id,
                    offset,
                    length,
                }
            }
            _ => bail!("Unknown BLE operation"),
        };
        ensure!(r.0.is_empty(), "Trailing BLE metadata");
        Ok(result)
    }
}
pub fn response(status: u16, body: &[u8]) -> Result<Vec<u8>> {
    ensure!((100..600).contains(&status), "Invalid BLE HTTP status");
    message(&status.to_le_bytes(), body)
}
pub fn decode_response(data: &[u8]) -> Result<(u16, &[u8])> {
    let (m, b) = parts(data)?;
    ensure!(m.len() == 2, "Invalid BLE response metadata");
    let status = u16::from_le_bytes(m.try_into()?);
    ensure!((100..600).contains(&status), "Invalid BLE HTTP status");
    Ok((status, b))
}
pub fn frame(data: &[u8], id: u32, sequence: u32, limit: usize) -> Result<Option<Vec<u8>>> {
    parts(data)?;
    let id = u8::try_from(id)?;
    ensure!(
        id != 0 && (MIN_FRAME_LIMIT..=512).contains(&limit),
        "Invalid BLE frame parameters"
    );
    let sequence_number = u64::from(sequence);
    // Each previous frame beyond a power of 128 spent one more byte on its sequence.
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
        if let Some((prefix, metadata, body)) = message_lengths(&self.data)? {
            let total = prefix + metadata + body;
            ensure!(self.data.len() <= total, "Invalid BLE declared length");
            ensure!(
                flags & END != 0 || self.data.len() < total,
                "Missing BLE END"
            );
        }
        self.next = sequence
            .checked_add(1)
            .ok_or_else(|| plain_libs::anyhow::anyhow!("BLE sequence overflow"))?;
        self.last = Some(Instant::now());
        if flags & END == 0 {
            return Ok(None);
        }
        parts(&self.data)?;
        self.last = None;
        self.first = None;
        self.next = 0;
        Ok(Some(std::mem::take(&mut self.data)))
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/protocols/ble/mod.rs"]
mod tests;
