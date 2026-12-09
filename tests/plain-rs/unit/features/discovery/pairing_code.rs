use super::*;
use plain_libs::serde_json::{json, to_value};

#[test]
fn code_carries_only_address_identity_and_fingerprint() {
    let (_, key) = plain_libs::crypto::ed25519_generate();
    let payload = Payload {
        device_id: "fixture".into(),
        ips: vec!["192.0.2.1".into(), "2001:db8::1".into()],
        port: 8443,
        signature_public_key_fingerprint: fingerprint(&key),
    };
    let code = format(&payload).unwrap();
    assert!(code.len() < 400);
    let value = to_value(parse(&code).unwrap()).unwrap();
    assert_eq!(value, json!({
        "deviceId":payload.device_id, "ips":payload.ips, "port":8443,
        "signaturePublicKeyFingerprint":fingerprint(&key)
    }));

    for (field, value) in [
        ("signaturePublicKey", json!(base64_encode(&key))),
        ("kemPublicKey", json!("unexpected")),
        ("signaturePublicKeyFingerprint", json!("not a fingerprint")),
        ("port", json!(0)),
    ] {
        let mut changed = to_value(&payload).unwrap();
        changed[field] = value;
        assert!(parse(&format!("{PREFIX}{}", url_encode(&changed.to_string()))).is_err());
    }
    assert!(parse("https://example.test").is_err());
}
