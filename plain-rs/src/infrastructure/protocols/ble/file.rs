//! Protect the file reference, range and complete reply before BLE fragmentation.
use super::MAX_MESSAGE;
use plain_libs::anyhow::{Result, anyhow, ensure};
use plain_libs::crypto::{hpke, xchacha_decrypt_raw, xchacha_encrypt_raw};

const SEALED: u8 = 0x80;
const REQUEST: &[u8] = b"plainapp/ble-file/request/v1";
const REPLY: &[u8] = b"plainapp/ble-file/reply/v1";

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

pub fn seal_request(public_key: &[u8; 32], request: &[u8]) -> Result<(Vec<u8>, ReplyKey)> {
    ensure!(
        request.len() <= MAX_MESSAGE - 49,
        "BLE file request exceeds limit"
    );
    let (ephemeral, context) = hpke::setup_sender(public_key, REQUEST)
        .ok_or_else(|| anyhow!("Invalid BLE file recipient key"))?;
    let key = ReplyKey(*context.export(REPLY));
    let ciphertext = context
        .seal(&[], request)
        .ok_or_else(|| anyhow!("Cannot encrypt BLE file request"))?;
    let mut wire = Vec::with_capacity(1 + ephemeral.len() + ciphertext.len());
    wire.push(SEALED);
    wire.extend_from_slice(&ephemeral);
    wire.extend_from_slice(&ciphertext);
    Ok((wire, key))
}

pub fn is_sealed(request: &[u8]) -> bool {
    request.first() == Some(&SEALED)
}

#[cfg(feature = "prefs")]
pub fn open_request(
    prefs: &crate::features::prefs::Prefs,
    wire: &[u8],
) -> Result<(Vec<u8>, ReplyKey)> {
    open_request_with_key(
        &crate::features::prefs::security::encryption_private_key(prefs)?,
        wire,
    )
}

fn open_request_with_key(secret: &[u8; 32], wire: &[u8]) -> Result<(Vec<u8>, ReplyKey)> {
    ensure!(
        is_sealed(wire) && wire.len() <= MAX_MESSAGE,
        "Invalid BLE file envelope"
    );
    let (ephemeral, ciphertext) = wire[1..]
        .split_first_chunk::<32>()
        .ok_or_else(|| anyhow!("Truncated BLE file envelope"))?;
    let context = hpke::setup_recipient(secret, ephemeral, REQUEST)
        .ok_or_else(|| anyhow!("Invalid BLE file request key"))?;
    let key = ReplyKey(*context.export(REPLY));
    let plaintext = context
        .open(&[], ciphertext)
        .ok_or_else(|| anyhow!("Invalid encrypted BLE file request"))?;
    Ok((plaintext, key))
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/infrastructure/protocols/ble/file.rs"]
mod tests;
