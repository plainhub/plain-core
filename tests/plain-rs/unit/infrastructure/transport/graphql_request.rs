use super::*;

fn id(time: i64, random: u8) -> RequestId {
    let mut bytes = [random; 16];
    bytes[..6].copy_from_slice(&time.to_be_bytes()[2..]);
    bytes[6] = (bytes[6] & 15) | 0x70;
    bytes[8] = (bytes[8] & 63) | 0x80;
    RequestId::parse(&Uuid::from_bytes(bytes).to_string()).unwrap()
}

#[test]
fn common_envelope_preserves_graphql_fields_and_replaces_caller_id() {
    let input = r#"{"requestId":"caller","query":"query Q { x }","variables":{"text":"a|b"},"operationName":"Q","extensions":{"test":true}}"#;
    let first = Envelope::new(input).unwrap();
    let second = Envelope::new(input).unwrap();
    assert_ne!(first.id(), second.id());
    assert!(first.id().is_some());
    let decoded = Envelope::parse(&first.json().unwrap()).unwrap();
    assert_eq!(Envelope::parse_id(&first.json().unwrap()), first.id());
    assert_eq!(decoded.request_id, first.request_id);
    assert_eq!(decoded.content, first.content);
    assert_eq!(decoded.content["variables"]["text"], "a|b");
    assert_eq!(decoded.content["operationName"], "Q");
    assert_eq!(decoded.content["extensions"]["test"], true);
    for bad in [
        "null",
        "[]",
        "invalid",
        r#"{"query":"x"}"#,
        r#"{"requestId":null}"#,
        r#"{"requestId":"a","requestId":"b"}"#,
        r#"{"signature":"s","requestId":"id","query":"x","variables":{}}"#,
    ] {
        assert!(Envelope::parse(bad).is_err(), "{bad}");
        assert!(Envelope::parse_id(bad).is_none(), "{bad}");
    }
}

#[test]
fn uuid_validation_and_freshness_are_shared_and_canonical() {
    assert!(
        Envelope::parse_id(r#"{"requestId":"00000000-0000-4000-8000-000000000000"}"#).is_none()
    );
    let request = id(10_000_000, 0xab);
    assert_eq!(request.timestamp(), 10_000_000);
    assert_eq!(
        RequestId::parse(&request.to_string().to_uppercase()),
        Some(request)
    );
    for bad in [
        "",
        "not-a-uuid",
        "00000000-0000-4000-8000-000000000000",
        "00000000-0000-7000-c000-000000000000",
        "00000000000070008000000000000000",
    ] {
        assert!(RequestId::parse(bad).is_none());
    }
    for window in [60_000, 1_800_000] {
        assert!(request.is_fresh(10_000_000 - window, window as u64));
        assert!(request.is_fresh(10_000_000 + window, window as u64));
        assert!(!request.is_fresh(10_000_000 - window - 1, window as u64));
        assert!(!request.is_fresh(10_000_000 + window + 1, window as u64));
    }
    assert!(!request.is_fresh(-1, u64::MAX));
}

#[test]
fn request_ids_are_isolated_by_client_and_scope_in_memory() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let path = directory.path().join("replay.db");
    let now = 10_000_000;
    let request = id(now, 0xab);
    let db = Db::open(&path).unwrap();
    assert!(request.admit(&db, "guest", "share-a", now));
    let upper = RequestId::parse(&request.to_string().to_uppercase()).unwrap();
    assert!(!upper.admit(&db, "guest", "share-a", now));
    assert!(request.admit(&db, "guest", "share-b", now));
    assert!(request.admit(&db, "peer_graphql:c", "share-a", now));
    assert!(id(now, 0xac).admit(&db, "guest", "share-a", now));
    drop(db);
    let db = Db::open(&path).unwrap();
    assert!(request.admit(&db, "guest", "share-a", now));
    assert!(!id(now - 60_001, 1).admit(&db, "guest", "share-a", now));
    assert!(!id(now + 60_001, 1).admit(&db, "guest", "share-a", now));
}

#[test]
fn peer_envelope_requires_only_the_flat_signed_fields() {
    let flat = r#"{"signature":"s","requestId":"id","query":"{ __typename }","variables":{}}"#;
    let parsed: SignedEnvelope = plain_libs::serde_json::from_str(flat).unwrap();
    assert_eq!(parsed.request_id, "id");
    for bad in [
        r#"{"signature":"s","request":{"requestId":"id","query":"x","variables":{}}}"#,
        r#"{"signature":"s","requestId":"id","query":"x"}"#,
        r#"{"signature":"s","requestId":"id","query":"x","variables":{},"operationName":"x"}"#,
        r#"{"signature":"s","requestId":"id","query":"x","query":"y","variables":{}}"#,
    ] {
        assert!(plain_libs::serde_json::from_str::<SignedEnvelope>(bad).is_err());
    }
}

#[test]
fn fresh_database_has_no_replay_storage() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let db = crate::infrastructure::db::Db::open(&dir.path().join("db.sqlite")).unwrap();
    let count: i64 = db
        .with_conn(|conn| {
            conn.query_row(
                "SELECT count(*) FROM sqlite_schema WHERE tbl_name = 'replay_receipts'",
                [],
                |row| row.get(0),
            )
        })
        .unwrap();
    assert_eq!(count, 0);
}
