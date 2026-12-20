use crate::http::graphql;
use crate::server::ContentServer;
use crate::server::ServerState;
use plain_libs::axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
};
use plain_libs::serde_json::{Value, json};
use plain_rs::features::prefs::Prefs;
use std::sync::Arc;

fn device(debug: bool) -> (plain_libs::temporary::TempDir, ContentServer, HeaderMap) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(Prefs::load(&dir.path().join("prefs.json")).unwrap());
    plain_rs::features::prefs::security::bootstrap(&prefs).unwrap();
    let server = ContentServer::start_with_config(
        dir.path(),
        &plain_libs::utils::base64::base64_encode(&[3; 32]),
        prefs,
        plain_rs::infrastructure::host::startup::StartupConfig {
            debug,
            ..plain_rs::infrastructure::platform::startup::config()
        },
    )
    .unwrap();
    let session = plain_libs::serde_json::to_value(
        plain_rs::features::services::sessions::create(
            &server.runtime_state(),
            "Controller".into(),
        )
        .unwrap(),
    )
    .unwrap();
    let mut headers = HeaderMap::new();
    headers.insert(
        "c-id",
        session["client_id"].as_str().unwrap().parse().unwrap(),
    );
    headers.insert(
        "authorization",
        format!("Bearer {}", session["token"].as_str().unwrap())
            .parse()
            .unwrap(),
    );
    (dir, server, headers)
}

#[tokio::test]
async fn http_server_capability_cannot_disable_remote_access_through_the_api() {
    use plain_rs::features::capability::Capability;
    use plain_rs::features::prefs::pref_keys::{DEVELOPER_MODE, REMOTE_ACCESS};

    let (_directory, server, headers) = device(false);
    let state = server.runtime_state();
    state.prefs.set(REMOTE_ACCESS, true).unwrap();
    let host = state.host.clone();
    let (generation, mut requests) = host.connect();
    let replies = tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            assert_eq!(request["method"], "systemCapabilities");
            host.reply(
                generation,
                json!({"id":request["id"],"result":[Capability::HttpServer]}),
            )
            .unwrap();
        }
    });
    assert!(
        plain_rs::features::services::capabilities::snapshot(&state.host)
            .await
            .unwrap()
            .contains(&Capability::HttpServer)
    );

    for developer_mode in [false, true] {
        state.prefs.set(DEVELOPER_MODE, developer_mode).unwrap();
        let (status, response) = call(
            state.clone(),
            &headers,
            r#"mutation { setPref(key:"remote_access", value:false) }"#,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            response["errors"][0]["message"],
            "Preference is not accessible"
        );
        assert_eq!(state.prefs.get::<bool>(REMOTE_ACCESS).unwrap(), Some(true));
        let (status, response) = call(state.clone(), &headers, r#"{prefs(keys:["locale"])}"#).await;
        assert_eq!(status, StatusCode::OK);
        assert!(response["errors"].is_null(), "{response}");
    }
    state.host.disconnect(generation);
    replies.await.unwrap();
    server.shutdown().await;
}

async fn call(state: ServerState, headers: &HeaderMap, document: &str) -> (StatusCode, Value) {
    let response = graphql::call(
        State(state),
        headers.clone(),
        plain_libs::axum::body::Bytes::from(json!({"query":document}).to_string()),
    )
    .await;
    let status = response.status();
    let body = plain_libs::axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    (
        status,
        plain_libs::serde_json::from_slice(&body).unwrap_or(Value::Null),
    )
}
#[tokio::test]
async fn playlist_sort_preference_accepts_api_tokens_without_changing_library_sort() {
    let (_directory, server, headers) = device(false);
    let state = server.runtime_state();
    let read = r#"{ prefs(keys:["audio_sort_by", "audio_playlist_sort_by"]) }"#;
    let (status, before) = call(state.clone(), &headers, read).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(before["data"]["prefs"]["audio_playlist_sort_by"], "TITLE_ASC", "{before}");

    let update = r#"mutation { setPref(key:"audio_playlist_sort_by",value:"SIZE_DESC") }"#;
    assert_eq!(call(state.clone(), &HeaderMap::new(), update).await.0, StatusCode::UNAUTHORIZED);
    let (_, response) = call(state.clone(), &headers, update).await;
    assert_eq!(response["data"]["setPref"], true, "{response}");
    let (_, after) = call(state, &headers, read).await;
    assert_eq!(after["data"]["prefs"]["audio_playlist_sort_by"], "SIZE_DESC");
    assert_eq!(after["data"]["prefs"]["audio_sort_by"], before["data"]["prefs"]["audio_sort_by"]);
    server.shutdown().await;
}

#[tokio::test]
async fn wifi_aware_preference_is_writable_over_authenticated_remote_access() {
    let (_directory, server, headers) = device(false);
    let state = server.runtime_state();
    for (enabled, mutation) in [
        (true, r#"mutation { setPref(key:"wifi_aware_enabled", value:true) }"#),
        (false, r#"mutation { setPref(key:"wifi_aware_enabled", value:false) }"#),
    ] {
        assert_eq!(
            call(state.clone(), &HeaderMap::new(), mutation).await.0,
            StatusCode::UNAUTHORIZED,
        );
        let (status, response) = call(state.clone(), &headers, mutation).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(response["data"]["setPref"], true, "{response}");
        let (_, response) = call(
            state.clone(),
            &headers,
            r#"{ prefs(keys:["wifi_aware_enabled"]) }"#,
        )
        .await;
        assert_eq!(response["data"]["prefs"]["wifi_aware_enabled"], enabled);
    }
    server.shutdown().await;
}

#[tokio::test]
async fn remote_settings_authentication_device_isolation_and_disable_reply() {
    let (_a, first, headers) = device(false);
    let (_b, second, other) = device(false);
    let mut events = first.runtime_state().events.subscribe();
    let (status, result) = call(first.runtime_state(), &headers, r#"mutation{font:setPref(key:"editor_font_size",value:20) interval:setPref(key:"feed_auto_refresh_interval",value:3600)}"#).await;
    assert_eq!(status, StatusCode::OK);
    assert!(result.get("errors").is_none(), "{result}");
    assert_eq!(result["data"]["font"], true);
    let schedule_updates = std::iter::from_fn(|| events.try_recv().ok())
        .filter(|event| event.event_type == "FEED_SCHEDULE_CHANGED")
        .count();
    assert_eq!(schedule_updates, 1);
    let (_, result) = call(
        first.runtime_state(),
        &headers,
        r#"{prefs(keys:["editor_font_size","feed_auto_refresh_interval"])}"#,
    )
    .await;
    assert_eq!(result["data"]["prefs"]["editor_font_size"], 20);
    assert_eq!(result["data"]["prefs"]["feed_auto_refresh_interval"], 3600);
    let (_, result) = call(
        second.runtime_state(),
        &other,
        r#"{prefs(keys:["editor_font_size","feed_auto_refresh_interval"])} "#,
    )
    .await;
    assert!(result["data"]["prefs"]["editor_font_size"].is_null());
    let (_, result) = call(first.runtime_state(), &headers, "{systemPrefs}").await;
    assert!(
        result["errors"][0]["message"]
            .as_str()
            .unwrap()
            .contains("Unknown field")
    );
    assert_eq!(
        call(
            second.runtime_state(),
            &headers,
            r#"{prefs(keys:["editor_font_size","feed_auto_refresh_interval"])}"#
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    let (_, result) = call(
        first.runtime_state(),
        &headers,
        r#"mutation{setPref(key:"remote_access",value:false)}"#,
    )
    .await;
    assert!(result["errors"].is_array(), "{result}");
    assert_eq!(
        call(
            first.runtime_state(),
            &headers,
            r#"{prefs(keys:["editor_font_size","feed_auto_refresh_interval"])}"#
        )
        .await
        .0,
        StatusCode::OK
    );
    let native = first.native_graphql().unwrap();
    let disabled = native
        .execute(plain_graphql::Request::new(
            r#"mutation { setPref(key:"remote_access",value:false) }"#,
        ))
        .await;
    assert!(disabled.errors.is_empty(), "{:?}", disabled.errors);
    assert_eq!(disabled.data.into_json().unwrap()["setPref"], true);
    assert_eq!(
        call(
            first.runtime_state(),
            &headers,
            r#"{prefs(keys:["editor_font_size","feed_auto_refresh_interval"])}"#
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(
            second.runtime_state(),
            &other,
            r#"{prefs(keys:["editor_font_size","feed_auto_refresh_interval"])}"#
        )
        .await
        .0,
        StatusCode::OK
    );
    let snapshot = native
        .execute(plain_graphql::Request::new(
            r#"{prefs(keys:["remote_access"])}"#,
        ))
        .await;
    assert!(snapshot.errors.is_empty(), "{:?}", snapshot.errors);
    assert_eq!(
        snapshot.data.into_json().unwrap()["prefs"]["remote_access"],
        false
    );
    first.shutdown().await;
    second.shutdown().await;
}

#[tokio::test]
async fn authenticated_log_view_does_not_require_developer_mode() {
    let (_directory, server, headers) = device(false);
    let state = server.runtime_state();
    state.prefs.set("developer_mode", false).unwrap();
    let line = "INFO application log fixture";
    let path = server.log_file().unwrap();
    std::fs::write(&path, format!("{line}\n")).unwrap();
    let query = r#"{appLogs(query:"",offset:0,limit:10)}"#;
    assert_eq!(
        call(state.clone(), &HeaderMap::new(), query).await.0,
        StatusCode::UNAUTHORIZED,
    );
    let (status, response) = call(state.clone(), &headers, query).await;
    assert_eq!(status, StatusCode::OK);
    assert!(response.get("errors").is_none(), "{response}");
    assert_eq!(response["data"]["appLogs"], json!([line]));
    let (_, response) = call(state, &headers, "mutation {clearAppLogs}").await;
    assert_eq!(response["errors"][0]["message"], "No permission: developer mode is disabled");
    assert_eq!(std::fs::read_to_string(path).unwrap(), format!("{line}\n"));
    server.shutdown().await;
}

#[tokio::test]
async fn authenticated_developer_apis_follow_mode_changes_without_relogin() {
    let (_directory, server, headers) = device(false);
    let state = server.runtime_state();
    for enabled in [false, true, false] {
        state.prefs.set("developer_mode", enabled).unwrap();
        for document in ["{prefs}", "{dbPath}", "{dbTables{name}}", "{appLogPath}"] {
            let (status, result) = call(state.clone(), &headers, document).await;
            assert_eq!(status, StatusCode::OK);
            if enabled {
                assert!(result.get("errors").is_none(), "{document}: {result}");
                if document == "{prefs}" {
                    let mut expected: plain_libs::serde_json::Map<String, Value> =
                        state.prefs.entries().into_iter().collect();
                    for key in [
                        "dev_token",
                        "master_secret",
                        "signature_private_key",
                        "encryption_private_key",
                    ] {
                        *expected.get_mut(key).unwrap() = json!("*****");
                    }
                    assert_eq!(result["data"]["prefs"], Value::Object(expected));
                }
            } else {
                assert_eq!(
                    result["errors"][0]["message"], "No permission: developer mode is disabled",
                    "{document}: {result}"
                );
            }
        }
        let (_, result) = call(
            state.clone(),
            &headers,
            r#"{prefs(keys:["app_home_features"])}"#,
        )
        .await;
        assert!(result.get("errors").is_none(), "{result}");
        assert_eq!(
            result["data"]["prefs"]["app_home_features"],
            "IMAGES|VIDEOS|AUDIO|DOCS|FILES|NOTES|FEEDS|APPS|SOUND_METER|POMODORO_TIMER|IMAGE_EDITOR"
        );
    }
    server.shutdown().await;
}

#[tokio::test]
async fn debug_build_allows_database_and_prefs_without_developer_mode() {
    let (_directory, server, headers) = device(true);
    let state = server.runtime_state();
    state.prefs.set("developer_mode", false).unwrap();
    state.db.with_conn(|db| {
        db.execute_batch("CREATE TABLE debug_fixture (id TEXT PRIMARY KEY)")
            .unwrap()
    });
    let (status, result) = call(
        state.clone(),
        &headers,
        "{app{debug developerMode} prefs dbTables{name} dbPath}",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(result.get("errors").is_none(), "{result}");
    assert_eq!(result["data"]["app"]["debug"], true);
    assert_eq!(result["data"]["app"]["developerMode"], false);
    assert_eq!(result["data"]["prefs"]["developer_mode"], false);
    assert_eq!(result["data"]["prefs"]["signature_private_key"], "*****");
    assert_eq!(result["data"]["prefs"]["encryption_private_key"], "*****");
    assert!(
        result["data"]["dbTables"]
            .as_array()
            .unwrap()
            .iter()
            .any(|table| table["name"] == "debug_fixture")
    );
    let (_, created) = call(
        state.clone(),
        &headers,
        r#"mutation{createDbTableRow(table:"debug_fixture",row:{id:"generated"})}"#,
    )
    .await;
    assert!(created.get("errors").is_none(), "{created}");
    assert_eq!(created["data"]["createDbTableRow"], true);
    let (_, rows) = call(
        state.clone(),
        &headers,
        r#"{dbTableRows(table:"debug_fixture",offset:0,limit:10)}"#,
    )
    .await;
    assert_eq!(rows["data"]["dbTableRows"], json!([{"id":"generated"}]));
    assert_eq!(
        call(state.clone(), &HeaderMap::new(), "{prefs dbPath}")
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        state.prefs.get::<bool>("developer_mode").unwrap(),
        Some(false)
    );
    server.shutdown().await;
}

#[tokio::test]
async fn recent_selected_directories_use_default_access_and_stay_on_the_target() {
    let (_a, first, headers) = device(false);
    let (_b, second, other) = device(false);
    let state = first.runtime_state();
    let read = r#"{prefs(keys:["recent_selected_dirs"])}"#;
    let write = r#"mutation{setPref(key:"recent_selected_dirs",value:["D:/Projects/Photos","E:/Backup/Photos","C:/"])}"#;
    let (_, result) = call(state.clone(), &headers, write).await;
    assert_eq!(result["data"]["setPref"], true, "{result}");
    let (_, result) = call(state.clone(), &headers, read).await;
    let expected = json!(["D:/Projects/Photos", "E:/Backup/Photos", "C:/"]);
    assert_eq!(result["data"]["prefs"]["recent_selected_dirs"], expected);
    let (_, result) = call(second.runtime_state(), &other, read).await;
    assert_eq!(result["data"]["prefs"], json!({}));
    for value in [
        r#"["D:"]"#,
        r#"["relative"]"#,
        r#"[1]"#,
        r#"["/a","/b","/c","/d","/e","/f","/g","/h","/i"]"#,
    ] {
        let (_, result) = call(
            state.clone(),
            &headers,
            &format!(r#"mutation{{setPref(key:"recent_selected_dirs",value:{value})}}"#),
        )
        .await;
        assert!(result.get("errors").is_some(), "{value}: {result}");
        assert_eq!(
            state.prefs.get::<Value>("recent_selected_dirs").unwrap(),
            Some(expected.clone())
        );
    }
    state.prefs.set("api_permissions", json!([])).unwrap();
    let (_, result) = call(state.clone(), &headers, read).await;
    assert_eq!(result["data"]["prefs"]["recent_selected_dirs"], expected);
    state.prefs.set("developer_mode", true).unwrap();
    let (_, result) = call(state.clone(), &headers, "{prefs}").await;
    assert!(result.get("errors").is_none(), "{result}");
    assert_eq!(result["data"]["prefs"]["recent_selected_dirs"], expected);
    let local = first.native_graphql().unwrap();
    let result = local.execute(plain_graphql::Request::new(read)).await;
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert_eq!(
        result.data.into_json().unwrap()["prefs"]["recent_selected_dirs"],
        expected
    );
    let management = first.native_management().unwrap();
    assert_eq!(
        management.get_pref("recent_selected_dirs").unwrap(),
        expected
    );
    assert!(
        management
            .set_pref("recent_selected_dirs", json!(["/storage/photos"]))
            .await
            .unwrap()
    );
    assert_eq!(
        management.get_pref("recent_selected_dirs").unwrap(),
        json!(["/storage/photos"])
    );
}

#[tokio::test]
async fn desktop_download_folders_are_local_even_in_developer_mode() {
    let (_directory, device, headers) = device(false);
    let state = device.runtime_state();
    state.prefs.set("developer_mode", true).unwrap();
    let local = device.native_graphql().unwrap();
    let folder = std::env::temp_dir().join("fixture-downloads");
    let write = plain_graphql::Request::new(
        r#"mutation($value:JSON!){setPref(key:"desktop_download_dirs",value:$value)}"#,
    ).variables(plain_graphql::Variables::from_json(json!({"value":[folder]})));
    let result = local.execute(write).await;
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    let too_many = plain_graphql::Request::new(
        r#"mutation($value:JSON!){setPref(key:"desktop_download_dirs",value:$value)}"#,
    ).variables(plain_graphql::Variables::from_json(json!({"value":vec![&folder; 9]})));
    assert!(!local.execute(too_many).await.errors.is_empty());
    let read = r#"{prefs(keys:["desktop_download_dirs"])}"#;
    let result = local.execute(plain_graphql::Request::new(read)).await;
    assert_eq!(result.data.into_json().unwrap()["prefs"]["desktop_download_dirs"], json!([folder]));
    for operation in [
        read,
        r#"mutation{setPref(key:"desktop_download_dirs",value:[])}"#,
        r#"mutation{removePref(key:"desktop_download_dirs")}"#,
    ] {
        let (_, result) = call(state.clone(), &headers, operation).await;
        assert!(result.get("errors").is_some(), "{result}");
    }
    let (_, all) = call(state, &headers, "{prefs}").await;
    assert!(all["data"]["prefs"].is_object());
    assert!(all["data"]["prefs"].get("desktop_download_dirs").is_none());
}

#[tokio::test]
async fn hardware_sharing_devices_are_local_even_in_developer_mode() {
    let (_directory, device, headers) = device(false);
    let state = device.runtime_state();
    state.prefs.set("developer_mode", true).unwrap();
    let local = device.native_graphql().unwrap();
    let write = r#"mutation{setPref(key:"hardware_sharing_devices",value:{speaker:"phone",camera:"tablet"})}"#;
    let result = local.execute(plain_graphql::Request::new(write)).await;
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    let read = r#"{prefs(keys:["hardware_sharing_devices"])}"#;
    let result = local.execute(plain_graphql::Request::new(read)).await;
    assert_eq!(
        result.data.into_json().unwrap()["prefs"]["hardware_sharing_devices"],
        json!({"speaker":"phone", "camera":"tablet"})
    );
    for operation in [
        read,
        write,
        r#"mutation{removePref(key:"hardware_sharing_devices")}"#,
    ] {
        let (_, response) = call(state.clone(), &headers, operation).await;
        assert!(response.get("errors").is_some(), "{response}");
    }
    let (_, all) = call(state, &headers, "{prefs}").await;
    assert!(all["data"]["prefs"].is_object());
    assert!(
        all["data"]["prefs"]
            .get("hardware_sharing_devices")
            .is_none()
    );
}

#[tokio::test]
async fn last_root_tab_is_local_even_in_developer_mode() {
    let (_directory, device, headers) = device(false);
    let state = device.runtime_state();
    state.prefs.set("developer_mode", true).unwrap();
    let native = device.native_management().unwrap();
    assert_eq!(native.preferences().unwrap()["last_root_tab"], 1);
    native.set_pref("last_root_tab", json!(3)).await.unwrap();
    let (_, all) = call(state.clone(), &headers, "{prefs}").await;
    assert!(all["data"]["prefs"].is_object());
    assert!(all["data"]["prefs"].get("last_root_tab").is_none());
    for operation in [
        r#"{prefs(keys:["last_root_tab"])}"#,
        r#"mutation{setPref(key:"last_root_tab",value:2)}"#,
        r#"mutation{removePref(key:"last_root_tab")}"#,
    ] {
        let (_, response) = call(state.clone(), &headers, operation).await;
        assert!(response.get("errors").is_some(), "{response}");
    }
    assert_eq!(native.preferences().unwrap()["last_root_tab"], 3);
}
