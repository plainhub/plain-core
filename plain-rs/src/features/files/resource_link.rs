pub use plain_libs::aad::ResourcePurpose;
use plain_libs::anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Scope {
    Session(String),
    Share(String),
}

impl Scope {
    fn parts(&self) -> (char, &str) {
        match self {
            Self::Session(id) => ('c', id),
            Self::Share(id) => ('s', id),
        }
    }

    fn aad(&self, purpose: ResourcePurpose) -> Vec<u8> {
        let (mode, owner) = self.parts();
        format!("{}.{mode}.{owner}", purpose.as_str()).into_bytes()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ResourceType {
    Media,
    AppFile,
    File,
    PackageIcon,
    SharedFile,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resource {
    pub r#type: ResourceType,
    pub id: String,
    /// Download name chosen by the client, e.g. "AppName-package.apk" for an
    /// installed app whose file on disk is "base.apk".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Resource {
    pub fn reference(path: &str) -> Self {
        let (r#type, id) = if let Some(id) = path.strip_prefix("fid:") {
            (ResourceType::AppFile, id)
        } else if let Some(id) = path.strip_prefix("pkgicon://") {
            (ResourceType::PackageIcon, id)
        } else {
            (ResourceType::File, path)
        };
        Self {
            r#type,
            id: id.into(),
            name: None,
        }
    }

    fn validate(&self, scope: &Scope) -> Result<()> {
        ensure!(!self.id.is_empty(), "Empty resource ID");
        ensure!(
            matches!(scope, Scope::Share(_)) == (self.r#type == ResourceType::SharedFile),
            "Invalid resource scope"
        );
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReferenceInput {
    client_id: String,
    path: String,
}

pub fn seal_reference(key: &[u8], payload: &str) -> Result<String> {
    let input: ReferenceInput = plain_libs::serde_json::from_str(payload)?;
    let scope = Scope::Session(input.client_id);
    seal(&scope, key, &Resource::reference(&input.path))
}

pub fn parse(envelope: &str) -> Result<(Scope, &str)> {
    ensure!(envelope.len() <= 32768, "Resource URL too long");
    let (mode, rest) = envelope
        .split_once('.')
        .ok_or_else(|| plain_libs::anyhow::anyhow!("Invalid resource envelope"))?;
    let (scope, payload) = match mode {
        "c" | "s" => {
            let (owner, payload) = rest
                .rsplit_once('.')
                .ok_or_else(|| plain_libs::anyhow::anyhow!("Invalid resource owner"))?;
            ensure!(
                !owner.is_empty() && owner.len() <= 4096,
                "Invalid resource owner"
            );
            (
                if mode == "c" {
                    Scope::Session(owner.into())
                } else {
                    Scope::Share(owner.into())
                },
                payload,
            )
        }
        _ => plain_libs::anyhow::bail!("Unknown resource mode"),
    };
    ensure!(
        !payload.is_empty()
            && payload
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
        "Invalid resource encoding"
    );
    Ok((scope, payload))
}

pub fn encrypt(scope: &Scope, purpose: ResourcePurpose, key: &[u8], plain: &[u8]) -> Result<String> {
    let bytes = plain_libs::crypto::xchacha_encrypt_raw_with_aad(key, plain, &scope.aad(purpose))
        .ok_or_else(|| plain_libs::anyhow::anyhow!("Invalid resource key"))?;
    let payload = plain_libs::utils::base64::base64_encode_url_safe(&bytes);
    let payload = payload.trim_end_matches('=');
    let (mode, owner) = scope.parts();
    let envelope = format!("{mode}.{owner}.{payload}");
    parse(&envelope)?;
    Ok(envelope)
}

pub fn decrypt(scope: &Scope, purpose: ResourcePurpose, key: &[u8], payload: &str) -> Result<Vec<u8>> {
    let bytes = plain_libs::utils::base64::base64_decode_checked(payload)?;
    plain_libs::crypto::xchacha_decrypt_raw_with_aad(key, &bytes, &scope.aad(purpose))
        .ok_or_else(|| plain_libs::anyhow::anyhow!("Invalid resource authentication"))
}

pub fn seal(scope: &Scope, key: &[u8], resource: &Resource) -> Result<String> {
    resource.validate(scope)?;
    encrypt(scope, ResourcePurpose::Fs, key, &plain_libs::serde_json::to_vec(resource)?)
}

pub fn open(scope: &Scope, key: &[u8], payload: &str) -> Result<Resource> {
    let resource: Resource = plain_libs::serde_json::from_slice(&decrypt(scope, ResourcePurpose::Fs, key, payload)?)?;
    resource.validate(scope)?;
    Ok(resource)
}

impl Resource {
    /// The requested download name, only when it is a plain file name.
    pub fn download_name(&self) -> Option<&str> {
        self.name.as_deref().filter(|name| {
            !name.is_empty()
                && name.len() <= 255
                && *name != "."
                && *name != ".."
                && !name.contains(['/', '\\', '\0'])
                && !name.chars().any(char::is_control)
        })
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-rs/unit/features/files/resource_link.rs"]
mod tests;
