use plain_libs::anyhow::{Result, ensure};
use plain_libs::utils::{base64::{base64_decode_checked, base64_encode}, query::{percent_decode, url_encode}};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const PREFIX: &str = "plainapp://pair?request=";
const MAX_QR_LEN: usize = 2048;

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Payload {
    pub device_id: String,
    pub ips: Vec<String>,
    pub port: u16,
    pub signature_public_key_fingerprint: String,
}

pub fn fingerprint(public_key: &[u8; 32]) -> String {
    base64_encode(&Sha256::digest(public_key))
}

pub fn format(payload: &Payload) -> Result<String> {
    validate(payload)?;
    let code = format!("{PREFIX}{}", url_encode(&plain_libs::serde_json::to_string(payload)?));
    ensure!(code.len() <= MAX_QR_LEN, "Pairing QR exceeds limit");
    Ok(code)
}

pub fn parse(code: &str) -> Result<Payload> {
    ensure!(code.len() <= MAX_QR_LEN, "Pairing QR exceeds limit");
    let encoded = code.strip_prefix(PREFIX)
        .ok_or_else(|| plain_libs::anyhow::anyhow!("Invalid pairing QR"))?;
    let payload = plain_libs::serde_json::from_str(&percent_decode(encoded))?;
    validate(&payload)?;
    Ok(payload)
}

fn validate(payload: &Payload) -> Result<()> {
    ensure!(
        !payload.device_id.is_empty()
            && payload.device_id.len() <= 256
            && payload.port != 0
            && !payload.ips.is_empty()
            && payload.ips.len() <= 64
            && payload.ips.iter().all(|ip| ip.parse::<std::net::IpAddr>().is_ok())
            && base64_decode_checked(&payload.signature_public_key_fingerprint)
                .is_ok_and(|bytes| bytes.len() == 32 && base64_encode(&bytes) == payload.signature_public_key_fingerprint),
        "Invalid pairing QR"
    );
    Ok(())
}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/discovery/pairing_code.rs"]
mod tests;
