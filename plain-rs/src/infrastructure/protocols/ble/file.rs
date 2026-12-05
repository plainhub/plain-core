//! Negotiate a reply key without encrypting the HTTP request.
use super::MAX_MESSAGE;
use plain_libs::anyhow::{Result, anyhow, ensure};
use plain_libs::crypto::{hpke, xchacha_decrypt_raw, xchacha_encrypt_raw};

const FILE: u8 = 0x81;
const REQUEST_OVERHEAD: usize = 1 + 32;
const REPLY: &[u8] = b"plainapp/ble-file/reply/v2";

pub struct ReplyKey([u8; 32]);

impl ReplyKey {
    pub fn seal(self, reply: &[u8]) -> Result<Vec<u8>> {
        let wire = xchacha_encrypt_raw(&self.0, reply)
            .ok_or_else(|| anyhow!("Cannot encrypt BLE file reply"))?;
        ensure!(wire.len() <= MAX_MESSAGE, "BLE file reply exceeds limit");
        Ok(wire)
    }

    pub fn open(self, reply: &[u8]) -> Result<Vec<u8>> {
        ensure!(reply.len() <= MAX_MESSAGE, "BLE file reply exceeds limit");
        xchacha_decrypt_raw(&self.0, reply)
            .ok_or_else(|| anyhow!("Invalid encrypted BLE file reply"))
    }
}

pub fn encode_request(public_key: &[u8; 32], request: &[u8]) -> Result<(Vec<u8>, ReplyKey)> {
    ensure!(
        request.len() <= MAX_MESSAGE - REQUEST_OVERHEAD,
        "BLE file request exceeds limit"
    );
    let (ephemeral, context) = hpke::setup_sender(public_key, request)
        .ok_or_else(|| anyhow!("Invalid BLE file recipient key"))?;
    let mut wire = Vec::with_capacity(REQUEST_OVERHEAD + request.len());
    wire.push(FILE);
    wire.extend_from_slice(&ephemeral);
    wire.extend_from_slice(request);
    Ok((wire, ReplyKey(*context.export(REPLY))))
}

pub fn is_file_request(request: &[u8]) -> bool {
    request.first() == Some(&FILE)
}

#[cfg(feature = "prefs")]
pub fn decode_request<'a>(
    prefs: &crate::features::prefs::Prefs,
    wire: &'a [u8],
) -> Result<(&'a [u8], ReplyKey)> {
    decode_request_with_key(
        &crate::features::prefs::security::encryption_private_key(prefs)?,
        wire,
    )
}

#[cfg(any(feature = "prefs", test))]
fn decode_request_with_key<'a>(secret: &[u8; 32], wire: &'a [u8]) -> Result<(&'a [u8], ReplyKey)> {
    ensure!(
        is_file_request(wire) && wire.len() <= MAX_MESSAGE,
        "Invalid BLE file request"
    );
    let (ephemeral, request) = wire[1..]
        .split_first_chunk::<32>()
        .ok_or_else(|| anyhow!("Truncated BLE file request"))?;
    // The plaintext request is bound to the reply key without adding bytes.
    let context = hpke::setup_recipient(secret, ephemeral, request)
        .ok_or_else(|| anyhow!("Invalid BLE file request key"))?;
    Ok((request, ReplyKey(*context.export(REPLY))))
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/protocols/ble/file.rs"]
mod tests;
