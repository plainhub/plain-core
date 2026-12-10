use super::*;
use crate::infrastructure::db::{DChannel, DPeer};
use crate::features::chat::attachments::app_file_store;
use crate::features::chat::attachments::app_file_store::chat_deletion;
use crate::features::chat::attachments::app_file_store::chat_deletion::Selection;
use plain_libs::serde_json::{Value, json};
const TEXT: &str = r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"fixture ' 中文"}}"#;
fn db() -> Db {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    db.upsert_peer(&DPeer::new(
        "peer",
        "Fixture",
        "",
        Some(1),
        crate::features::chat::enums::DeviceType::Phone,
    ));
    db
}
#[test]
fn creation_and_sql_failure_return_actual_committed_state() {
    let db = db();
    assert_eq!(
        create(&db, "local", "", TEXT).unwrap().status,
        ChatStatus::Sent
    );
    assert_eq!(
        create(&db, "peer", "", TEXT).unwrap().status,
        ChatStatus::Pending
    );
    assert!(create(&db, "peer", "group", TEXT).is_err());
    assert!(create(&db, "local", "", "{}").is_err());
    db.with_conn(|c|c.execute_batch("CREATE TRIGGER fail_chat BEFORE INSERT ON chats BEGIN SELECT RAISE(ABORT,'fixture failure'); END;")).unwrap();
    assert!(create(&db, "local", "", TEXT).is_err());
}
#[test]
fn reception_is_atomic_and_receipt_survives_restart_and_message_deletion() {
    let path = std::env::temp_dir().join(format!(
        "chat-receipt-{}-{}.db",
        std::process::id(),
        crate::features::record_id::generate()
    ));
    let db = Db::open(&path).unwrap();
    db.upsert_peer(&DPeer::new(
        "peer",
        "Fixture",
        "",
        Some(1),
        crate::features::chat::enums::DeviceType::Phone,
    ));
    db.with_conn(|c|c.execute_batch("CREATE TRIGGER fail_chat BEFORE INSERT ON chats BEGIN SELECT RAISE(ABORT,'fixture failure'); END;")).unwrap();
    assert!(receive(&db, "me", "peer", "", "message", TEXT).is_err());
    db.with_conn(|c| c.execute_batch("DROP TRIGGER fail_chat;"))
        .unwrap();
    let (first, created) = receive(&db, "me", "peer", "", "message", TEXT).unwrap();
    assert!(created);
    let (retry, created) = receive(&db, "me", "peer", "", "message", TEXT).unwrap();
    assert!(!created);
    assert_eq!(retry.id, first.id);
    assert_eq!(retry.created_at, first.created_at);
    messages::delete(&db, &[first.id]).unwrap();
    drop(db);
    let db = Db::open(&path).unwrap();
    assert_eq!(
        receive(&db, "me", "peer", "", "message", TEXT).err().unwrap().to_string(),
        "Message unavailable"
    );
    assert!(db.get_all_chats().is_empty());
    assert!(receive(&db, "me", "unknown", "", "message", TEXT).is_err());
    assert!(receive(&db, "me", "peer", "", "", TEXT).is_err());
    crate::infrastructure::db::chat_store::peers::delete(&db, &["peer".into()]).unwrap();
    assert_eq!(
        db.with_conn(
            |c| c.query_row("SELECT count(*) FROM chat_receipts", [], |r| r
                .get::<_, i64>(0))
        )
        .unwrap(),
        0
    );
    drop(db);
    std::fs::remove_file(path).unwrap();
}
#[test]
fn retry_merges_current_recipient_results_and_protects_content_and_creation() {
    let db = db();
    let chat = create(&db, "peer", "", TEXT).unwrap();
    let result = |id: &str, error: Option<&str>| ChannelDeliveryResult {
        peer_id: id.into(),
        peer_name: id.into(),
        error: error.map(str::to_owned),
    };
    let first = delivery(
        &db,
        &chat.id,
        Some(vec![result("one", None), result("two", Some("offline"))]),
        false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(first.status, ChatStatus::Partial);
    let retried = delivery(&db, &chat.id, Some(vec![result("two", None)]), true)
        .unwrap()
        .unwrap();
    assert_eq!(retried.status, ChatStatus::Sent);
    assert_eq!(retried.content, chat.content);
    assert_eq!(retried.created_at, chat.created_at);
    let data: StatusData = plain_libs::serde_json::from_str(retried.status_data.as_deref().unwrap()).unwrap();
    assert_eq!(data.results.unwrap().len(), 2);
    assert!(
        delivery(
            &db,
            &chat.id,
            Some(vec![result("two", None), result("two", None)]),
            true
        )
        .is_err()
    );
    messages::delete(&db, &[chat.id.clone()]).unwrap();
    assert!(
        delivery(&db, &chat.id, Some(vec![]), false)
            .unwrap()
            .is_none()
    );
}

#[test]
fn forwarding_creates_one_atomic_batch_from_the_stored_message() {
    let db = db();
    let source = create(&db, "local", "", TEXT).unwrap();
    let targets = vec![
        ("local".into(), String::new()),
        ("peer".into(), String::new()),
    ];
    db.with_conn(|connection| connection.execute_batch("CREATE TRIGGER reject_forward BEFORE INSERT ON chats WHEN instr(NEW.content,'abort note')>0 BEGIN SELECT RAISE(ABORT,'fixture failure'); END;")).unwrap();
    assert!(forward_many(&db, &source.id, &targets, Some("abort note")).is_err());
    assert_eq!(db.get_all_chats().len(), 1);
    db.with_conn(|connection| connection.execute_batch("DROP TRIGGER reject_forward;"))
        .unwrap();
    let rows = forward_many(&db, &source.id, &targets, Some("  first look  ")).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(
        rows.iter()
            .all(|(row, _)| row.content == TEXT && row.from_id == "me")
    );
    assert_eq!(rows[0].0.status, ChatStatus::Sent);
    assert_eq!(rows[1].0.status, ChatStatus::Pending);
    assert_ne!(rows[0].0.id, rows[1].0.id);
    assert_ne!(rows[0].0.id, source.id);
    assert!(forward_many(&db, "missing", &targets, None).is_err());
    assert!(forward_many(&db, "missing", &[], Some("no-op")).unwrap().is_empty());
    for (original, note) in rows {
        let note = note.unwrap();
        assert_ne!(note.id, original.id);
        assert_eq!(note.to_id, original.to_id);
        assert_eq!(note.status, original.status);
        let content: Value = plain_libs::serde_json::from_str(&note.content).unwrap();
        assert_eq!(content, json!({"type":"MESSAGE","value":{"text":"first look","format":"PLAIN","items":[]}}));
    }
    let blank = forward_many(&db, &source.id, &targets[..1], Some("   ")).unwrap();
    assert!(blank[0].1.is_none());
    assert_eq!(db.get_all_chats().len(), 6);
}

#[test]
fn channel_reception_requires_current_joined_membership_before_consuming_receipt() {
    use crate::features::chat::channels::messages::ChannelMember;
    use crate::infrastructure::db::chat_store::{SaveMode, channels};
    let db = db();
    let mut channel =
        crate::features::chat::channels::state::create(&db, "owner", "Fixture").unwrap();
    for members in [
        plain_libs::serde_json::to_string(&[ChannelMember::new("owner")]).unwrap(),
        plain_libs::serde_json::to_string(&[ChannelMember::new("owner"), ChannelMember::pending("peer")])
            .unwrap(),
        "invalid roster".to_owned(),
    ] {
        db.with_conn(|connection| {
            connection.execute(
                "UPDATE chat_channels SET members=?1 WHERE id=?2",
                plain_libs::rusqlite::params![members, channel.id],
            )
        })
        .unwrap();
        assert!(receive(&db, "owner", "peer", &channel.id, "message", TEXT).is_err());
        db.with_conn(|connection| -> plain_libs::anyhow::Result<()> {
            assert_eq!(
                connection
                    .query_row("SELECT COUNT(*) FROM chats", [], |row| row.get::<_, i64>(0))?,
                0
            );
            assert_eq!(
                connection.query_row("SELECT COUNT(*) FROM chat_receipts", [], |row| row
                    .get::<_, i64>(0))?,
                0
            );
            Ok(())
        })
        .unwrap();
    }
    channel.members =
        plain_libs::serde_json::to_string(&[ChannelMember::new("owner"), ChannelMember::new("peer")]).unwrap();
    channels::save(&db, std::slice::from_ref(&channel), SaveMode::Update).unwrap();
    let received = receive(&db, "owner", "peer", &channel.id, "message", TEXT)
        .unwrap().0;
    assert_eq!(
        received.channel_id.as_deref(),
        Some(channel.id.as_str())
    );
    assert!(
        !receive(&db, "owner", "peer", &channel.id, "message", TEXT).unwrap().1
    );
    channel.members = plain_libs::serde_json::to_string(&[ChannelMember::new("owner")]).unwrap();
    channels::save(&db, std::slice::from_ref(&channel), SaveMode::Update).unwrap();
    assert!(
        receive(&db, "owner", "peer", &channel.id, "next-message", TEXT)
        .is_err()
    );
    db.with_conn(|connection| -> plain_libs::anyhow::Result<()> {
        assert_eq!(
            connection.query_row("SELECT COUNT(*) FROM chats", [], |row| row.get::<_, i64>(0))?,
            1
        );
        assert_eq!(
            connection.query_row("SELECT COUNT(*) FROM chat_receipts", [], |row| row
                .get::<_, i64>(0))?,
            1
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn the_same_message_id_cannot_overwrite_another_sender_or_conversation() {
    use crate::features::chat::channels::messages::ChannelMember;
    use crate::infrastructure::db::chat_store::{SaveMode, channels};
    use crate::features::chat::enums::DeviceType;
    let db = db();
    db.upsert_peer(&DPeer::new("other", "Other", "", Some(1), DeviceType::Phone));
    let mut groups: Vec<_> = ["first", "second"].into_iter()
        .map(|name| DChannel::new(name, "me")).collect();
    for group in &mut groups {
        group.members = plain_libs::serde_json::to_string(&[
            ChannelMember::new("me"), ChannelMember::new("peer"), ChannelMember::new("other"),
        ]).unwrap();
    }
    channels::save(&db, &groups, SaveMode::Insert).unwrap();
    let first = receive(&db, "me", "peer", "", "same-id", TEXT).unwrap().0;
    assert_eq!(first.id, "same-id");
    assert!(!receive(&db, "me", "peer", "", "same-id", TEXT).unwrap().1);
    assert!(receive(&db, "me", "other", "", "same-id", TEXT).is_err());
    assert!(receive(&db, "me", "peer", &groups[0].id, "same-id", TEXT).is_err());
    assert!(update_received(&db, "other", "same-id", Some("wrong author"), None).is_err());
    assert_eq!(db.get_all_chats().len(), 1);
    assert_eq!(db.get_all_chats()[0].content, TEXT);
}

fn attachment_fixture() -> (plain_libs::temporary::TempDir, Db, app_file_store::ImportResult) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let db = Db::open(&dir.path().join("plain.db")).unwrap();
    let file =
        app_file_store::import_bytes(&db, dir.path(), b"synthetic owned attachment", "text/plain")
            .unwrap();
    (dir, db, file)
}
fn attachment_item(id: &str, file: &app_file_store::ImportResult) -> Value {
    json!({"id":id,"uri":format!("fid:{}",file.fid_suffix),"fileName":"fixture.txt","size":26,"loading":false})
}
fn attachment_refs(db: &Db, id: &str) -> i64 {
    db.with_conn(|c| {
        c.query_row("SELECT ref_count FROM app_files WHERE id=?1", [id], |r| {
            r.get(0)
        })
    })
    .unwrap()
}
fn create_attachments(
    db: &Db,
    destination: &str,
    items: Vec<Value>,
    images: bool,
) -> Result<DChat> {
    create(
        db,
        destination.strip_prefix("peer:").unwrap_or(destination),
        "",
        &json!({"type":"MESSAGE","value":{"format":"PLAIN","items":items.into_iter().map(|item| json!({"type": if images {"IMAGE"} else {"FILE"}, "attachment": item})).collect::<Vec<_>>()}}).to_string(),
    )
}
#[test]
fn one_import_shared_across_targets_keeps_physical_content_until_last_owner() {
    let (dir, db, file) = attachment_fixture();
    let first = create_attachments(
        &db,
        "peer:local",
        vec![attachment_item("file", &file)],
        false,
    )
    .unwrap();
    assert_eq!(attachment_refs(&db, &file.id), 1);
    let second = create_attachments(
        &db,
        "peer:other",
        vec![attachment_item("file", &file)],
        false,
    )
    .unwrap();
    assert_eq!(attachment_refs(&db, &file.id), 2);
    chat_deletion::delete(&db, dir.path(), Selection::Ids(&[first.id])).unwrap();
    assert_eq!(attachment_refs(&db, &file.id), 1);
    assert!(file.real_path.exists());
    chat_deletion::delete(&db, dir.path(), Selection::Ids(&[second.id])).unwrap();
    assert!(!file.real_path.exists());
}
#[test]
fn a_fresh_deduplicated_import_is_consumed_once_without_double_increment() {
    let (dir, db, file) = attachment_fixture();
    create_attachments(&db, "local", vec![attachment_item("first", &file)], true).unwrap();
    let imported =
        app_file_store::import_bytes(&db, dir.path(), b"synthetic owned attachment", "text/plain")
            .unwrap();
    assert_eq!(attachment_refs(&db, &file.id), 2);
    create_attachments(
        &db,
        "peer:other",
        vec![attachment_item("second", &imported)],
        true,
    )
    .unwrap();
    assert_eq!(attachment_refs(&db, &file.id), 2);
}
#[test]
fn failed_attachment_batch_does_not_claim_imports_or_leave_partial_messages() {
    let (_dir, db, file) = attachment_fixture();
    let content =
        json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[{"type":"FILE","attachment":attachment_item("file", &file)}]}}).to_string();
    db.with_conn(|connection| connection.execute_batch("CREATE TRIGGER reject_second BEFORE INSERT ON chats WHEN NEW.to_id='other' BEGIN SELECT RAISE(FAIL,'synthetic refusal'); END")).unwrap();
    assert!(
        create_many(
            &db,
            &[("local".into(), "".into()), ("other".into(), "".into())],
            &content
        )
        .is_err()
    );
    assert!(db.get_all_chats().is_empty());
    assert_eq!(attachment_refs(&db, &file.id), 1);
    assert!(file.real_path.exists());
    assert!(create(&db, "local", "", &json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[{"type":"FILE","attachment":{"id":"missing","uri":"fid:missing.txt","size":1}}]}}).to_string()).is_err());
    assert!(db.get_all_chats().is_empty());
    assert_eq!(attachment_refs(&db, &file.id), 1);
}

fn assert_invalid_attachment(content: Value, db: &Db, file: &app_file_store::ImportResult) {
    let content = content.to_string();
    db.upsert_peer(&DPeer::new(
        "peer",
        "Fixture",
        "",
        Some(1),
        crate::features::chat::enums::DeviceType::Phone,
    ));
    assert!(
        create_many(
            db,
            &[("local".into(), "".into()), ("peer".into(), "".into())],
            &content
        )
        .is_err(),
        "accepted outgoing {content}"
    );
    assert!(
        receive(
            db,
            "me",
            "peer",
            "",
            "message",
            &content
        )
        .is_err(),
        "accepted incoming {content}"
    );
    assert!(db.get_all_chats().is_empty());
    assert_eq!(
        db.with_conn(
            |c| c.query_row("SELECT count(*) FROM chat_receipts", [], |r| r
                .get::<_, i64>(0))
        )
        .unwrap(),
        0
    );
    assert_eq!(attachment_refs(db, &file.id), 1);
    assert!(file.real_path.exists());
}

#[test]
fn malformed_attachment_lists_never_write_messages_or_receipts() {
    let (_dir, db, file) = attachment_fixture();
    {
        for items in [
            json!({}),
            json!(null),
            json!("items"),
            json!([null]),
            json!([42]),
        ] {
            assert_invalid_attachment(json!({"type":"MESSAGE","value":{"format":"PLAIN","items":items}}), &db, &file);
        }
    }
}

#[test]
fn invalid_attachment_fields_never_claim_files_or_consume_receipts() {
    let (_dir, db, file) = attachment_fixture();
    for kind in ["FILE", "IMAGE"] {
        for (field, invalid) in [
            ("size", json!(-1)),
            ("size", json!(1.5)),
            ("size", json!("4")),
            ("size", json!(null)),
            ("size", json!(u64::MAX)),
            ("durationMs", json!(-1)),
            ("durationMs", json!(0.5)),
            ("width", json!(-1)),
            ("height", json!(i64::MAX)),
            ("uri", json!(null)),
            ("uri", json!(42)),
            ("fileName", json!(42)),
            ("summary", json!(null)),
            ("id", json!(false)),
        ] {
            let mut item = attachment_item("file", &file);
            item[field] = invalid;
            assert_invalid_attachment(json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[{"type":kind,"attachment":item}]}}), &db, &file);
        }
    }
}

#[test]
fn message_validates_attachment_types_and_requires_content() {
    let (_dir, db, file) = attachment_fixture();
    for kind in ["FILE", "IMAGE"] {
        let item = attachment_item("attachment", &file);
        let content = json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[{"type":kind,"attachment":item}]}}).to_string();
        assert_eq!(create(&db, "local", "", &content).unwrap().content, content);
    }
    for malformed in [
        json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[]}}),
        json!({"type":"MESSAGE","value":{"format":"OTHER","text":"hi","items":[]}}),
        json!({"type":"TEXT","value":{"text":"old format"}}),
        json!({"type":"MESSAGE","value":{"format":"PLAIN","items":[{"type":"OTHER","attachment":attachment_item("a", &file)}]}}),
    ] {
        assert!(create(&db, "local", "", &malformed.to_string()).is_err());
    }
}

#[test]
fn received_message_previews_are_created_by_local_core() {
    let db = db();
    let mut supplied: Value = plain_libs::serde_json::from_str(TEXT).unwrap();
    supplied["value"]["linkPreviews"] = json!([{"url":"https://example.org","image":"fid:sender-only"}]);
    assert!(receive(&db, "me", "peer", "", "message", &supplied.to_string()).is_err());
    assert!(db.get_all_chats().is_empty());
    assert!(receive(&db, "me", "peer", "", "message", TEXT).unwrap().1);
}

#[test]
fn received_text_edits_keep_format_attachments_and_message_id() {
    let db = db();
    let original = json!({"type":"MESSAGE","value":{"text":"**before**","format":"MARKDOWN","items":[
        {"type":"FILE","attachment":{"id":"attachment","uri":"fsid:fixture","size":12}}
    ]}});
    let id = crate::features::record_id::generate();
    let received = receive(&db, "me", "peer", "", &id, &original.to_string()).unwrap().0;
    assert_eq!(received.id, id);
    assert!(update_received(&db, "other", &id, Some("wrong sender"), None).is_err());
    let (row, changed) = update_received(&db, "peer", &id, Some("**after**"), None).unwrap();
    assert!(changed);
    assert_eq!(row.id, id);
    let edited: Value = plain_libs::serde_json::from_str(&row.content).unwrap();
    assert_eq!(edited["value"]["items"], original["value"]["items"]);
    assert_eq!(edited["value"]["format"], "MARKDOWN");
    assert_eq!(edited["value"]["text"], "**after**");
    assert!(!update_received(&db, "peer", &id, Some("**after**"), None).unwrap().1);
    let (row, changed) = update_received(&db, "peer", &id, None, Some("PLAIN")).unwrap();
    assert!(changed);
    let edited: Value = plain_libs::serde_json::from_str(&row.content).unwrap();
    assert_eq!(edited["value"]["text"], "**after**");
    assert_eq!(edited["value"]["format"], "PLAIN");
}
