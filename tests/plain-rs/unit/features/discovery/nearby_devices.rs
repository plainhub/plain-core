use super::*;

fn qr_code(id: &str, port: u16) -> String {
    pairing_code::format(&pairing_code::Payload {
        device_id: id.into(),
        ips: vec!["192.0.2.1".into()],
        port,
        signature_public_key_fingerprint: pairing_code::fingerprint(&[7; 32]),
    })
    .unwrap()
}

#[test]
fn scanned_code_preserves_discovered_identity_and_expires_independently() {
    let devices = Devices::default();
    let now = Instant::now();
    assert!(devices.scan_pairing_qr_at("ordinary text", now).is_err());
    assert!(devices.snapshot_at(now).devices.is_empty());

    let preview = devices
        .scan_pairing_qr_at(&qr_code("peer", 9001), now)
        .unwrap();
    assert_eq!(preview.port, 9001);
    assert!(preview.signature_public_key.is_empty());
    assert!(!devices.contains_discovered("peer"));
    assert_eq!(
        devices.snapshot_at(now).devices[0].discovery_methods,
        [DiscoveryMethod::Qr]
    );

    let mut advertised = device("peer", DiscoveryMethod::Lan);
    let (_, public_key) = plain_libs::crypto::ed25519_generate();
    advertised.signature_public_key = plain_libs::utils::base64::base64_encode(&public_key);
    devices.seen_at(advertised.clone(), now).unwrap();
    let snapshot = devices.snapshot_at(now);
    assert_eq!(snapshot.devices.len(), 1);
    assert_eq!(snapshot.devices[0].ips, advertised.ips);
    assert_eq!(snapshot.devices[0].port, advertised.port);
    assert_eq!(
        snapshot.devices[0].signature_public_key,
        advertised.signature_public_key
    );
    assert_eq!(
        snapshot.devices[0].discovery_methods,
        [DiscoveryMethod::Lan, DiscoveryMethod::Qr]
    );
    let (discovered, scanned) = devices.pairing("peer");
    assert_eq!(discovered.unwrap().port, advertised.port);
    let scanned = scanned.unwrap();
    assert_eq!(scanned.port, 9001);
    assert_eq!(scanned.fingerprint, pairing_code::fingerprint(&[7; 32]));
    assert!(scanned.active_at(now + RESPONSE_TIMEOUT - Duration::from_millis(1)));
    assert!(!scanned.active_at(now + RESPONSE_TIMEOUT));
    assert_eq!(
        devices.snapshot_at(now + RESPONSE_TIMEOUT).devices[0].discovery_methods,
        [DiscoveryMethod::Lan]
    );

    let next = now + RESPONSE_TIMEOUT;
    devices
        .scan_pairing_qr_at(&qr_code("peer", 9002), next)
        .unwrap();
    devices.finish_qr_pairing("peer", &scanned);
    let replacement = devices.pairing("peer").1.unwrap();
    assert_eq!(replacement.port, 9002);
    devices.finish_qr_pairing("peer", &replacement);
    assert!(devices.pairing("peer").1.is_none());
    assert!(devices.contains_discovered("peer"));
}

#[test]
fn qr_capacity_and_failed_lan_probe_preserve_independent_evidence() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let db = crate::infrastructure::db::Db::open(&dir.path().join("nearby.db")).unwrap();
    let devices = Devices::default();
    let now = Instant::now();
    for index in 0..MAX_SCANNED {
        devices
            .scan_pairing_qr_at(&qr_code(&index.to_string(), 9001), now)
            .unwrap();
    }
    assert!(
        devices
            .scan_pairing_qr_at(&qr_code("overflow", 9001), now)
            .is_err()
    );
    devices
        .scan_pairing_qr_at(&qr_code("0", 9002), now)
        .unwrap();

    let observed = device("0", DiscoveryMethod::Lan);
    devices
        .scanning(true, false, vec![observed.cache()])
        .unwrap();
    assert!(devices.contains_discovered("0"));
    devices.seen_at(observed, now).unwrap();
    let probes = devices
        .stale_at(&db, now + Duration::from_secs(61))
        .unwrap();
    assert_eq!(probes.len(), 1);
    assert!(devices.verified(&db, &probes[0], false).unwrap());
    assert!(!devices.contains_discovered("0"));
    assert_eq!(devices.pairing("0").1.unwrap().port, 9002);
    assert!(
        devices
            .snapshot_at(now + RESPONSE_TIMEOUT)
            .devices
            .is_empty()
    );
    devices
        .scan_pairing_qr_at(&qr_code("overflow", 9001), now + RESPONSE_TIMEOUT)
        .unwrap();
    assert_eq!(devices.snapshot_at(now + RESPONSE_TIMEOUT).devices.len(), 1);
}
fn device(id: &str, method: DiscoveryMethod) -> Device {
    Device {
        id: id.into(),
        name: "Fixture".into(),
        ips: vec!["10.0.0.1".into()],
        port: 2443,
        device_type: crate::features::chat::enums::DeviceType::Phone,
        version: "1".into(),
        platform: "test".into(),
        last_seen_at: crate::infrastructure::db::now_iso(),
        remote_access: false,
        signature_public_key: String::new(),
        discovery_methods: vec![method],
    }
}
#[test]
fn scanning_restores_cached_remote_access_and_pairing_key() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let path = directory.path().join("nearby.db");
    let db = crate::infrastructure::db::Db::open(&path).unwrap();
    let cases = [("disabled", false), ("enabled", true)];
    for (id, remote_access) in cases {
        let mut observed = device(id, DiscoveryMethod::Lan);
        observed.remote_access = remote_access;
        observed.signature_public_key = plain_libs::utils::base64::base64_encode(&[49; 32]);
        crate::infrastructure::db::chat_store::nearby::save(&db, &observed.cache()).unwrap();
    }
    drop(db);
    let db = crate::infrastructure::db::Db::open(&path).unwrap();
    let cached = crate::infrastructure::db::chat_store::nearby::all(&db).unwrap();
    let devices = Devices::default();
    devices.scanning(true, false, cached).unwrap();
    let snapshot = devices.snapshot();
    assert_eq!(snapshot.devices.len(), cases.len());
    for (id, remote_access) in cases {
        let restored = snapshot.devices.iter().find(|device| device.id == id).unwrap();
        assert_eq!(restored.remote_access, remote_access);
        assert_eq!(restored.signature_public_key, plain_libs::utils::base64::base64_encode(&[49; 32]));
        assert_eq!(restored.discovery_methods, [DiscoveryMethod::Lan]);
    }
}

#[test]
fn successful_address_probe_does_not_update_the_discovery_timestamp() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = crate::infrastructure::db::Db::open(&directory.path().join("nearby.db")).unwrap();
    let devices = Devices::default();
    devices.scanning(true, false, vec![]).unwrap();
    let mut observed = device("probe", DiscoveryMethod::Lan);
    observed.last_seen_at = "2000-01-01T00:00:00.000Z".into();
    crate::infrastructure::db::chat_store::nearby::save(&db, &observed.cache()).unwrap();
    let now = Instant::now();
    devices.seen_at(observed.clone(), now).unwrap();
    let probes = devices.stale_at(&db, now + Duration::from_secs(61)).unwrap();
    assert!(devices.verified(&db, &probes[0], true).unwrap());
    let cached = crate::infrastructure::db::chat_store::nearby::all(&db).unwrap();
    assert_eq!(cached[0].last_seen_at, observed.last_seen_at);
    assert_eq!(devices.snapshot().devices[0].last_seen_at, observed.last_seen_at);
}

#[test]
fn merges_methods_and_ips_across_repeated_observations() {
    let devices = Devices::default();
    let t = Instant::now();
    devices.seen_at(device("one", DiscoveryMethod::Ble), t).unwrap();
    let mut next = device("one", DiscoveryMethod::Lan);
    next.ips.push("10.0.0.2".into());
    devices.seen_at(next.clone(), t + Duration::from_millis(999)).unwrap();
    devices.seen_at(next, t + Duration::from_secs(1)).unwrap();
    devices.seen_at(device("two", DiscoveryMethod::Lan), t).unwrap();
    devices.seen_at(device("two", DiscoveryMethod::Lan), t).unwrap();
    devices.forget("two");
    let snapshot = devices.snapshot();
    assert_eq!(snapshot.devices.len(), 1);
    assert_eq!(snapshot.devices[0].ips, vec!["10.0.0.1", "10.0.0.2"]);
    assert_eq!(
        snapshot.devices[0].discovery_methods,
        vec![DiscoveryMethod::Ble, DiscoveryMethod::Lan]
    );
}
#[test]
fn stale_probe_cannot_remove_a_new_sighting_or_new_cached_version() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let db = crate::infrastructure::db::Db::open(&dir.path().join("test.db")).unwrap();
    let devices = Devices::default();
    devices.scanning(true, false, vec![]).unwrap();
    let t = Instant::now();
    devices
        .seen_at(device("one", DiscoveryMethod::Lan), t)
        .unwrap();
    let old = devices
        .stale_at(&db, t + Duration::from_secs(61))
        .unwrap()
        .pop()
        .unwrap();
    devices
        .seen_at(
            device("one", DiscoveryMethod::Ble),
            t + Duration::from_secs(62),
        )
        .unwrap();
    assert!(!devices.verified(&db, &old, false).unwrap());
    assert_eq!(devices.snapshot().devices.len(), 1);
    let stale = devices
        .stale_at(&db, t + Duration::from_secs(124))
        .unwrap()
        .pop()
        .unwrap();
    let mut newer = stale.device.cache();
    newer.last_seen_at = "2099-01-01T00:00:00.000Z".into();
    crate::infrastructure::db::chat_store::nearby::save(&db, &newer).unwrap();
    assert!(!devices.verified(&db, &stale, false).unwrap());
    assert_eq!(
        crate::infrastructure::db::chat_store::nearby::all(&db)
            .unwrap()
            .len(),
        1
    );
    crate::infrastructure::db::chat_store::nearby::delete(&db, "one").unwrap();
    let stale = devices
        .stale_at(&db, t + Duration::from_secs(124))
        .unwrap()
        .pop()
        .unwrap();
    assert!(devices.verified(&db, &stale, false).unwrap());
    assert!(devices.snapshot().devices.is_empty());
}
#[test]
fn stopped_scan_cannot_apply_pending_verdict_and_registry_is_bounded() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let db = crate::infrastructure::db::Db::open(&dir.path().join("test.db")).unwrap();
    let devices = Devices::default();
    devices.scanning(true, false, vec![]).unwrap();
    let t = Instant::now();
    for i in 0..513 {
        devices
            .seen_at(
                device(&i.to_string(), DiscoveryMethod::Ble),
                t + Duration::from_millis(i),
            )
            .unwrap();
    }
    assert_eq!(devices.snapshot().devices.len(), 512);
    assert!(!devices.snapshot().devices.iter().any(|d| d.id == "0"));
    let stale = devices
        .stale_at(&db, t + Duration::from_secs(62))
        .unwrap()
        .pop()
        .unwrap();
    devices.scanning(false, false, vec![]).unwrap();
    assert!(!devices.verified(&db, &stale, false).unwrap());
    devices.scanning(true, false, vec![]).unwrap();
    assert!(!devices.verified(&db, &stale, false).unwrap());
    devices.scanning(false, false, vec![]).unwrap();
    assert!(
        devices
            .stale_at(&db, t + Duration::from_secs(63))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn merged_ble_timestamp_still_allows_checked_lan_cache_cleanup() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let db = crate::infrastructure::db::Db::open(&dir.path().join("test.db")).unwrap();
    let devices = Devices::default();
    devices.scanning(true, false, vec![]).unwrap();
    let t = Instant::now();
    let lan = device("one", DiscoveryMethod::Lan);
    crate::infrastructure::db::chat_store::nearby::save(&db, &lan.cache()).unwrap();
    devices.seen_at(lan, t).unwrap();
    let mut ble = device("one", DiscoveryMethod::Ble);
    ble.last_seen_at = "2099-01-01T00:00:00.000Z".into();
    devices.seen_at(ble, t + Duration::from_secs(1)).unwrap();
    let stale = devices
        .stale_at(&db, t + Duration::from_secs(62))
        .unwrap()
        .pop()
        .unwrap();
    assert!(devices.verified(&db, &stale, false).unwrap());
    assert!(
        crate::infrastructure::db::chat_store::nearby::all(&db)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn device_types_preserve_wire_names_and_cache_values() {
    use crate::features::chat::enums::DeviceType;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = crate::infrastructure::db::Db::open(&directory.path().join("nearby.db")).unwrap();
    for kind in [
        DeviceType::Phone,
        DeviceType::Tablet,
        DeviceType::Computer,
        DeviceType::Tv,
        DeviceType::Nas,
        DeviceType::Other,
    ] {
        let mut value = device("typed", DiscoveryMethod::Lan);
        value.device_type = kind;
        let wire = plain_libs::serde_json::to_value(&value).unwrap();
        assert_eq!(wire["deviceType"], kind.as_str());
        assert_eq!(
            plain_libs::serde_json::from_value::<Device>(wire).unwrap().device_type,
            kind
        );
        crate::infrastructure::db::chat_store::nearby::save(&db, &value.cache()).unwrap();
        assert_eq!(
            crate::infrastructure::db::chat_store::nearby::all(&db).unwrap()[0].device_type,
            kind
        );
    }
    let mut wire = plain_libs::serde_json::to_value(device("invalid", DiscoveryMethod::Lan)).unwrap();
    wire["deviceType"] = plain_libs::serde_json::json!("FUTURE_DEVICE");
    assert!(plain_libs::serde_json::from_value::<Device>(wire).is_err());
}

#[test]
fn discovery_methods_keep_supported_wire_values_and_reject_unknown_values() {
    for (method, wire, lan) in [
        (DiscoveryMethod::Lan, "LAN", true),
        (DiscoveryMethod::Ble, "BLE", false),
        (DiscoveryMethod::Qr, "QR", false),
    ] {
        assert_eq!(method.is_lan(), lan);
        let source = device("typed-method", method);
        source.validate().unwrap();
        let value = plain_libs::serde_json::to_value(source).unwrap();
        assert_eq!(value["discoveryMethods"], plain_libs::serde_json::json!([wire]));
        assert_eq!(
            plain_libs::serde_json::from_value::<Device>(value)
                .unwrap()
                .discovery_methods,
            [method]
        );
    }
    let mut value = plain_libs::serde_json::to_value(device("invalid-method", DiscoveryMethod::Lan)).unwrap();
    value["discoveryMethods"] = plain_libs::serde_json::json!(["FUTURE_METHOD"]);
    assert!(plain_libs::serde_json::from_value::<Device>(value).is_err());
}
