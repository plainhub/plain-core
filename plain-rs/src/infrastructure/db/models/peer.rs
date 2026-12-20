use crate::features::chat::enums::DeviceType;
use crate::features::chat::enums::PeerStatus;
use crate::infrastructure::db::now_iso;
use plain_libs::utils::http_url::build_url;

/// Matches plain-app `DPeer` entity.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct DPeer {
    pub id: String,
    pub name: String,
    pub ip: String,
    /// Base64-encoded XChaCha20 shared key (ECDH-derived). Empty until paired.
    pub key: String,
    /// Base64-encoded raw Ed25519 public key (32 bytes).
    pub public_key: String,
    #[serde(skip)]
    pub encryption_public_key: Option<[u8; 32]>,
    pub status: PeerStatus,
    pub port: Option<u16>,
    pub device_type: DeviceType,
    /// Login session token (XChaCha20 shared key, base64). Empty when logged out.
    pub token: String,
    pub created_at: String,
    pub updated_at: String,
}

impl DPeer {
    pub fn new(id: &str, name: &str, ip: &str, port: Option<u16>, device_type: DeviceType) -> Self {
        let now = now_iso();
        Self {
            id: id.to_string(),
            name: name.to_string(),
            ip: ip.to_string(),
            key: String::new(),
            public_key: String::new(),
            encryption_public_key: None,
            status: PeerStatus::Unpaired,
            port,
            device_type,
            token: String::new(),
            created_at: now.clone(),
            updated_at: now,
        }
    }

    pub fn is_paired(&self) -> bool {
        self.status == PeerStatus::Paired
    }

    pub fn chat_key(&self) -> Result<[u8; 32], &'static str> {
        if !self.is_paired() {
            return Err("peer unpaired");
        }
        plain_libs::utils::base64::base64_decode(&self.key)
            .try_into().map_err(|_| "Invalid peer transport key")
    }

    pub(crate) fn outgoing_key(&self, channel: &str) -> Result<[u8; 32], &'static str> {
        if channel.is_empty() {
            self.chat_key()
        } else {
            self.encryption_public_key.ok_or("Channel member encryption key unavailable")
        }
    }

    pub fn base_url(&self) -> Option<String> {
        self.transport_url("https", "")
    }

    pub(crate) fn transport_url(&self, scheme: &str, path: &str) -> Option<String> {
        #[cfg(feature = "runtime")]
        if let Some(endpoint) = crate::infrastructure::transport::usb::address(&self.id)
            .and_then(plain_libs::protocols::network::registered)
        {
            return Some(build_url(scheme, &endpoint.ip().to_string(), endpoint.port(), path));
        }
        let port = self.port.filter(|port| *port > 0)?;
        (!self.ip.is_empty()).then(|| build_url(scheme, &self.ip, port, path))
    }

    pub fn peer_graphql_url(&self) -> Option<String> {
        self.base_url().map(|url| format!("{url}/peer_graphql"))
    }

    pub fn file_url(&self, file_id: &str) -> Option<String> {
        self.base_url()
            .map(|url| format!("{url}/fs?id={file_id}&action=PREVIEW"))
    }
}
