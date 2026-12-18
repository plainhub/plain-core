use crate::test_support::schema::SchemaFixture as PublicSchema;
use plain_libs::serde_json::{Value, json};
use plain_rs::features::prefs::Prefs;
use plain_rs::infrastructure::db::Db;
use plain_rs::infrastructure::host::bridge::Host;
use std::sync::Arc;

fn stub(host: Arc<Host>, handler: impl Fn(&str, Value) -> Value + Send + 'static) {
    let (generation, mut requests) = host.connect();
    let host = host.clone();
    tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            let Some(id) = request["id"].as_u64() else {
                continue;
            };
            let result = handler(
                &request["method"].as_str().unwrap_or_default(),
                request["params"].clone(),
            );
            let _ = host.reply(generation, json!({ "id": id, "result": result }));
        }
    });
}

fn fixture(
    handler: impl Fn(&str, Value) -> Value + Send + 'static,
) -> (plain_libs::temporary::TempDir, PublicSchema) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(Prefs::load(&dir.path().join("prefs.json")).unwrap());
    let db = Arc::new(Db::open(&dir.path().join("data.db")).unwrap());
    let host = Arc::new(
        Host::with_startup_config(plain_rs::infrastructure::host::startup::StartupConfig {
            debug: false,
            ..plain_rs::infrastructure::platform::startup::config()
        })
        .unwrap(),
    );
    stub(host.clone(), handler);
    let directory = dir.path().to_path_buf();
    let (events, _) = tokio::sync::broadcast::channel(16);
    (
        dir,
        crate::test_support::schema::build(host, events, prefs, db, directory),
    )
}

#[tokio::test]
async fn reads_come_from_the_rust_store() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(Prefs::load(&dir.path().join("prefs.json")).unwrap());
    let db = Arc::new(Db::open(&dir.path().join("data.db")).unwrap());
    let host = Arc::new(
        Host::with_startup_config(plain_rs::infrastructure::host::startup::StartupConfig {
            debug: false,
            ..plain_rs::infrastructure::platform::startup::config()
        })
        .unwrap(),
    );
    stub(host.clone(), |method, _| {
        panic!("a read must not reach the platform: {method}")
    });
    let (events, _) = tokio::sync::broadcast::channel(16);
    let schema =
        crate::test_support::schema::build(host, events, prefs.clone(), db, dir.path().into());

    prefs.set("device_name", "Pixel").unwrap();
    prefs.set("editor_wrap_content", json!(true)).unwrap();
    prefs.set("dark_theme", 2).unwrap();
    prefs.set("audio_play_mode", 2).unwrap();
    for key in [
        "audio_sort_by",
        "video_sort_by",
        "image_sort_by",
        "doc_sort_by",
        "file_sort_by",
        "pkg_sort_by",
    ] {
        prefs.set(key, 2).unwrap();
    }

    let response = schema.execute(r#"query { prefs(keys:["device_name","editor_wrap_content","dark_theme","audio_play_mode","audio_sort_by","video_sort_by","image_sort_by","doc_sort_by","file_sort_by","pkg_sort_by"]) }"#).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(
        prefs.get::<String>("device_name").unwrap().unwrap(),
        "Pixel"
    );
    assert_eq!(data["prefs"]["editor_wrap_content"], json!(true));
    assert_eq!(data["prefs"]["device_name"], "Pixel");
    assert_eq!(data["prefs"]["dark_theme"], "OFF");
    assert_eq!(data["prefs"]["audio_play_mode"], "SHUFFLE");
    for key in [
        "audio_sort_by",
        "video_sort_by",
        "image_sort_by",
        "doc_sort_by",
        "file_sort_by",
        "pkg_sort_by",
    ] {
        assert_eq!(data["prefs"][key], "SIZE_ASC");
    }
    assert_eq!(prefs.get::<u64>("dark_theme").unwrap(), Some(2));
    prefs.set("http_port", 8080).unwrap();
    prefs.set("master_secret", "not public").unwrap();
    let response = schema.execute(r#"{prefs(keys:["http_port"])}"#).await;
    assert_eq!(response.errors[0].message, "Preference is not accessible");
    let response = schema.execute(r#"{prefs(keys:["master_secret"])}"#).await;
    assert_eq!(response.errors[0].message, "Preference is not accessible");
    let response = schema
        .execute(
            plain_graphql::Request::new(
                r#"{prefs(keys:["http_port","dark_theme","audio_play_mode"])}"#,
            )
            .data(crate::graphql::executor::RequestOrigin::Local),
        )
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(data["prefs"]["http_port"], 8080);
    assert_eq!(data["prefs"]["dark_theme"], "OFF");
    assert_eq!(data["prefs"]["audio_play_mode"], "SHUFFLE");
    assert!(data["prefs"].get("master_secret").is_none());

    prefs.set("dark_theme", 99).unwrap();
    let response = schema.execute(r#"{prefs(keys:["dark_theme"])}"#).await;
    assert!(!response.errors.is_empty());
    assert_eq!(prefs.get::<u64>("dark_theme").unwrap(), Some(99));
}

#[tokio::test]
async fn preference_writes_and_removal_use_rust_storage_without_host_calls() {
    let (_directory, schema) = fixture(|method, _| panic!("Unexpected host call: {method}"));
    schema
        .data::<Arc<Prefs>>()
        .unwrap()
        .set("developer_mode", true)
        .unwrap();
    let response = schema
        .execute(r#"mutation { setPref(key:"editor_wrap_content",value:true) }"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(response.data.into_json().unwrap()["setPref"], true);
    let response = schema
        .execute(r#"{prefs(keys:["editor_wrap_content","app_home_features"])}"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["prefs"]["editor_wrap_content"],
        json!(true)
    );
    let response = schema
        .execute(r#"mutation { removePref(key:"editor_wrap_content") }"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let response = schema
        .execute(r#"{prefs(keys:["editor_wrap_content","app_home_features"])}"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert!(
        response.data.into_json().unwrap()["prefs"]
            .get("editor_wrap_content")
            .is_none()
    );
}

/// Unknown keys are rejected before the store is changed.
#[tokio::test]
async fn pref_keys_outside_the_safe_set_are_refused() {
    let (_dir, schema) = fixture(|method, _| panic!("the platform must not be asked: {method}"));
    for key in ["", "has space", "a/b", "a$b", "emoji🎉"] {
        let response = schema
            .execute(&format!(
                r#"mutation {{ setPref(key:{key:?}, value:"1") }}"#
            ))
            .await;
        assert_eq!(response.errors.len(), 1, "{key}");
        assert_eq!(
            response.errors[0].message, "Preference is not accessible",
            "{key}"
        );
    }
    let response = schema
        .execute(&format!(
            r#"mutation {{ removePref(key:"{}") }}"#,
            "a".repeat(129)
        ))
        .await;
    assert_eq!(response.errors.len(), 1);
    assert_eq!(
        response.errors[0].message,
        "No permission: developer mode is disabled"
    );
}

/// The cap is on bytes, not characters - a multi-byte value would slip past
/// a character count and blow the store limit instead.
#[tokio::test]
async fn an_oversized_pref_value_is_refused_by_its_byte_length() {
    let (_dir, schema) = fixture(|method, _| panic!("the platform must not be asked: {method}"));
    // 33_000 four-byte characters is ~132 KB of JSON but only 33k characters.
    let payload: String = std::iter::repeat_n(char::from_u32(0x1F600).unwrap(), 33_000).collect();
    let value = plain_libs::serde_json::to_string(&payload).unwrap();
    let document = format!("mutation {{ setPref(key: \"locale\", value: {value}) }}");
    let response = schema.execute(&document).await;
    assert_eq!(response.errors.len(), 1);
    assert_eq!(response.errors[0].message, "INVALID_PREF_VALUE");
}

#[tokio::test]
async fn a_value_just_under_the_cap_is_accepted() {
    let (_dir, schema) = fixture(|method, _| panic!("Unexpected host call: {method}"));
    let response = schema
        .execute(r#"mutation { setPref(key:"locale", value:"0123456789") }"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
}

#[test]
fn only_registered_keys_are_writable_for_each_origin() {
    use plain_rs::features::prefs::pref_keys::writable;
    assert!(writable("locale", false));
    assert!(writable("locale", true));
    assert!(!writable("http_port", false));
    assert!(writable("http_port", true));
    for key in [
        "master_secret",
        "client_id",
        "unknown",
        "",
        "admin:password",
    ] {
        assert!(!writable(key, false));
        assert!(!writable(key, true));
    }
}

#[tokio::test]
async fn remote_tools_receive_effective_app_home_features_without_local_settings() {
    let (_directory, schema) = fixture(|method, _| panic!("Unexpected host call: {method}"));
    let response = schema
        .execute(r#"{prefs(keys:["editor_wrap_content","app_home_features"])}"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(
        data["prefs"]["app_home_features"],
        "IMAGES|VIDEOS|AUDIO|DOCS|FILES|NOTES|FEEDS|APPS|SOUND_METER|POMODORO_TIMER|IMAGE_EDITOR"
    );
    assert!(data["prefs"].get("http_port").is_none());
    assert!(data["prefs"].get("password").is_none());

    let response = schema
        .execute(
            plain_graphql::Request::new(
                r#"mutation { setPref(key:"app_home_features", value:"NOTES|FILES") }"#,
            )
            .data(crate::graphql::executor::RequestOrigin::Local),
        )
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    for mutation in [
        r#"mutation { setPref(key:"app_home_features", value:"FILES") }"#,
        r#"mutation { removePref(key:"app_home_features") }"#,
    ] {
        let response = schema.execute(mutation).await;
        assert_eq!(response.errors.len(), 1);
        assert_eq!(
            response.errors[0].message,
            if mutation.contains("removePref") {
                "No permission: developer mode is disabled"
            } else {
                "Preference is not accessible"
            }
        );
    }
    let response = schema
        .execute(r#"{prefs(keys:["editor_wrap_content","app_home_features"])}"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["prefs"]["app_home_features"],
        "NOTES|FILES"
    );
}

#[tokio::test]
async fn file_index_configuration_is_not_stored_in_preferences() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(Prefs::in_memory());
    prefs.set("developer_mode", true).unwrap();
    let host = Arc::new(
        Host::with_startup_config(plain_rs::infrastructure::host::startup::StartupConfig {
            debug: false,
            ..plain_rs::infrastructure::platform::startup::config()
        })
        .unwrap(),
    );
    let db = Arc::new(Db::open(&directory.path().join("db")).unwrap());
    let (events, _) = tokio::sync::broadcast::channel(16);
    let schema =
        crate::test_support::schema::build(host, events, prefs, db, directory.path().into());
    let response = schema.execute("{prefs}").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    for key in [
        "file_index_defaults",
        "file_index_sources",
        "file_index_progress",
    ] {
        assert!(
            response.data.clone().into_json().unwrap()["prefs"]
                .get(key)
                .is_none()
        );
    }
}

#[tokio::test]
async fn full_preferences_mask_secrets_only_in_developer_mode_output() {
    let (_directory, schema) = fixture(|method, _| panic!("Unexpected host call: {method}"));
    let prefs = schema.data::<Arc<Prefs>>().unwrap();
    let secret_keys = [
        "password",
        "dev_token",
        "adb_token",
        "master_secret",
        "signature_private_key",
        "encryption_private_key",
        "opaque_server_setup",
        "opaque_password_record",
    ];
    for key in secret_keys {
        prefs.set(key, format!("synthetic {key}")).unwrap();
    }
    prefs.set("http_port", 8080).unwrap();
    prefs.set("dark_theme", 99).unwrap();
    prefs.set("lan_discovery_enabled", true).unwrap();
    for enabled in [false, true, false] {
        prefs.set("developer_mode", enabled).unwrap();
        for origin in [
            crate::graphql::executor::RequestOrigin::Local,
            crate::graphql::executor::RequestOrigin::Remote,
        ] {
            for document in ["{prefs}", "{prefs(keys:null)}"] {
                let response = schema
                    .execute(plain_graphql::Request::new(document).data(origin))
                    .await;
                if enabled {
                    assert!(response.errors.is_empty(), "{:?}", response.errors);
                    let values = response.data.into_json().unwrap();
                    let mut expected: plain_libs::serde_json::Map<String, Value> =
                        prefs.entries().into_iter().collect();
                    for key in secret_keys {
                        assert_eq!(values["prefs"][key], "*****", "{document}: {key}");
                        assert_eq!(expected[key], format!("synthetic {key}"));
                        expected.insert(key.into(), json!("*****"));
                    }
                    assert_eq!(values["prefs"], Value::Object(expected));
                } else {
                    assert_eq!(response.errors.len(), 1);
                    assert_eq!(
                        response.errors[0].message,
                        "No permission: developer mode is disabled"
                    );
                }
            }
        }
    }
    for document in [
        r#"{prefs(keys:["master_secret"])}"#,
        r#"{prefs(keys:["signature_private_key"])}"#,
        r#"{prefs(keys:["encryption_private_key"])}"#,
        r#"{prefs(keys:["developer_mode"])}"#,
    ] {
        let response = schema.execute(document).await;
        assert_eq!(response.errors[0].message, "Preference is not accessible");
    }
    let response = schema.execute("{prefs(keys:[])}").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(response.data.into_json().unwrap()["prefs"], json!({}));

    let response = schema
        .execute(
            plain_graphql::Request::new(r#"{prefs(keys:["dev_token"])}"#)
                .data(crate::graphql::executor::RequestOrigin::Local),
        )
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["prefs"]["dev_token"],
        "synthetic dev_token"
    );
}

#[tokio::test]
async fn developer_mode_removes_stored_keys_except_rust_only_values() {
    let (directory, schema) = fixture(|method, _| panic!("Unexpected host call: {method}"));
    for origin in [
        crate::graphql::executor::RequestOrigin::Local,
        crate::graphql::executor::RequestOrigin::Remote,
    ] {
        for key in [
            "adb_token",
            "master_secret",
            "signature_private_key",
            "encryption_private_key",
            "client_id",
            "http_port",
            "auto_check_update",
            "skip_version",
            "custom:key",
        ] {
            let value = if key == "http_port" {
                json!(8181)
            } else {
                json!("fixture-value")
            };
            let path = directory.path().join("removal.json");
            let mut entries = plain_libs::serde_json::Map::new();
            entries.insert(key.into(), value.clone());
            std::fs::write(&path, plain_libs::serde_json::to_vec(&entries).unwrap()).unwrap();
            let prefs = Arc::new(Prefs::load(&path).unwrap());
            for enabled in [false, true, false] {
                prefs.set("developer_mode", enabled).unwrap();
                let response = schema
                    .execute(
                        plain_graphql::Request::new(format!(
                            "mutation {{ removePref(key:{key:?}) }}"
                        ))
                        .data(origin)
                        .data(prefs.clone()),
                    )
                    .await;
                if enabled && matches!(key, "signature_private_key" | "encryption_private_key" | "adb_token" | "master_secret" | "client_id") {
                    assert_eq!(response.errors[0].message, "Preference is not accessible");
                    assert_eq!(prefs.get::<Value>(key).unwrap(), Some(value.clone()));
                } else if enabled {
                    assert!(response.errors.is_empty(), "{key}: {:?}", response.errors);
                    assert_eq!(response.data.into_json().unwrap()["removePref"], true);
                    assert!(prefs.get::<Value>(key).unwrap().is_none(), "{key}");
                    assert!(
                        Prefs::load(&path)
                            .unwrap()
                            .get::<Value>(key)
                            .unwrap()
                            .is_none()
                    );
                } else {
                    assert_eq!(
                        response.errors[0].message,
                        "No permission: developer mode is disabled"
                    );
                }
            }
        }
    }
}

#[tokio::test]
async fn mobile_http_choice_is_local_even_in_developer_mode() {
    use crate::graphql::executor::RequestOrigin;

    let (_directory, schema) = fixture(|method, _| panic!("Unexpected host call: {method}"));
    let prefs = schema.data::<Arc<Prefs>>().unwrap();
    prefs.set("developer_mode", true).unwrap();

    let read = r#"{prefs(keys:["http_server_enabled"])}"#;
    let stop = r#"mutation { setPref(key:"http_server_enabled",value:false) }"#;
    let remove = r#"mutation { removePref(key:"http_server_enabled") }"#;
    let local = |query| plain_graphql::Request::new(query).data(RequestOrigin::Local);
    let remote = |query| plain_graphql::Request::new(query).data(RequestOrigin::Remote);

    let response = schema.execute(local(read)).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(response.data.into_json().unwrap()["prefs"]["http_server_enabled"], true);

    let response = schema.execute(local(stop)).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let response = schema.execute(local(r#"mutation { setPref(key:"http_server_enabled",value:"true") }"#)).await;
    assert!(!response.errors.is_empty());
    assert!(!prefs.http_server_enabled().unwrap());

    for query in [read, stop, remove] {
        let response = schema.execute(remote(query)).await;
        assert!(!response.errors.is_empty(), "{query} was unexpectedly allowed");
    }

    let response = schema.execute(remote("{prefs}")).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let exported = response.data.into_json().unwrap();
    assert!(exported["prefs"].get("http_server_enabled").is_none());
    assert!(!prefs.http_server_enabled().unwrap());
}

#[tokio::test]
async fn mdns_hostname_uses_default_access_without_http_server_capability() {
    use crate::graphql::executor::RequestOrigin;

    let (_directory, schema) = fixture(|method, _| panic!("Unexpected host call: {method}"));
    let remote = |query| plain_graphql::Request::new(query).data(RequestOrigin::Remote);
    let write = r#"mutation { setPref(key:"mdns_hostname",value:"fixture.local") }"#;
    let response = schema.execute(remote(write)).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let response = schema.execute(remote(r#"{prefs(keys:["mdns_hostname"])}"#)).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(response.data.into_json().unwrap()["prefs"]["mdns_hostname"], "fixture.local");
}
