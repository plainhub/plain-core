use super::*;
use plain_libs::rusqlite::params;
use plain_libs::serde_json::json;

const TIME: &str = "2025-04-03T07:08:09Z";
const LOCAL: &str = "706c6169-0001-8000-8000-000000003039";
const PEER: &str = "706c6169-0001-8001-bfff-ffffffffffff";

#[test]
fn imports_an_older_room_database_with_channel_and_pairing_references() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let old = temp.path().join("old");
    let current = temp.path().join("current");
    std::fs::create_dir(&old).unwrap();
    std::fs::create_dir(&current).unwrap();
    let storage = LegacyStorage {
        database_directory: old.clone(),
        preferences_directory: old.clone(),
        files_directory: old,
    };
    let source = Connection::open(storage.database()).unwrap();
    source.execute_batch(include_str!("room-v8.sql")).unwrap();
    let pairing_key = base64_encode(&[0x43; 32]);
    source.execute("INSERT INTO peers(id,name,ip,key,public_key,status,port,device_type,created_at,updated_at) VALUES ('9ix','Paired fixture','',?1,'','paired',0,'phone',?2,?2)", params![pairing_key,TIME]).unwrap();
    source.execute("INSERT INTO chat_groups(id,name,key,members,created_at,updated_at) VALUES ('ab','Group fixture',?1,'[\"9ix\"]',?2,?2)",params![pairing_key,TIME]).unwrap();
    source.execute("INSERT INTO chats(id,from_id,to_id,group_id,status,content,created_at,updated_at) VALUES ('ac','9ix','','ab','sent','{\"type\":\"text\",\"value\":{\"text\":\"Older fixture\"}}',?1,?1)",[TIME]).unwrap();
    source.execute("INSERT INTO feeds(id,name,url,fetch_content,created_at,updated_at) VALUES ('ad','Old feed','https://example.com/rss',0,?1,?1)",[TIME]).unwrap();
    let attachment_path = storage.files_directory.join("legacy-text.txt");
    let attachment_bytes = b"old chat text";
    std::fs::write(&attachment_path, attachment_bytes).unwrap();
    let attachment = json!({"type":"files","value":{"items":[{"id":"af","uri":attachment_path,
        "fileName":"legacy-text.txt","size":attachment_bytes.len()}]}});
    source.execute("INSERT INTO chats(id,from_id,to_id,group_id,status,content,created_at,updated_at) VALUES ('ae','me','9ix','','sent',?1,?2,?2)",params![attachment.to_string(), TIME]).unwrap();
    let current_db = Db::open(&current.join("plain.db")).unwrap();
    assert_eq!(
        storage
            .import(&current_db, &Prefs::in_memory(), &current)
            .unwrap(),
        Status::Imported
    );
    let message = current_db
        .get_chat_by_id(&short_id::convert("ac").unwrap())
        .unwrap();
    assert_eq!(message.from_id, LOCAL);
    assert_eq!(
        message.channel_id.unwrap(),
        short_id::convert("ab").unwrap()
    );
    let message = current_db
        .get_chat_by_id(&short_id::convert("ae").unwrap())
        .unwrap();
    let content: Value = serde_json::from_str(&message.content).unwrap();
    assert_eq!(
        content["value"]["items"][0]["attachment"]["id"],
        short_id::convert("af").unwrap()
    );
    let fid = content["value"]["items"][0]["attachment"]["uri"]
        .as_str()
        .unwrap()
        .strip_prefix("fid:")
        .unwrap();
    current_db.with_conn(|db| {
        assert_eq!(
            db.query_row("SELECT chat_token FROM peers WHERE id=?1", [LOCAL], |r| r
                .get::<_, [u8; 32]>(0))
                .unwrap(),
            [0x43; 32]
        );
        let members: String = db
            .query_row("SELECT members FROM chat_channels", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&members).unwrap()[0]["peerId"],
            LOCAL
        );
        assert_eq!(
            db.query_row("SELECT id FROM feeds", [], |r| r.get::<_, String>(0))
                .unwrap(),
            short_id::convert("ad").unwrap()
        );
        let path: String = db
            .query_row("SELECT real_path FROM app_files", [], |row| row.get(0))
            .unwrap();
        assert!(path.ends_with(fid));
        assert_eq!(std::fs::read(current.join(path)).unwrap(), attachment_bytes);
    });
    assert_eq!(
        storage.clear(&current_db, &current).unwrap(),
        Status::Cleared
    );
    assert!(attachment_path.is_file());
    assert!(!storage.database().exists());
}

fn fixture(root: &Path) -> (LegacyStorage, PathBuf, String) {
    let old = root.join("old");
    let current = root.join("current");
    std::fs::create_dir_all(old.join("datastore")).unwrap();
    std::fs::create_dir(&current).unwrap();
    let storage = LegacyStorage {
        database_directory: old.clone(),
        preferences_directory: old.clone(),
        files_directory: old,
    };
    let db = Connection::open(storage.database()).unwrap();
    db.execute_batch(include_str!("room-v25.sql")).unwrap();
    let key = base64_encode(&[0x45; 32]);
    db.execute(
        "INSERT INTO shares VALUES ('share','Test share','',?1,NULL,1,'[]',?2,?2)",
        params![base64_encode(&[0x46; 32]), TIME],
    ).unwrap();
    db.execute("INSERT INTO peers VALUES ('1y2p0ij32e8e7','Test peer','',?1,'','PAIRED',8443,'PHONE',?2,?2)", params![key, TIME]).unwrap();
    db.execute("INSERT INTO chat_channels VALUES ('channel','Test channel',?1,'me','[{\"id\":\"9ix\"},{\"id\":\"1y2p0ij32e8e7\"}]',2,'JOINED',?2,?2)", params![key, TIME]).unwrap();
    db.execute(
        "INSERT INTO pomodoro_items VALUES ('timer','2025-04-03',2,3000,600,?1,?1)",
        [TIME],
    )
    .unwrap();
    db.execute(
        "INSERT INTO image_editor_projects VALUES ('preserve','test',NULL,16,16,1,?1,?1)",
        [TIME],
    )
    .unwrap();

    let contents = b"old contact attachment";
    let digest =
        plain_libs::utils::hex::bytes_to_hex(&<sha2::Sha256 as sha2::Digest>::digest(contents));
    let path = format!("{}/{}/{}.txt", &digest[..2], &digest[2..4], digest);
    let source = storage.files_directory.join(&path);
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(&source, contents).unwrap();
    db.execute(
        "INSERT INTO files VALUES (?1,?2,'text/plain',?3,1,?1,?4,?4)",
        params![digest, contents.len() as i64, path, TIME],
    )
    .unwrap();
    let content = json!({"type":"FILES","value":{"items":[{
        "id": "item", "uri": format!("fid:{digest}.txt"), "size": contents.len(), "duration": 12,
    }, {
        "id": "remote-item", "uri": "fsid:expired-test-reference", "size": 32, "fileName": "missing.txt",
    }]}});
    let delivery = json!({"results":[{"peerId":"1y2p0ij32e8e7","peerName":"Test peer"}]});
    db.execute(
        "INSERT INTO chats VALUES ('message','me','','channel','SENT',?1,?2,?3,?3)",
        params![delivery.to_string(), content.to_string(), TIME],
    )
    .unwrap();

    let legacy_seed = [0x38; 32];
    let legacy_signing = plain_libs::crypto::ed25519_keypair_from_seed(&legacy_seed);
    let signature_key_pair = json!({
        "privateKey": base64_encode(&legacy_seed),
        "publicKey": base64_encode(&legacy_signing[32..]),
    }).to_string();
    let preferences = [
        ("client_id", "9ix"),
        ("signature_key_pair", &signature_key_pair),
        ("scan_history", r#"["new","old"]"#),
        ("quick_note_draft", "old note draft"),
        ("chat_input_text", "old global chat draft"),
        ("locale", "en"),
    ]
    .into_iter()
    .flat_map(|(key, value)| {
        fn string(number: u8, value: &[u8]) -> Vec<u8> {
            let mut prefix = vec![(number << 3) | 2];
            let mut length = value.len();
            while length >= 128 {
                prefix.push((length as u8 & 0x7f) | 0x80);
                length >>= 7;
            }
            prefix.push(length as u8);
            prefix.extend_from_slice(value);
            prefix
        }
        string(
            1,
            &[
                string(1, key.as_bytes()),
                string(2, &string(5, value.as_bytes())),
            ]
            .concat(),
        )
    })
    .collect::<Vec<_>>();
    std::fs::write(storage.preferences(), preferences).unwrap();
    (storage, current, path)
}

#[test]
fn startup_migrates_existing_identity_and_renames_legacy_settings() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, _) = fixture(temp.path());
    let prefs_path = current.join("prefs.json");
    let prefs = Prefs::load(&prefs_path).unwrap();
    crate::features::prefs::security::bootstrap(&prefs).unwrap();
    let original = std::fs::read(storage.preferences()).unwrap();

    assert!(storage.prepare_identity(&prefs).unwrap());

    assert_eq!(
        Prefs::load(&prefs_path)
            .unwrap()
            .get::<String>(pref_keys::CLIENT_ID)
            .unwrap()
            .as_deref(),
        Some(LOCAL)
    );
    let reloaded = Prefs::load(&prefs_path).unwrap();
    let signing = crate::features::prefs::security::signing_keypair(&reloaded).unwrap();
    assert_eq!(signing, plain_libs::crypto::ed25519_keypair_from_seed(&[0x38; 32]));
    assert_eq!(reloaded.get::<String>(pref_keys::SIGNATURE_PRIVATE_KEY).unwrap(),
        Some(base64_encode(&[0x38; 32])));
    assert!(!storage.preferences().exists());
    assert_eq!(
        std::fs::read(storage.backup_preferences()).unwrap(),
        original
    );
    assert!(!storage.prepare_identity(&prefs).unwrap());
}

#[test]
fn startup_leaves_invalid_settings_available_for_retry() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, _, _) = fixture(temp.path());
    let prefs = Prefs::in_memory();
    std::fs::write(storage.preferences(), [0xff]).unwrap();

    assert!(storage.prepare_identity(&prefs).is_err());
    assert!(storage.preferences().is_file());
    assert!(!storage.backup_preferences().exists());
    assert!(prefs.get::<String>(pref_keys::CLIENT_ID).unwrap().is_none());
}

#[test]
fn clear_removes_legacy_database_and_datastore_files_only() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, old_asset) = fixture(temp.path());
    let db = Db::open(&current.join("plain.db")).unwrap();
    let prefs = Prefs::in_memory();
    storage.prepare_identity(&prefs).unwrap();
    assert_eq!(
        prefs
            .get::<String>(pref_keys::CLIENT_ID)
            .unwrap()
            .as_deref(),
        Some(LOCAL)
    );
    assert_eq!(storage.status(&db, &current).unwrap(), Status::Pending);
    assert!(storage.clear(&db, &current).is_err());
    assert!(!storage.prepare_identity(&prefs).unwrap());
    assert!(db.with_conn(|conn| Receipt::read(conn)).unwrap().is_none());
    assert!(
        db.get_chat_by_id(&short_id::convert("message").unwrap())
            .is_none()
    );

    let status = storage.import(&db, &prefs, &current).unwrap();
    assert_eq!(status, Status::Imported);
    assert_eq!(
        storage.import(&db, &prefs, &current).unwrap(),
        Status::Imported
    );
    let message = db
        .get_chat_by_id(&short_id::convert("message").unwrap())
        .unwrap();
    assert_eq!(message.from_id, "me");
    let content: Value = serde_json::from_str(&message.content).unwrap();
    assert_eq!(content["type"], "MESSAGE");
    assert_eq!(content["value"]["items"][0]["attachment"]["durationMs"], 12);
    assert_eq!(content["value"]["items"].as_array().unwrap().len(), 1);
    assert!(content["value"]["text"].is_null());
    let deliveries: Value = serde_json::from_str(message.status_data.as_deref().unwrap()).unwrap();
    assert_eq!(deliveries["results"][0]["peerId"], PEER);
    db.with_conn(|conn| {
        let peer_key: [u8; 32] = conn
            .query_row("SELECT chat_token FROM peers WHERE id=?1", [PEER], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(peer_key, [0x45; 32]);
        assert!(conn.prepare("SELECT key FROM chat_channels").is_err());
        assert_eq!(
            conn.query_row("SELECT url_token FROM shares", [], |row| row.get::<_, [u8; 32]>(0)).unwrap(),
            [0x46; 32]
        );
        let (owner, members): (String, String) = conn
            .query_row("SELECT owner_id,members FROM chat_channels", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(owner, LOCAL);
        let members: Value = serde_json::from_str(&members).unwrap();
        assert_eq!(members[0]["peerId"], LOCAL);
        assert_eq!(members[1]["peerId"], PEER);
        assert_eq!(
            conn.query_row("SELECT completed_count FROM pomodoro_items", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            2
        );
        assert_eq!(
            conn.query_row(
                "SELECT text FROM scan_history ORDER BY rowid DESC LIMIT 1",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "new"
        );
        assert_eq!(
            conn.query_row("SELECT ref_count FROM app_files", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
    });
    assert!(storage.files_directory.join(&old_asset).is_file());
    assert!(current.join("files").join(&old_asset).is_file());
    for name in ["plain.db-wal", "plain.db-shm", "plain.db-journal", "unrelated.db"] {
        std::fs::write(storage.database_directory.join(name), b"fixture").unwrap();
    }
    let other_store = storage.preferences_directory.join("datastore/other.preferences_pb");
    std::fs::write(&other_store, b"other").unwrap();
    assert_eq!(storage.clear(&db, &current).unwrap(), Status::Cleared);
    assert_eq!(storage.clear(&db, &current).unwrap(), Status::Cleared);
    assert!(current.join("files").join(&old_asset).is_file());
    assert!(!storage.database().exists());
    assert!(!storage.backup_preferences().exists());
    for name in ["plain.db-wal", "plain.db-shm", "plain.db-journal"] {
        assert!(!storage.database_directory.join(name).exists());
    }
    assert!(storage.files_directory.join(&old_asset).is_file());
    assert_eq!(std::fs::read(other_store).unwrap(), b"other");
    assert!(storage.database_directory.join("unrelated.db").is_file());
    assert!(db.get_chat_by_id(&short_id::convert("message").unwrap()).is_some());
}

#[test]
fn clear_retries_after_only_the_legacy_database_was_removed() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, _) = fixture(temp.path());
    let db = Db::open(&current.join("plain.db")).unwrap();
    let prefs = Prefs::in_memory();
    storage.prepare_identity(&prefs).unwrap();
    storage.import(&db, &prefs, &current).unwrap();
    let backup = storage.backup_preferences();
    std::fs::remove_file(&backup).unwrap();
    std::fs::create_dir(&backup).unwrap();

    assert!(storage.clear(&db, &current).is_err());
    assert!(!storage.database().exists());
    assert_eq!(storage.status(&db, &current).unwrap(), Status::Imported);
    std::fs::remove_dir(&backup).unwrap();
    assert_eq!(storage.clear(&db, &current).unwrap(), Status::Cleared);
}

#[test]
fn previously_cleared_rows_can_be_cleaned_up_at_file_level() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, _) = fixture(temp.path());
    let db = Db::open(&current.join("plain.db")).unwrap();
    storage.prepare_identity(&Prefs::in_memory()).unwrap();
    db.with_conn(|conn| plain_libs::kv::set_in_connection(
        conn, STATE_KEY, Some(r#"{"status":"CLEARED","files":[],"pomodoro_settings":null}"#),
    )).unwrap();

    assert_eq!(storage.status(&db, &current).unwrap(), Status::Imported);
    assert_eq!(storage.clear(&db, &current).unwrap(), Status::Cleared);
    assert!(!storage.database().exists());
    assert!(!storage.backup_preferences().exists());
}

#[test]
fn skipped_upgrades_remain_available_for_manual_import_after_restart() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, _) = fixture(temp.path());
    let path = current.join("plain.db");
    let prefs = Prefs::in_memory();
    storage.prepare_identity(&prefs).unwrap();
    let db = Db::open(&path).unwrap();
    assert_eq!(storage.skip(&db, &current).unwrap(), Status::Skipped);
    drop(db);

    let db = Db::open(&path).unwrap();
    assert_eq!(storage.status(&db, &current).unwrap(), Status::Skipped);
    assert_eq!(storage.import(&db, &prefs, &current).unwrap(), Status::Imported);
    assert_eq!(storage.status(&db, &current).unwrap(), Status::Imported);
}

#[test]
fn android_import_preserves_control_characters_in_legacy_chat_text() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, _) = fixture(temp.path());
    let old = Connection::open(storage.database()).unwrap();
    let text = "First \"quoted\" line\\\n下一行\t\u{0}end";
    let content = json!({"type":"TEXT","value":{"text":text}}).to_string()
        .replace("\\n", "\n").replace("\\t", "\t").replace("\\u0000", "\0");
    old.execute("UPDATE chats SET content=?1", [content]).unwrap();
    let db = Db::open(&current.join("plain.db")).unwrap();
    let prefs = Prefs::in_memory();
    storage.prepare_identity(&prefs).unwrap();

    assert_eq!(storage.import(&db, &prefs, &current).unwrap(), Status::Imported);
    let message = db.get_chat_by_id(&short_id::convert("message").unwrap()).unwrap();
    let content: Value = serde_json::from_str(&message.content).unwrap();
    assert_eq!(content["value"]["text"], text);
}

#[test]
fn an_attachment_only_message_survives_without_the_unavailable_file() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, _) = fixture(temp.path());
    let old = Connection::open(storage.database()).unwrap();
    let content = json!({"type":"FILES","value":{"items":[{
        "id": "remote-item", "uri": "fsid:expired-test-reference", "size": 32, "fileName": "missing.txt",
    }]}});
    old.execute("UPDATE chats SET content=?1", [content.to_string()])
        .unwrap();
    let db = Db::open(&current.join("plain.db")).unwrap();
    let prefs = Prefs::in_memory();
    storage.prepare_identity(&prefs).unwrap();

    storage.import(&db, &prefs, &current).unwrap();

    let message = db
        .get_chat_by_id(&short_id::convert("message").unwrap())
        .unwrap();
    let content: Value = serde_json::from_str(&message.content).unwrap();
    assert_eq!(content["type"], "MESSAGE");
    assert!(content["value"]["text"].is_null());
    assert_eq!(content["value"]["items"], json!([]));
}

#[test]
fn the_global_chat_draft_stays_in_the_old_preferences() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, _) = fixture(temp.path());
    let db = Db::open(&current.join("plain.db")).unwrap();
    let prefs = Prefs::in_memory();
    storage.prepare_identity(&prefs).unwrap();

    storage.import(&db, &prefs, &current).unwrap();
    assert!(
        db.key_values()
            .get("chat_input_text:peer:local")
            .unwrap()
            .is_none()
    );
    assert_eq!(
        db.key_values()
            .get_json::<String>("quick_note_draft")
            .unwrap()
            .as_deref(),
        Some("old note draft")
    );

    let old_settings = std::fs::read(storage.backup_preferences()).unwrap();
    let draft = b"old global chat draft";
    assert!(old_settings.windows(draft.len()).any(|bytes| bytes == draft));
    storage.clear(&db, &current).unwrap();
    assert!(!storage.backup_preferences().exists());
}

#[test]
fn an_invalid_later_row_keeps_the_source_and_rolls_back_the_target() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, asset) = fixture(temp.path());
    let old = Connection::open(storage.database()).unwrap();
    old.execute("UPDATE chats SET content='invalid legacy chat JSON'", [])
        .unwrap();
    let db = Db::open(&current.join("plain.db")).unwrap();
    let prefs = Prefs::in_memory();
    storage.prepare_identity(&prefs).unwrap();

    assert!(storage.import(&db, &prefs, &current).is_err());
    assert_eq!(storage.status(&db, &current).unwrap(), Status::Pending);
    assert!(storage.files_directory.join(&asset).is_file());
    assert!(!current.join("files").join(&asset).exists());
    assert!(
        db.get_chat_by_id(&short_id::convert("message").unwrap())
            .is_none()
    );
    db.with_conn(|conn| {
        assert_eq!(
            conn.query_row("SELECT count(*) FROM peers", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            conn.query_row("SELECT count(*) FROM app_files", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
    });
}

#[test]
fn an_install_without_legacy_storage_has_no_upgrade() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let target = temp.path().join("current");
    std::fs::create_dir(&target).unwrap();
    let db = Db::open(&target.join("plain.db")).unwrap();
    let legacy = temp.path().join("empty");
    let storage = LegacyStorage {
        database_directory: legacy.clone(),
        preferences_directory: legacy.clone(),
        files_directory: legacy,
    };
    assert_eq!(storage.status(&db, &target).unwrap(), Status::Unavailable);
    assert!(!storage.prepare_identity(&Prefs::in_memory()).unwrap());
}

#[test]
fn a_feed_added_before_import_keeps_its_entries_and_gains_legacy_tags() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, _) = fixture(temp.path());
    let old = Connection::open(storage.database()).unwrap();
    let url = "https://example.com/feed.xml";
    old.execute(
        "INSERT INTO feeds VALUES ('oldfeed','Older title',?1,0,NULL,'{}',?2,?2)",
        params![url, TIME],
    )
    .unwrap();
    old.execute("INSERT INTO feed_entries VALUES ('oldentry','Older entry','','','','','','oldfeed','guid',?1,0,?1,?1)", [TIME]).unwrap();
    old.execute(
        "INSERT INTO tags VALUES ('oldtag','Keep',7,1,?1,?1)",
        [TIME],
    )
    .unwrap();
    old.execute(
        "INSERT INTO tag_relations VALUES ('oldtag','oldentry',7,?1,0,'')",
        [TIME],
    )
    .unwrap();

    let db = Db::open(&current.join("plain.db")).unwrap();
    let prefs = Prefs::in_memory();
    storage.prepare_identity(&prefs).unwrap();
    db.with_conn(|conn| {
        conn.execute("INSERT INTO feeds(id,name,url,fetch_full_content,created_at,updated_at) VALUES ('00000000-0000-7000-8000-000000000101','Current title',?1,0,?2,?2)", params![url, TIME]).unwrap();
        conn.execute("INSERT INTO feed_entries VALUES ('00000000-0000-7000-8000-000000000102','Current entry','','','','','','00000000-0000-7000-8000-000000000101','guid',?1,1,?1,?1)", [TIME]).unwrap();
    });

    assert_eq!(
        storage.import(&db, &prefs, &current).unwrap(),
        Status::Imported
    );
    db.with_conn(|conn| {
        let tag_target: String = conn
            .query_row(
                "SELECT target_key FROM tag_relations WHERE tag_id=?1",
                [short_id::convert("oldtag").unwrap()],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tag_target, "00000000-0000-7000-8000-000000000102");
        let title: String = conn
            .query_row("SELECT name FROM feeds WHERE url=?1", [url], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(title, "Current title");
        assert_eq!(
            conn.query_row("SELECT count(*) FROM feed_entries", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
    });
}

#[test]
fn imports_room_message_trash_by_schema_identity_and_keeps_the_source() {
    for version in [26, 100] {
        let temp = plain_libs::temporary::tempdir().unwrap();
        let (storage, current, _) = fixture(temp.path());
        let old = Connection::open(storage.database()).unwrap();
        old.pragma_update(None, "user_version", version).unwrap();
        old.execute_batch(
            "CREATE TABLE trashed_messages(message_id TEXT NOT NULL PRIMARY KEY, is_mms INTEGER NOT NULL, trashed_at TEXT NOT NULL);
             UPDATE room_master_table SET identity_hash='ee522fb25e27884082530aec084efb2f' WHERE id=42;",
        ).unwrap();
        old.execute(
            "INSERT INTO trashed_messages VALUES('17',0,?1),('mms_17',1,?1)",
            [TIME],
        )
        .unwrap();
        let prefs = Prefs::in_memory();
        storage.prepare_identity(&prefs).unwrap();
        let db = Db::open(&current.join("plain.db")).unwrap();
        for _ in 0..2 {
            assert_eq!(
                storage.import(&db, &prefs, &current).unwrap(),
                Status::Imported
            );
            let mut ids = db.trashed_message_ids().unwrap();
            ids.sort();
            assert_eq!(ids, ["17", "mms_17"]);
        }
        assert!(storage.database().is_file());
        assert_eq!(
            old.query_row(
                "SELECT COUNT(*) FROM trashed_messages WHERE trashed_at=?1",
                [TIME],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            2
        );
    }
}

#[test]
fn rejects_unknown_room_identity_without_changing_either_database() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, _) = fixture(temp.path());
    let old = Connection::open(storage.database()).unwrap();
    old.execute_batch(
        "PRAGMA user_version=26; UPDATE room_master_table SET identity_hash='unknown' WHERE id=42",
    )
    .unwrap();
    let prefs = Prefs::in_memory();
    storage.prepare_identity(&prefs).unwrap();
    let db = Db::open(&current.join("plain.db")).unwrap();
    assert!(storage.import(&db, &prefs, &current).is_err());
    assert_eq!(storage.status(&db, &current).unwrap(), Status::Pending);
    assert!(storage.database().is_file());
    assert!(db.trashed_message_ids().unwrap().is_empty());
}

#[test]
fn missing_note_images_keep_their_links_without_blocking_other_images() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, _) = fixture(temp.path());
    let images = storage.files_directory.join("note-images");
    std::fs::create_dir(&images).unwrap();
    std::fs::write(images.join("present.png"), b"generated image").unwrap();
    let old = Connection::open(storage.database()).unwrap();
    let prefix = "Before ![lost](app://note-images/missing.png) ![photo](";
    let content = format!("{prefix}app://note-images/present.png) after");
    old.execute(
        "INSERT INTO notes VALUES ('note','Example',NULL,?1,?2,?2)",
        params![content, TIME],
    )
    .unwrap();
    let prefs = Prefs::in_memory();
    storage.prepare_identity(&prefs).unwrap();
    let db = Db::open(&current.join("plain.db")).unwrap();
    assert_eq!(
        storage.import(&db, &prefs, &current).unwrap(),
        Status::Imported
    );
    db.with_conn(|conn| {
        let stored: String = conn
            .query_row(
                "SELECT real_path FROM app_files WHERE mime_type='image/png'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            std::fs::read(current.join(&stored)).unwrap(),
            b"generated image"
        );
        let name = Path::new(&stored).file_name().unwrap().to_str().unwrap();
        let note: String = conn
            .query_row("SELECT content FROM notes", [], |row| row.get(0))
            .unwrap();
        assert_eq!(note, format!("{prefix}fid:{name}) after"));
    });
    assert_eq!(
        old.query_row("SELECT content FROM notes", [], |row| row
            .get::<_, String>(0))
            .unwrap(),
        content
    );
}

#[test]
fn invalid_note_image_paths_still_roll_back_the_import() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let (storage, current, _) = fixture(temp.path());
    let old = Connection::open(storage.database()).unwrap();
    old.execute(
        "INSERT INTO notes VALUES ('note','Example',NULL,'![image](app://note-images/../missing.png)',?1,?1)",
        [TIME],
    ).unwrap();
    let prefs = Prefs::in_memory();
    storage.prepare_identity(&prefs).unwrap();
    let db = Db::open(&current.join("plain.db")).unwrap();
    let error = storage.import(&db, &prefs, &current).unwrap_err();
    assert!(format!("{error:#}").contains("Invalid legacy note image name"));
    assert_eq!(storage.status(&db, &current).unwrap(), Status::Pending);
    db.with_conn(|conn| {
        assert_eq!(
            conn.query_row("SELECT count(*) FROM app_files", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    });
}
