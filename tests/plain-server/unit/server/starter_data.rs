use super::*;
use plain_rs::features::prefs::{Prefs, security};
use plain_rs::infrastructure::data_paths::DataPaths;
use plain_rs::infrastructure::host::startup::{StarterData, StarterSamples};
use plain_rs::infrastructure::platform::startup;

fn app_samples(room: std::path::PathBuf, welcome: &str, note: &str) -> StarterData {
    StarterData {
        welcome_message: welcome.into(),
        samples: Some(StarterSamples {
            room_database_directory: room,
            sample_note: note.into(),
            light_music: "轻音乐".into(),
            movie: "电影".into(),
            family: "家庭".into(),
            important: "重要".into(),
            todo: "待办".into(),
            personal: "个人".into(),
            work: "工作".into(),
        }),
    }
}

fn open(
    paths: &DataPaths,
    root: &std::path::Path,
    cache: &std::path::Path,
    starter_data: StarterData,
) -> Result<ContentServer, String> {
    let mut config = startup::config();
    config.cache_dir = Some(cache.to_string_lossy().into_owned());
    config.starter_data = Some(starter_data);
    let prefs = Arc::new(Prefs::load(&paths.prefs()).unwrap());
    ContentServer::start_core_with_config(root, &plain_libs::crypto::gen_token(), prefs, config)
}

#[tokio::test]
async fn core_startup_seeds_the_local_welcome_message_once() {
    let root = plain_libs::temporary::tempdir().unwrap();
    let cache = plain_libs::temporary::tempdir().unwrap();
    let paths = DataPaths::new(root.path());
    security::bootstrap(&Prefs::load(&paths.prefs()).unwrap()).unwrap();
    drop(plain_rs::infrastructure::db::Db::open(&paths.database()).unwrap());
    let start = || {
        open(
            &paths,
            root.path(),
            cache.path(),
            StarterData::welcome_only(),
        )
        .unwrap()
    };
    let query = r#"{chatItems(query:"peer:local",offset:0,limit:10,sortBy:OLDEST_FIRST) {
        id fromId toId status content { ... on ChatMessageContent { text format items { type } } }
    } notes(query:"",offset:0,limit:10) { id } tags(type:NOTE) { id }}"#;
    let read = |server: &ContentServer| {
        let graphql = server.native_graphql().unwrap();
        async move {
            let response = graphql.execute(plain_graphql::Request::new(query)).await;
            assert!(response.errors.is_empty(), "{:?}", response.errors);
            response.data.into_json().unwrap()
        }
    };

    let server = start();
    let first = read(&server).await;
    let messages = first["chatItems"].as_array().unwrap();
    assert_eq!(messages.len(), 1);
    let message = &messages[0];
    assert_eq!(message["fromId"], "local");
    assert_eq!(message["toId"], "me");
    assert_eq!(message["status"], "SENT");
    assert_eq!(message["content"]["format"], "PLAIN");
    assert_eq!(
        message["content"]["items"],
        plain_libs::serde_json::json!([])
    );
    assert!(
        message["content"]["text"]
            .as_str()
            .unwrap()
            .starts_with("Welcome!")
    );
    assert_eq!(first["notes"], plain_libs::serde_json::json!([]));
    assert_eq!(first["tags"], plain_libs::serde_json::json!([]));
    server.stop_core().await;
    drop(server);

    let server = start();
    assert_eq!(read(&server).await, first);
    assert!(
        server
            .runtime()
            .db
            .delete_chat(message["id"].as_str().unwrap())
    );
    server.stop_core().await;
    drop(server);

    let server = start();
    assert_eq!(
        read(&server).await["chatItems"],
        plain_libs::serde_json::json!([])
    );
    server.stop_core().await;
    drop(server);

    std::fs::rename(paths.database(), root.path().join("previous.db")).unwrap();
    let server = start();
    assert_eq!(
        read(&server).await["chatItems"],
        plain_libs::serde_json::json!([])
    );
    server.stop_core().await;
}

#[tokio::test]
async fn core_startup_inserts_localized_starter_data_atomically() {
    let root = plain_libs::temporary::tempdir().unwrap();
    let cache = plain_libs::temporary::tempdir().unwrap();
    let paths = DataPaths::new(root.path());
    let welcome = "¡Hola! \"Chat\"\nBienvenido.";
    let note = format!("# 示例笔记\n\n{}", "文".repeat(100));
    let start = || {
        open(
            &paths,
            root.path(),
            cache.path(),
            app_samples(root.path().join("room"), welcome, &note),
        )
    };

    let db_path = paths.database();
    drop(plain_rs::infrastructure::db::Db::open(&db_path).unwrap());
    let conn = plain_libs::sqlite::open(&db_path).unwrap();
    conn.execute_batch(
        "CREATE TRIGGER refuse_sample_note BEFORE INSERT ON notes
        BEGIN SELECT RAISE(ABORT, 'Sample note blocked'); END;",
    )
    .unwrap();
    let Err(error) = start() else {
        panic!("Expected startup to fail");
    };
    assert!(error.contains("Sample note blocked"), "{error}");
    assert_eq!(
        conn.query_row(
            "SELECT (SELECT COUNT(*) FROM chats) + (SELECT COUNT(*) FROM tags)",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap(),
        0,
    );
    conn.execute_batch("DROP TRIGGER refuse_sample_note")
        .unwrap();
    drop(conn);

    let server = start().unwrap();
    let query = r#"{
      chatItems(query:"peer:local",offset:0,limit:10,sortBy:OLDEST_FIRST) {
        content { ... on ChatMessageContent { text } }
      }
      notes(query:"",offset:0,limit:10) { title content }
      audio: tags(type:AUDIO) { name count }
      video: tags(type:VIDEO) { name count }
      image: tags(type:IMAGE) { name count }
      sms: tags(type:SMS) { name count }
      contact: tags(type:CONTACT) { name count }
      note: tags(type:NOTE) { name count }
    }"#;
    let response = server
        .native_graphql()
        .unwrap()
        .execute(plain_graphql::Request::new(query))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let first = response.data.into_json().unwrap();
    assert_eq!(
        first,
        plain_libs::serde_json::json!({
            "chatItems": [{"content": {"text": welcome}}],
            "notes": [{"title": format!("# 示例笔记{}...", "文".repeat(92)), "content": note}],
            "audio": [{"name": "轻音乐", "count": 0}],
            "video": [{"name": "电影", "count": 0}],
            "image": [{"name": "家庭", "count": 0}],
            "sms": [{"name": "重要", "count": 0}, {"name": "待办", "count": 0}],
            "contact": [{"name": "家庭", "count": 0}, {"name": "重要", "count": 0}],
            "note": [{"name": "个人", "count": 0}, {"name": "工作", "count": 0}],
        })
    );
    server.stop_core().await;
    drop(server);

    let server = start().unwrap();
    let response = server
        .native_graphql()
        .unwrap()
        .execute(plain_graphql::Request::new(query))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(response.data.into_json().unwrap(), first);
    server.stop_core().await;
}

#[tokio::test]
async fn core_startup_respects_the_app_onboarding_and_room_database_checks() {
    let cache = plain_libs::temporary::tempdir().unwrap();
    for (onboarding_completed, has_room_db) in [(true, false), (false, true)] {
        let root = plain_libs::temporary::tempdir().unwrap();
        let paths = DataPaths::new(root.path());
        let room = root.path().join("room");
        if has_room_db {
            drop(plain_libs::sqlite::open(&room.join("plain.db")).unwrap());
        }
        let db = plain_rs::infrastructure::db::Db::open(&paths.database()).unwrap();
        db.key_values()
            .set_json(
                plain_rs::features::prefs::pref_keys::ONBOARDING_COMPLETED,
                onboarding_completed,
            )
            .unwrap();
        drop(db);

        let server = open(
            &paths,
            root.path(),
            &cache.path().join(root.path().file_name().unwrap()),
            app_samples(room, "Fixture welcome", "# Fixture note"),
        )
        .unwrap();
        assert!(server.runtime().db.get_all_chats().is_empty());
        server.stop_core().await;
    }
}
