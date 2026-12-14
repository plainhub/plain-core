use super::*;

#[test]
fn gen_random_produces_distinct_buffers() {
    let mut a = [0u8; 32];
    let mut b = [0u8; 32];
    gen_random(&mut a);
    gen_random(&mut b);
    assert_ne!(a, b);
}

#[test]
fn random_bytes_are_distinct() {
    assert_ne!(random_bytes(32), random_bytes(32));
    assert!(random_bytes(0).is_empty());
}

#[test]
fn gen_token_is_unique_and_base64_padded() {
    let t = gen_token();
    assert_eq!(t.len(), 44);
    assert!(t.ends_with('='));
    assert!(
        t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/' || c == '=')
    );
    assert_ne!(t, gen_token());
}

#[test]
fn xchacha_nonce_is_fresh_per_call() {
    let key = [7u8; 32];
    let c1 = xchacha_encrypt_raw(&key, b"hello").unwrap();
    let c2 = xchacha_encrypt_raw(&key, b"hello").unwrap();
    assert_ne!(&c1[..24], &c2[..24]);
    assert_ne!(c1, c2);
}

#[test]
fn ed25519_rejects_tampered_messages_and_signatures() {
    let keypair = ed25519_keypair_from_seed(&[7; 32]);
    let public_key = base64_encode(&keypair[32..]);
    let message = b"plainapp signature regression";
    let signature = ed25519_sign(&keypair, message);

    assert!(ed25519_verify(&public_key, message, &signature));
    assert!(!ed25519_verify(&public_key, b"different message", &signature));
    let mut changed = crate::utils::base64::base64_decode(&signature);
    changed[0] ^= 1;
    assert!(!ed25519_verify(&public_key, message, &base64_encode(&changed)));
    assert!(!ed25519_verify(&public_key, message, &base64_encode(&changed[..63])));
}

#[test]
fn ed25519_rejects_truncated_oversized_and_mismatched_keypairs() {
    let mut keypair = ed25519_keypair_from_seed(&[7; 32]).to_vec();
    keypair.push(0);
    for invalid in [&keypair[..32], &keypair[..63], &keypair[..65]] {
        assert_eq!(ed25519_public_from_keypair(invalid), None);
        assert!(ed25519_sign(invalid, b"message").is_empty());
    }
    keypair[32] ^= 1;
    assert_eq!(ed25519_public_from_keypair(&keypair[..64]), None);
    assert!(ed25519_sign(&keypair[..64], b"message").is_empty());
}
