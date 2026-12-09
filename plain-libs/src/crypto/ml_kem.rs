use aws_lc_rs::kem::{DecapsulationKey, EncapsulationKey, ML_KEM_768};
pub use aws_lc_rs::kem::SharedSecret;

use crate::anyhow::{Result, anyhow};
use crate::utils::base64::{base64_decode_checked, base64_encode};

pub struct PairingKey(DecapsulationKey);

impl PairingKey {
    pub fn generate() -> Result<Self> {
        DecapsulationKey::generate(&ML_KEM_768)
            .map(Self)
            .map_err(|_| anyhow!("Could not generate pairing key"))
    }

    pub fn public_key(&self) -> Result<String> {
        let key = self.0.encapsulation_key().map_err(|_| anyhow!("Missing pairing public key"))?;
        let bytes = key.key_bytes().map_err(|_| anyhow!("Could not encode pairing public key"))?;
        Ok(base64_encode(bytes.as_ref()))
    }

    pub fn decapsulate(&self, ciphertext: &str) -> Result<SharedSecret> {
        let bytes = base64_decode_checked(ciphertext)?;
        self.0.decapsulate(bytes.as_slice().into())
            .map_err(|_| anyhow!("Invalid pairing ciphertext"))
    }
}

pub fn encapsulate(public_key: &str) -> Result<(String, SharedSecret)> {
    let bytes = base64_decode_checked(public_key)?;
    let key = EncapsulationKey::new(&ML_KEM_768, &bytes)
        .map_err(|_| anyhow!("Invalid pairing public key"))?;
    let (ciphertext, secret) = key.encapsulate()
        .map_err(|_| anyhow!("Could not encapsulate pairing key"))?;
    Ok((base64_encode(ciphertext.as_ref()), secret))
}
