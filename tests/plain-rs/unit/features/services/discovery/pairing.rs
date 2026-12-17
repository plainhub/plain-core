use super::*;
fn device() -> Device {
    Device {
        name: "Fixture".into(),
        port: 2443,
        device_type: crate::features::chat::enums::DeviceType::Phone,
        ips: vec!["127.0.0.1".into()],
        aware_supported: false,
        remote_access: false,
    }
}
fn prefs(dir: &std::path::Path, id: &str) -> Prefs {
    let prefs = Prefs::load(&dir.join(format!("{id}.json"))).unwrap();
    let (kp, _pubkey) = plain_libs::crypto::ed25519_generate();
    prefs.set("client_id", id).unwrap();
    prefs
        .set(
            "signature_private_key",
            plain_libs::utils::base64::base64_encode(&kp[..32]),
        )
        .unwrap();
    crate::features::prefs::security::bootstrap(&prefs).unwrap();
    prefs
}
fn signed_cancel(prefs: &Prefs, request: &PairingRequest, to: &str) -> PairingCancel {
    let keypair = signing_keypair(prefs).unwrap();
    let mut value = PairingCancel {
        from_id: request.from_id.clone(),
        to_id: to.into(),
        request_signature: request.payload.signature.clone(),
        signature_public_key: request.payload.signature_public_key.clone(),
        timestamp: plain_libs::utils::dbtime::now_millis(),
        signature: String::new(),
    };
    value.signature = plain_libs::crypto::ed25519_sign(&keypair, value.signature_data().as_bytes());
    value
}

fn target(prefs: &Prefs, id: &str) -> Target {
    Target {
        device_id: id.into(),
        device_name: id.into(),
        device_ip: "127.0.0.1".into(),
        device_port: 2443,
        device_public_key: plain_libs::utils::base64::base64_encode(
            &signing_keypair(prefs).unwrap()[32..],
        ),
    }
}
#[test]
fn signed_request_response_bind_recipient_identity_and_ml_kem() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let a = prefs(dir.path(), "706c6169-fdbb-865c-ab5a-2260e9b9f142");
    let b = prefs(dir.path(), "706c6169-e28a-8959-996d-cc20540e4c47");
    let c = prefs(dir.path(), "706c6169-b201-8698-bbcd-44140e826ea8");
    let (req, ak) = request(&a, device(), &target(&b, "706c6169-e28a-8959-996d-cc20540e4c47")).unwrap();
    assert!(security::verify_request(&req));
    let (reply, bk) = response(&b, req.clone(), true, device()).unwrap().unwrap();
    let PairingReply::Accept(reply) = reply else { panic!("Expected acceptance") };
    assert!(security::verify_accept(
        &reply,
        &target(&b, "706c6169-e28a-8959-996d-cc20540e4c47").device_public_key
    ));
    assert!(!security::verify_accept(
        &reply,
        &target(&c, "706c6169-b201-8698-bbcd-44140e826ea8").device_public_key
    ));
    assert!(response(&c, req.clone(), true, device()).is_err());
    let decode = plain_libs::utils::base64::base64_decode;
    assert_eq!(decode(&req.payload.kem_public_key).len(), 1184);
    assert_eq!(decode(&reply.kem_ciphertext).len(), 1088);
    assert_eq!(ak.decapsulate(&reply.kem_ciphertext).unwrap().as_ref(), bk.unwrap().as_ref());
    assert!(ak.decapsulate(&reply.kem_ciphertext[..44]).is_err());

    let mut legacy = plain_libs::serde_json::to_value(&req.payload).unwrap();
    legacy.as_object_mut().unwrap().remove("kemPublicKey");
    legacy["ecdhPublicKey"] = json!("legacy key");
    assert!(plain_libs::serde_json::from_value::<PairingRequestPayload>(legacy).is_err());
    let mut forged = req.clone();
    forged.target_public_key = target(&c, "706c6169-b201-8698-bbcd-44140e826ea8").device_public_key;
    assert!(!security::verify_request(&forged));
    let mut forged = reply;
    let mut changed = decode(&forged.kem_ciphertext);
    changed[0] ^= 1;
    forged.kem_ciphertext = plain_libs::utils::base64::base64_encode(&changed);
    assert!(!security::verify_accept(
        &forged,
        &target(&b, "706c6169-e28a-8959-996d-cc20540e4c47").device_public_key
    ));
    let (denied, key) = response(&b, req.clone(), false, device()).unwrap().unwrap();
    let PairingReply::Reject(denied) = denied else { panic!("Expected rejection") };
    assert_eq!(denied.request_id, req.payload.request_id());
    assert!(security::verify_reject(&denied, &target(&b, "706c6169-e28a-8959-996d-cc20540e4c47").device_public_key));
    assert!(!security::verify_reject(&denied, &target(&c, "706c6169-b201-8698-bbcd-44140e826ea8").device_public_key));
    assert_eq!(plain_libs::serde_json::to_value(&denied).unwrap().as_object().unwrap().len(), 2);
    assert!(key.is_none());
    for timestamp in [i64::MIN, i64::MAX] {
        let mut bad = req.clone();
        bad.payload.timestamp = timestamp;
        assert!(response(&b, bad, true, device()).unwrap().is_none());
    }
}
#[test]
fn incoming_cancel_matches_current_signed_invitation() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let a = prefs(dir.path(), "706c6169-fdbb-865c-ab5a-2260e9b9f142");
    let b = prefs(dir.path(), "706c6169-e28a-8959-996d-cc20540e4c47");
    let sessions = Sessions::default();
    let (old, _) = request(&a, device(), &target(&b, "706c6169-e28a-8959-996d-cc20540e4c47")).unwrap();
    assert_eq!(receive_request(&sessions, &old), Some(true));
    assert_eq!(receive_request(&sessions, &old), Some(false));
    let (new, _) = request(&a, device(), &target(&b, "706c6169-e28a-8959-996d-cc20540e4c47")).unwrap();
    assert_eq!(receive_request(&sessions, &new), Some(true));
    assert!(
        receive_cancel(&b, &sessions, signed_cancel(&a, &old, "706c6169-e28a-8959-996d-cc20540e4c47"))
            .unwrap()
            .is_null()
    );
    let mut forged = signed_cancel(&a, &new, "706c6169-e28a-8959-996d-cc20540e4c47");
    forged.signature.clear();
    assert!(receive_cancel(&b, &sessions, forged).unwrap().is_null());
    assert_eq!(
        receive_cancel(&b, &sessions, signed_cancel(&a, &new, "706c6169-e28a-8959-996d-cc20540e4c47")).unwrap()["deviceId"],
        "706c6169-fdbb-865c-ab5a-2260e9b9f142"
    );
    assert!(
        sessions
            .incoming_target("706c6169-fdbb-865c-ab5a-2260e9b9f142", &new.payload.signature)
            .is_none()
    );
}
#[test]
fn cancellation_is_bound_to_generation_and_private_key_never_serialized() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let a = prefs(dir.path(), "706c6169-fdbb-865c-ab5a-2260e9b9f142");
    let b = prefs(dir.path(), "706c6169-e28a-8959-996d-cc20540e4c47");
    let sessions = Sessions::default();
    let value = start(&a, &sessions, target(&b, "706c6169-e28a-8959-996d-cc20540e4c47"), device()).unwrap();
    assert!(value.get("privateKey").is_none());
    assert!(cancel(&a, &sessions, "706c6169-e28a-8959-996d-cc20540e4c47", Some("stale")).unwrap().is_null());
    assert_eq!(
        cancel(&a, &sessions, "706c6169-e28a-8959-996d-cc20540e4c47", value["ticket"]["generation"].as_str()).unwrap()["cancel"]["toId"],
        "706c6169-e28a-8959-996d-cc20540e4c47"
    );
}
