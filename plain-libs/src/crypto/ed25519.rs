use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};

use crate::utils::base64::{base64_decode, base64_encode};

pub fn ed25519_generate() -> ([u8; 64], [u8; 32]) {
    let mut secret = [0; 32];
    super::gen_random(&mut secret);
    let keypair = ed25519_keypair_from_seed(&secret);
    (keypair, keypair[32..].try_into().unwrap())
}

pub fn ed25519_keypair_from_seed(seed: &[u8; 32]) -> [u8; 64] {
    SigningKey::from_bytes(seed).to_keypair_bytes()
}

fn signing_key(bytes: &[u8]) -> Option<SigningKey> {
    SigningKey::from_keypair_bytes(bytes.try_into().ok()?).ok()
}

pub fn ed25519_public_from_keypair(keypair_bytes: &[u8]) -> Option<[u8; 32]> {
    Some(signing_key(keypair_bytes)?.verifying_key().to_bytes())
}

pub fn ed25519_sign(keypair_bytes: &[u8], message: &[u8]) -> String {
    let Some(key) = signing_key(keypair_bytes) else {
        return String::new();
    };
    base64_encode(&key.sign(message).to_bytes())
}

pub fn ed25519_valid_public_key(public_key: &[u8; 32]) -> bool {
    VerifyingKey::from_bytes(public_key).is_ok_and(|key| !key.is_weak())
}

pub fn ed25519_verify(public_key_b64: &str, message: &[u8], signature_b64: &str) -> bool {
    let Ok(signature) = Signature::from_slice(&base64_decode(signature_b64)) else {
        return false;
    };
    VerifyingKey::try_from(base64_decode(public_key_b64).as_slice())
        .is_ok_and(|key| key.verify_strict(message, &signature).is_ok())
}
