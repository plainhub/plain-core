use crate::features::chat::enums::{ChatStatus, DeviceType, PeerStatus};
use crate::infrastructure::db::DChannel;
use crate::infrastructure::db::DChat;
use crate::infrastructure::db::DNearbyDeviceCache;
use crate::infrastructure::db::DPeer;
use crate::infrastructure::db::Db;
use crate::infrastructure::db::chat_store;
use crate::infrastructure::db::chat_store::SaveMode;
use chat_store::{channels, messages, nearby, peers};
use plain_libs::serde_json::json;

#[test]
fn checked_chat_storage_is_atomic_literal_and_preserves_unrelated_conversations_and_login_tokens() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let mut peer = DPeer::new("peer", "name", "127.0.0.1", Some(443), DeviceType::Phone);
    peer.token = plain_libs::utils::base64::base64_encode(&[33; 32]);
    peers::save(&db, std::slice::from_ref(&peer), SaveMode::Insert).unwrap();
    peer.name = "renamed".into();
    peer.token.clear();
    peers::save(&db, std::slice::from_ref(&peer), SaveMode::Update).unwrap();
    assert_eq!(peers::get(&db, "peer").unwrap().unwrap().token, plain_libs::utils::base64::base64_encode(&[33; 32]));
    let before = peers::get(&db, "peer").unwrap().unwrap();
    let mut after = before.clone();
    after.ip = "::1".into();
    db.with_conn(|c| c.execute("UPDATE peers SET chat_token=?1 WHERE id='peer'", [[36u8; 32]]))
        .unwrap();
    assert_eq!(
        peers::patch(&db, &before, &after).unwrap().unwrap().key,
        plain_libs::utils::base64::base64_encode(&[36; 32])
    );
    let missing = DPeer::new("missing", "", "", None, DeviceType::Unknown);
    peer.name = "must rollback".into();
    assert!(peers::save(&db, &[peer.clone(), missing], SaveMode::Update).is_err());
    assert_eq!(peers::get(&db, "peer").unwrap().unwrap().name, "renamed");
    let mut channel = DChannel::new("group", "me");
    channel.id = "channel".into();
    channel.version = 5_000_000_001;
    channel.members = r#"[{"peerId":"peer","status":"JOINED"}]"#.into();
    channels::save(&db, &[channel.clone()], SaveMode::Insert).unwrap();
    assert_eq!(
        channels::get(&db, "channel").unwrap().unwrap().version,
        5_000_000_001
    );
    let mut newer = channel.clone();
    newer.version += 1;
    channels::patch(&db, &channel, &newer).unwrap();
    assert!(channels::patch(&db, &channel, &channel).is_err());

    let mut one = DChat::new(
        "me",
        "peer",
        "",
        r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"literal %_\\' 中文"}}"#,
    );
    one.id = "one".into();
    one.created_at = "2026-10-04T00:00:00.000Z".into();
    let mut two = DChat::new(
        "peer",
        "me",
        "",
        r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"second"}}"#,
    );
    two.id = "two".into();
    two.created_at = "2026-10-04T00:00:01.000Z".into();
    let mut group = DChat::new(
        "peer",
        "me",
        "channel",
        r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"group"}}"#,
    );
    group.id = "group".into();
    messages::save(&db, &[one.clone(), two.clone(), group], SaveMode::Insert).unwrap();
    let mut filter = messages::Filter {
        peer: Some("peer".into()),
        channel: None,
        text: String::new(),
    };
    let rows = messages::list(&db, &filter, 0, Some(1), true).unwrap();
    assert_eq!(rows[0].id, "two");
    filter.text = "%_".into();
    assert_eq!(messages::count(&db, &filter).unwrap(), 1);
    filter.text = "%' OR 1=1 --".into();
    assert_eq!(messages::count(&db, &filter).unwrap(), 0);
    assert_eq!(messages::ids(&db, "peer:peer").unwrap().len(), 2);
    assert_eq!(
        messages::ids(&db, "channel:channel").unwrap(),
        vec!["group"]
    );
    assert!(messages::ids(&db, "text:unknown").unwrap().is_empty());
    assert_eq!(
        messages::ids(&db, r"ids:=one\ peer:other").unwrap(),
        vec!["one peer:other"]
    );
    assert_eq!(messages::ids(&db, r#"ids:" one ""#).unwrap(), vec![" one "]);
    assert!(messages::ids(&db, r#"ids:" ,  ,""#).unwrap().is_empty());
    assert_eq!(messages::delete(&db, &[]).unwrap(), 0);
    messages::status(&db, "one", ChatStatus::Partial, Some(r#"{"results":[]}"#)).unwrap();
    assert_eq!(
        messages::get(&db, "one").unwrap().unwrap().status,
        ChatStatus::Partial
    );
    assert!(messages::content(&db, "one", "malformed").is_err());
    assert_eq!(
        messages::get(&db, "one").unwrap().unwrap().content,
        one.content
    );
    let mut bad = two.clone();
    bad.id = "bad".into();
    bad.content = "bad".into();
    assert!(
        messages::save(
            &db,
            &[
                DChat {
                    id: "not-inserted".into(),
                    ..one
                },
                bad
            ],
            SaveMode::Insert
        )
        .is_err()
    );
    assert!(messages::get(&db, "not-inserted").unwrap().is_none());
    db.with_conn(|c| c.execute_batch("DROP TABLE peers;"))
        .unwrap();
    assert!(peers::all(&db).is_err());
}
#[test]
fn nearby_cache_keeps_newest_facts_and_all_records_survive_reopening() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let path = temp.path().join("db");
    let db = Db::open(&path).unwrap();
    let mut item = DNearbyDeviceCache {
        id: "nearby".into(),
        name: "new".into(),
        ips: vec!["::1".into(), "127.0.0.1".into()],
        port: 443,
        remote_access: true,
        signature_public_key: plain_libs::utils::base64::base64_encode(&[31; 32]),
        device_type: crate::features::chat::enums::DeviceType::Phone,
        version: "1".into(),
        platform: "Android".into(),
        last_seen_at: "2026-10-04T00:00:02.000Z".into(),
    };
    nearby::save(&db, &item).unwrap();
    item.name = "stale".into();
    item.remote_access = false;
    item.signature_public_key = plain_libs::utils::base64::base64_encode(&[32; 32]);
    item.last_seen_at = "2026-10-04T00:00:01.000Z".into();
    nearby::save(&db, &item).unwrap();
    drop(db);
    let db = Db::open(&path).unwrap();
    let rows = nearby::all(&db).unwrap();
    assert_eq!(rows[0].name, "new");
    assert_eq!(rows[0].ips.len(), 2);
    assert_eq!(rows[0].remote_access, true);
    assert_eq!(rows[0].signature_public_key, plain_libs::utils::base64::base64_encode(&[31; 32]));
    let now = |time: &str| plain_libs::chrono::DateTime::parse_from_rfc3339(time)
        .unwrap()
        .with_timezone(&plain_libs::chrono::Utc);
    assert_eq!(nearby::recent(&db, now("2026-10-05T00:00:02.000Z")).unwrap(), rows);
    assert!(nearby::recent(&db, now("2026-10-05T00:00:02.001Z")).unwrap().is_empty());
    assert!(nearby::delete(&db, "nearby").unwrap());
    assert!(nearby::all(&db).unwrap().is_empty());
}

#[test]
fn discovery_refreshes_only_paired_peers_and_preserves_identity_and_unrelated_rows() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let mut paired = DPeer::new("paired", "old", "192.0.2.1", Some(2443), DeviceType::Phone);
    paired.status = PeerStatus::Paired;
    paired.key = plain_libs::utils::base64::base64_encode(&[34; 32]);
    paired.public_key = plain_libs::utils::base64::base64_encode(&[35; 32]);
    let unpaired = DPeer::new(
        "unpaired",
        "other",
        "192.0.2.2",
        Some(2443),
        DeviceType::Computer,
    );
    peers::save(&db, &[paired.clone(), unpaired.clone()], SaveMode::Insert).unwrap();
    let ip = "192.0.2.9";
    let updated = peers::discovered(&db, "paired", ip, 8443, "renamed", DeviceType::Tablet)
        .unwrap()
        .unwrap();
    assert_eq!(updated.ip, "192.0.2.9");
    assert_eq!(updated.port, Some(8443));
    assert_eq!(updated.name, "renamed");
    assert_eq!(updated.device_type, DeviceType::Tablet);
    assert_eq!(updated.key, paired.key);
    assert_eq!(updated.public_key, paired.public_key);
    db.with_conn(|connection| connection.execute_batch("CREATE TRIGGER reject_repeat_discovery BEFORE UPDATE ON peers BEGIN SELECT RAISE(ABORT,'unexpected repeated update'); END;")).unwrap();
    assert!(
        peers::discovered(&db, "paired", ip, 8443, "renamed", DeviceType::Tablet)
            .unwrap()
            .is_none()
    );
    assert!(
        peers::discovered(&db, "unpaired", ip, 8443, "unexpected", DeviceType::Tablet)
            .unwrap()
            .is_none()
    );
    let unchanged = peers::get(&db, "unpaired").unwrap().unwrap();
    assert_eq!(unchanged.ip, unpaired.ip);
    assert_eq!(unchanged.port, unpaired.port);
    assert_eq!(unchanged.name, unpaired.name);
    assert!(
        peers::discovered(&db, "unknown", ip, 8443, "unknown", DeviceType::Phone)
            .unwrap()
            .is_none()
    );
}

fn history(size: usize) -> Db {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    db.with_conn(|conn| conn.execute(
        "WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<?1)
         INSERT INTO chats(id,from_id,to_id,content,created_at,updated_at)
         SELECT printf('%06d',i),'me','local','{}',strftime('%Y-%m-%dT%H:%M:%fZ',i,'unixepoch'),'2026-01-01T00:00:00Z' FROM n",
        [size as i64],
    )).unwrap();
    db
}

fn operations(db: &Db, read: impl FnOnce()) -> usize {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let count = Arc::new(AtomicUsize::new(0));
    let steps = count.clone();
    db.with_conn(|c| {
        c.progress_handler(
            1,
            Some(move || {
                steps.fetch_add(1, Ordering::Relaxed);
                false
            }),
        )
    })
    .unwrap();
    read();
    db.with_conn(|c| c.progress_handler(0, None::<fn() -> bool>))
        .unwrap();
    count.load(Ordering::Relaxed)
}

#[test]
fn chat_cost_summary_does_not_rescan_history_for_each_row() {
    let read = |size| {
        let db = history(size);
        operations(&db, || {
            let rows = crate::features::chat::cacher::ChatCacher::conversations(&db).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].1.id, format!("{size:06}"));
        })
    };
    let (small, large) = (read(128), read(512));
    assert!(large < small * 6, "{small} -> {large}");
}

#[test]
fn chat_cost_first_page_does_not_sort_the_entire_history() {
    let read = |size| {
        let db = history(size);
        let filter = messages::Filter {
            peer: Some("local".into()),
            channel: None,
            text: String::new(),
        };
        operations(&db, || {
            let rows = messages::list(&db, &filter, 0, Some(20), true).unwrap();
            assert_eq!(rows.len(), 20);
            assert_eq!(rows[0].id, format!("{size:06}"));
        })
    };
    let (small, large) = (read(128), read(1024));
    assert!(large < small * 2, "{small} -> {large}");
}

#[test]
fn chat_cost_window_seeks_to_the_anchor_at_any_depth() {
    let filter = messages::Filter {
        peer: Some("local".into()),
        channel: None,
        text: String::new(),
    };
    let read = |size| {
        let db = history(size);
        let id = format!("{:06}", size / 2);
        operations(&db, || {
            let anchor = messages::Anchor::Around(id.clone());
            let rows = messages::window(&db, &filter, anchor, 20, true).unwrap();
            assert_eq!(rows.len(), 20);
            assert_eq!(rows[10].id, id);
        })
    };
    let (small, large) = (read(128), read(2048));
    assert!(large < small * 2, "{small} -> {large}");
}

#[test]
fn discovered_preserves_tailscale_address_over_lan_mdns() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let mut peer = DPeer::new("fold5", "Fold 5", "100.69.69.9", Some(8443), DeviceType::Phone);
    peer.status = PeerStatus::Paired;
    peers::save(&db, std::slice::from_ref(&peer), SaveMode::Insert).unwrap();

    // A LAN mDNS advertisement must not clobber the pinned Tailscale address/port,
    // while still updating display metadata.
    let updated = peers::discovered(&db, "fold5", "10.0.0.218", 8543, "Fold 5 Renamed", DeviceType::Tablet)
        .unwrap()
        .expect("name/device_type change should persist");
    assert_eq!(updated.ip, "100.69.69.9");
    assert_eq!(updated.port, Some(8443));
    assert_eq!(updated.name, "Fold 5 Renamed");
    assert_eq!(updated.device_type, DeviceType::Tablet);

    // Repeating the same LAN mDNS packet should be a no-op.
    assert!(
        peers::discovered(&db, "fold5", "10.0.0.218", 8543, "Fold 5 Renamed", DeviceType::Tablet)
            .unwrap()
            .is_none()
    );

    // A newer Tailscale address should still update normally.
    let rotated = peers::discovered(&db, "fold5", "100.69.69.10", 8443, "Fold 5 Renamed", DeviceType::Tablet)
        .unwrap()
        .expect("tailscale address update should persist");
    assert_eq!(rotated.ip, "100.69.69.10");

    // Regular LAN peers continue to follow mDNS updates.
    assert!(peers::update_address(&db, "fold5", "10.0.0.218", 8443).unwrap());
    let lan = peers::discovered(&db, "fold5", "10.0.0.219", 8443, "Fold 5 Renamed", DeviceType::Tablet)
        .unwrap()
        .expect("LAN peer should follow DHCP change");
    assert_eq!(lan.ip, "10.0.0.219");

    // MagicDNS hostnames are also preserved against LAN mDNS.
    assert!(peers::update_address(&db, "fold5", "fold5.tail1234.ts.net", 8443).unwrap());
    assert!(
        peers::discovered(&db, "fold5", "10.0.0.220", 8443, "Fold 5 Renamed", DeviceType::Tablet)
            .unwrap()
            .is_none()
    );
    assert_eq!(peers::get(&db, "fold5").unwrap().unwrap().ip, "fold5.tail1234.ts.net");
}
