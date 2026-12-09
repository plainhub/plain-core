use super::*;

fn signing_public_key(seed: u8) -> String {
    let keypair = plain_libs::crypto::ed25519_keypair_from_seed(&[seed; 32]);
    plain_libs::utils::base64::base64_encode(&keypair[32..])
}

fn facts() -> Facts {
    Facts {
        id: "peer".into(),
        name: "name ' 中文".into(),
        ip: "127.0.0.1".into(),
        port: 2443,
        device_type: DeviceType::Phone,
        key: plain_libs::utils::base64::base64_encode(&[1; 32]),
        public_key: signing_public_key(2),
        encryption_public_key: plain_libs::utils::base64::base64_encode(&[41; 32]),
    }
}
#[test]
fn repairing_preserves_creation_and_independent_token_and_rolls_back_errors() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let first = save(&db, facts()).unwrap();
    assert_eq!(first.ip, "127.0.0.1");
    db.with_conn(|c| {
        c.execute(
            "UPDATE peers SET manage_token=?1,created_at='2000-01-01T00:00:00.000Z' WHERE id='peer'",
            [[50u8; 32]],
        )
    })
    .unwrap();
    let mut next = facts();
    next.key = plain_libs::utils::base64::base64_encode(&[3; 32]);
    let updated = save(&db, next).unwrap();
    assert_eq!(updated.token, plain_libs::utils::base64::base64_encode(&[50; 32]));
    assert_eq!(updated.created_at, "2000-01-01T00:00:00.000Z");
    assert_eq!(
        updated.key,
        plain_libs::utils::base64::base64_encode(&[3; 32])
    );
    db.with_conn(|c|c.execute_batch("CREATE TRIGGER fail_pair BEFORE UPDATE ON peers BEGIN SELECT RAISE(ABORT,'fixture failure'); END;")).unwrap();
    assert!(save(&db, facts()).is_err());
    assert_eq!(db.get_peer_by_id("peer").unwrap().key, updated.key);
    let mut invalid = facts();
    invalid.key = "bad".into();
    assert!(save(&db, invalid).is_err());
}

#[test]
fn a_known_signing_identity_cannot_be_replaced_by_repairing() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let previous = save(&db, facts()).unwrap();
    let mut replacement = facts();
    replacement.public_key = signing_public_key(9);
    replacement.key = plain_libs::utils::base64::base64_encode(&[8; 32]);
    assert!(save(&db, replacement).is_err());
    let current = db.get_peer_by_id("peer").unwrap();
    assert_eq!(current.public_key, previous.public_key);
    assert_eq!(current.key, previous.key);
}

#[test]
fn a_known_encryption_key_cannot_be_replaced_by_repairing() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let previous = save(&db, facts()).unwrap();
    let mut replacement = facts();
    replacement.encryption_public_key = plain_libs::utils::base64::base64_encode(&[42; 32]);
    assert!(save(&db, replacement.clone()).is_err());
    replacement.public_key = replacement.public_key.trim_end_matches('=').to_owned();
    assert!(save_confirmed(&db, replacement, Some(&previous.public_key), None).is_err());
    assert_eq!(db.get_peer_by_id("peer").unwrap().encryption_public_key, previous.encryption_public_key);
}

#[test]
fn confirmed_signing_identity_updates_both_keys_and_the_management_grant() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let previous = save(&db, facts()).unwrap();
    let encode = plain_libs::utils::base64::base64_encode;
    let mut replacement = facts();
    replacement.public_key = signing_public_key(9);
    replacement.encryption_public_key = encode(&[10; 32]);
    let token = encode(&[11; 32]);
    let updated = save_confirmed(
        &db, replacement.clone(), Some(&previous.public_key), Some(&token),
    ).unwrap();
    assert_eq!(updated.public_key, replacement.public_key);
    assert_eq!(updated.encryption_public_key, Some([10; 32]));
    assert_eq!(updated.token, token);
    assert!(save_confirmed(&db, replacement, Some(&previous.public_key), None).is_err());
}

#[test]
fn unpair_removes_management_access_before_chat_only_repairing_and_preserves_history() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let original = save(&db, facts()).unwrap();
    db.with_conn(|connection| {
        connection.execute(
            "UPDATE peers SET manage_token=?1 WHERE id='peer'",
            [[51u8; 32]],
        )
    })
    .unwrap();
    let chat = crate::infrastructure::db::DChat::new(
        "me",
        "peer",
        "",
        r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"saved message"}}"#,
    );
    crate::infrastructure::db::chat_store::messages::save(
        &db,
        std::slice::from_ref(&chat),
        crate::infrastructure::db::chat_store::SaveMode::Insert,
    )
    .unwrap();
    assert!(crate::infrastructure::db::chat_store::peers::unpair(&db, "peer").unwrap());
    let unpaired = crate::infrastructure::db::chat_store::peers::get(&db, "peer")
        .unwrap()
        .unwrap();
    assert_eq!(unpaired.status, PeerStatus::Unpaired);
    assert!(unpaired.token.is_empty());
    assert_eq!(unpaired.public_key, original.public_key);
    let repaired = save(&db, facts()).unwrap();
    assert_eq!(repaired.status, PeerStatus::Paired);
    assert!(repaired.token.is_empty());
    assert_eq!(repaired.created_at, original.created_at);
    assert_eq!(
        crate::infrastructure::db::chat_store::messages::get(&db, &chat.id)
            .unwrap()
            .unwrap()
            .content,
        chat.content
    );
}


#[test]
fn pairing_rejects_unusable_encryption_key_before_creating_peer() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let mut peer = facts();
    peer.encryption_public_key = plain_libs::utils::base64::base64_encode(&[0; 32]);
    assert!(save(&db, peer).is_err());
    assert!(crate::infrastructure::db::chat_store::peers::get(&db, "peer").unwrap().is_none());
}

#[test]
fn pairing_rejects_weak_signing_key_without_creating_or_replacing_peer() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let mut weak = facts();
    weak.public_key = plain_libs::utils::base64::base64_encode(&[0; 32]);
    assert_eq!(
        save(&db, weak.clone()).err().map(|error| error.to_string()).as_deref(),
        Some("Invalid peer signing key")
    );
    assert!(crate::infrastructure::db::chat_store::peers::get(&db, "peer").unwrap().is_none());

    let original = save(&db, facts()).unwrap();
    assert_eq!(
        save_confirmed(&db, weak, Some(&original.public_key), None)
            .err().map(|error| error.to_string()).as_deref(),
        Some("Invalid peer signing key")
    );
    assert_eq!(db.get_peer_by_id("peer").unwrap().public_key, original.public_key);
}
