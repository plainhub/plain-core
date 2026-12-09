use crate::infrastructure::signature::SignaturePurpose;
use serde::{Deserialize, Serialize};

use crate::features::chat::enums::DeviceType;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PairingRequest {
    pub to_id: String,
    pub target_public_key: String,
    pub from_id: String,
    #[serde(default)]
    pub from_ip: String,
    #[serde(flatten)]
    pub payload: PairingRequestPayload,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PairingRequestPayload {
    pub from_name: String,
    pub port: u16,
    pub device_type: DeviceType,
    pub kem_public_key: String,
    pub signature_public_key: String,
    pub encryption_public_key: String,
    pub timestamp: i64,
    #[serde(default)]
    pub ips: Vec<String>,
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub aware_supported: bool,
    pub remote_access: bool,
}

impl PairingRequestPayload {
    pub(crate) fn has_kem_public_key(&self) -> bool {
        plain_libs::utils::base64::base64_decode(&self.kem_public_key).len() == 1184
    }

    pub fn request_id(&self) -> String {
        request_id(&self.signature)
    }
}

pub fn request_id(signature: &str) -> String {
    use sha2::{Digest, Sha256};
    plain_libs::utils::base64::base64_encode(&Sha256::digest(signature.as_bytes()))
}

impl PairingRequest {
    pub fn signature_data(&self) -> String {
        plain_libs::serde_json::json!([
            SignaturePurpose::PairRequest,
            self.from_id,
            self.payload.signature_public_key,
            self.payload.encryption_public_key,
            self.to_id,
            self.target_public_key,
            self.payload.from_name,
            self.payload.port,
            self.payload.device_type.as_str(),
            self.payload.kem_public_key,
            self.payload.timestamp,
            self.payload.ips,
            self.payload.aware_supported,
            self.payload.remote_access,
        ])
        .to_string()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PairingAccept {
    pub request_id: String,
    pub encryption_public_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature_public_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_name: Option<String>,
    pub port: u16,
    pub device_type: DeviceType,
    pub kem_ciphertext: String,
    #[serde(default)]
    pub ips: Vec<String>,
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub aware_supported: bool,
}

impl PairingAccept {
    pub(crate) fn has_kem_ciphertext(&self) -> bool {
        plain_libs::utils::base64::base64_decode(&self.kem_ciphertext).len() == 1088
    }

    pub fn signature_data(&self) -> String {
        plain_libs::serde_json::json!([
            SignaturePurpose::PairingAccept,
            self.request_id,
            self.signature_public_key,
            self.encryption_public_key,
            self.from_name,
            self.port,
            self.device_type.as_str(),
            self.kem_ciphertext,
            self.ips,
            self.aware_supported,
        ])
        .to_string()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PairingReject {
    pub request_id: String,
    pub signature: String,
}
impl PairingReject {
    pub fn signature_data(&self) -> String {
        plain_libs::serde_json::json!([SignaturePurpose::PairingReject, self.request_id]).to_string()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "kind", content = "payload", deny_unknown_fields)]
pub enum PairingReply {
    #[serde(rename = "PAIRING_ACCEPT")]
    Accept(PairingAccept),
    #[serde(rename = "PAIRING_REJECT")]
    Reject(PairingReject),
}
impl PairingReply {
    pub fn request_id(&self) -> &str {
        match self { Self::Accept(value) => &value.request_id, Self::Reject(value) => &value.request_id }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct PairingCancel {
    pub from_id: String,
    pub to_id: String,
    pub request_signature: String,
    pub signature_public_key: String,
    pub timestamp: i64,
    pub signature: String,
}
impl PairingCancel {
    pub fn signature_data(&self) -> String {
        plain_libs::serde_json::json!([
            SignaturePurpose::PairCancel,
            self.from_id,
            self.to_id,
            self.request_signature,
            self.signature_public_key,
            self.timestamp,
        ])
        .to_string()
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/peers/pairing/protocol.rs"]
mod tests;
