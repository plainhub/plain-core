pub mod file;
mod http;
pub mod print;
pub use http::{HttpRequest, HttpResponse};
use plain_libs::anyhow::{Result, bail, ensure};
use std::time::{Duration, Instant};

/// Characteristic carrying Nearby discovery/pairing messages.
pub const NEARBY_CHAR_UUID: &str = "d8d5c4a0-8f0a-4e7d-b9e1-706c70616911";
/// Characteristic carrying HTTP request and reply messages.
pub const HTTP_CHAR_UUID: &str = "d8d5c4a0-8f0a-4e7d-b9e1-706c70616913";
/// Bluetooth SIG Client Characteristic Configuration descriptor (standard value,
/// not Plain-owned; duplicated in the platform layer that writes it).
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
pub fn frame(data: &[u8], id: u32, sequence: u32, limit: usize) -> Result<Option<Vec<u8>>> {
    ensure!(!data.is_empty() && data.len() <= MAX_MESSAGE, "Invalid BLE message size");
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

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/protocols/ble/mod.rs"]
mod tests;
