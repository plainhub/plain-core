use crate::server::ContentServer;
use crate::test_support::schema::completed_file_task;
use plain_libs::protocols::http_client;
use plain_libs::serde_json::{Value, json};
use plain_libs::tokio_tungstenite::tungstenite::Message;
use plain_rs::features::files::tasks::FileTaskStatus;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;

async fn call(port: u16, token: &str, doc: String) -> Value {
    let text = http_client::builder()
        .build()
        .unwrap()
        .post(format!("http://127.0.0.1:{port}/graphql"))
        .bearer_auth(token)
        .header("content-type", "application/json")
        .body(json!({"query":doc}).to_string())
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    plain_libs::serde_json::from_str(&text).unwrap()
}
fn find_task(response: &Value, id: &str) -> Value {
    assert!(response.get("errors").is_none(), "{response}");
    response["data"]["fileTasks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|task| task["id"] == id)
        .unwrap()
        .clone()
}
#[tokio::test]
async fn main_tasks_track_resolved_paths_and_gate_sdk_execution_on_platform_authorization() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let token = plain_libs::utils::base64::base64_encode(&[12; 32]);
    let db_path = temp.path().join("core/tasks.db");
    let server = ContentServer::start_with_config(
        db_path.parent().unwrap(),
        &token,
        Arc::new(plain_rs::features::prefs::Prefs::load(&temp.path().join("prefs.json")).unwrap()),
        plain_rs::infrastructure::host::startup::StartupConfig {
            system_media_catalog: true,
            system_media_trash: true,
            ..plain_rs::infrastructure::platform::startup::config()
        },
    )
    .unwrap();
    server.runtime_state().core.file_platform.use_sdk_for_test();
    let mut socket = crate::host::events::TestHost::new(&server);
    let revoked = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let denied = revoked.clone();
    let scanned = Arc::new(Mutex::new(Vec::<String>::new()));
    let records = scanned.clone();
    let worker = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = socket.next().await {
            let request: Value = plain_libs::serde_json::from_str(&text).unwrap();
            let reply = if request["method"] == "systemCapabilities" {
                json!({"id":request["id"],"result":[]})
            } else if request["method"] == "mdnsMulticast" {
                json!({"id":request["id"],"result":false})
            } else if denied.load(std::sync::atomic::Ordering::SeqCst) {
                json!({"id":request["id"],"error":"synthetic permission revoked"})
            } else {
                match request["method"].as_str().unwrap() {
                    "systemAccessFacts" => {}
                    "fileTaskScan" => records.lock().unwrap().extend(
                        request["params"]["paths"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|value| value.as_str().unwrap().to_owned()),
                    ),
                    method => panic!("unexpected method {method}"),
                }
                json!({"id":request["id"],"result":if request["method"] == "systemAccessFacts" {json!({"granted":{"FILES":true}})} else {json!(true)}})
            };
            socket
                .send(Message::Text(reply.to_string().into()))
                .await
                .unwrap();
        }
    });
    let src = temp.path().join("source.txt");
    let target = temp.path().join("target");
    std::fs::create_dir(&target).unwrap();
    let dst = target.join("source.txt");
    std::fs::write(&src, b"synthetic").unwrap();
    std::fs::write(&dst, b"existing").unwrap();
    let document = format!(
        "mutation {{ copyFiles(src:[{}],dstDir:{}) {{ id status }} }}",
        json!(src.to_str().unwrap()),
        json!(target.to_str().unwrap())
    );
    let queued = call(server.port, &token, document.clone()).await;
    assert!(queued.get("errors").is_none(), "{queued}");
    let id = queued["data"]["copyFiles"]["id"].as_str().unwrap();
    let done = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let result = call(
                server.port,
                &token,
                "query { fileTasks(query:\"\",offset:0,limit:2147483647) { id status error completedPaths } }"
                    .to_owned(),
            )
            .await;
            assert!(result.get("errors").is_none(), "{result}");
            let task = find_task(&result, id);
            if task["status"] == "DONE" || task["status"] == "ERROR" {
                break task;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(done["status"], "DONE");
    let resolved = target.join("source (1).txt");
    assert_eq!(done["completedPaths"][0], src.to_str().unwrap());
    assert!(
        scanned
            .lock()
            .unwrap()
            .contains(&resolved.to_str().unwrap().to_owned())
    );
    assert_eq!(std::fs::read(&resolved).unwrap(), b"synthetic");
    assert_eq!(std::fs::read(&dst).unwrap(), b"existing");
    server.runtime_state().core.prefs.set("api_permissions", json!(["FILES"])).unwrap();
    let foreign = server
        .runtime_state()
        .public
        .execute(
            plain_graphql::Request::new("{ fileTasks(query:\"\",offset:0,limit:2147483647) { id } }")
                .data("foreign".to_owned()),
        )
        .await;
    assert!(foreign.errors.is_empty(), "{:?}", foreign.errors);
    assert_eq!(foreign.data.into_json().unwrap()["fileTasks"], json!([{"id":id}]));
    server.runtime_state().core.prefs.set("api_permissions", json!([])).unwrap();
    let denied_list = server.runtime_state().public.execute(
        plain_graphql::Request::new(r#"{fileTasks(query:"",offset:0,limit:10){id}}"#).data("foreign".to_owned())
    ).await;
    assert_eq!(denied_list.errors.len(), 1);
    assert!(denied_list.data.into_json().unwrap()["fileTasks"].is_null());
    revoked.store(true, std::sync::atomic::Ordering::SeqCst);
    let denied = call(server.port, &token, document).await;
    assert!(denied.get("errors").is_some());
    assert!(!temp.path().join("target (2).txt").exists());
    let rows = server
        .runtime_state()
        .core
        .files
        .list(server.runtime_state().core.native_client_id().unwrap(), String::new())
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].status, FileTaskStatus::Done);
    let removed = call(
        server.port,
        &token,
        format!("mutation {{ removeFileTask(id:{}) }}", json!(id)),
    )
    .await;
    assert!(removed.get("errors").is_some());
    assert_eq!(
        server
            .runtime_state()
            .core
            .files
            .list(server.runtime_state().core.native_client_id().unwrap(), String::new())
            .await
            .unwrap()
            .len(),
        1
    );
    worker.abort();
    let _ = worker.await;
    server.shutdown().await;
}

async fn media_move_case(missing_destination: bool) {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let source = base.join("source");
    std::fs::create_dir(&source).unwrap();
    for name in ["audio", "video", "image", "document"] {
        std::fs::write(source.join(name), b"fixture").unwrap();
    }
    let target = base.join("target");
    std::fs::create_dir(&target).unwrap();
    let destination = target.join("source");
    std::fs::write(&destination, b"existing").unwrap();
    let db_path = base.join("core/db");
    let token = plain_libs::utils::base64::base64_encode(&[16; 32]);
    let server = ContentServer::start_with_config(
        db_path.parent().unwrap(),
        &token,
        Arc::new(plain_rs::features::prefs::Prefs::load(&base.join("prefs")).unwrap()),
        plain_rs::infrastructure::host::startup::StartupConfig {
            system_media_catalog: true,
            system_media_trash: true,
            ..plain_rs::infrastructure::platform::startup::config()
        },
    )
    .unwrap();
    let db = server.runtime_state().core.db.clone();
    let audio_path = source.join("audio").to_str().unwrap().to_owned();
    db.with_conn(|c| -> plain_libs::rusqlite::Result<()> {
        for (kind, id, tag) in [("AUDIO","1","audio"),("VIDEO","2","video"),("IMAGE","3","image"),("DOC","4","document")] {
            c.execute("INSERT INTO tags VALUES(?1,?1,?2,'t','t')", [tag,kind])?;
            c.execute("INSERT INTO tag_relations(tag_id,target_key,created_at) VALUES(?1,?2,'first')", [tag,id])?;
        }
        c.execute_batch("INSERT INTO tags VALUES('file','file','FILE','t','t')")?;
        c.execute("INSERT INTO tag_relations(tag_id,target_key,created_at) VALUES('file',?1,'first')",[source.join("document").to_str().unwrap()])?;
        c.execute_batch("INSERT INTO media_play_history(media_type,file_id,position_ms,play_count,played_at) VALUES('VIDEO','2',4000000001,0,'first');")?;
        c.execute("INSERT INTO audio_queue_items(file_id,sort_order) SELECT id,0 FROM file_catalog WHERE path=?1",[&audio_path])?;

        Ok(())
    }).unwrap();
    let duration_cache = server.runtime_state().core.duration_cache.clone();
    let cached_duration = plain_rs::features::media::duration_cache::Duration {
        media_type: "audio".into(),
        file_id: "1".into(),
        path: audio_path.clone(),
        size_bytes: 7,
        modified_at: "2026-01-01T00:00:00.000Z".into(),
        duration_ms: 5_000_000_001,
        updated_at: String::new(),
    };
    duration_cache.save(cached_duration.clone()).unwrap();
    duration_cache.flush().unwrap();
    duration_cache.save(cached_duration).unwrap();
    db.use_platform_audio_catalog().unwrap();
    db.cache_platform_audio(
        &[plain_rs::infrastructure::db::audio_catalog::AudioMedia {
            file_id: Some("1".into()),
            aliases: Vec::new(),
            size_bytes: None,
            updated_at: None,
            track: plain_rs::features::media::audio::queue::AudioTrack::from_path_stem(&audio_path),
        }],
        false,
    )
    .unwrap();
    db.with_conn(|conn| {
        conn.execute(
            "INSERT INTO audio_queue_items(file_id,sort_order) VALUES('1',0)",
            [],
        )
    })
    .unwrap();
    plain_rs::features::media::audio::queue::save_audio_current(&db, &audio_path).unwrap();
    plain_rs::features::media::audio::playback::seek(&db, 100).unwrap();
    server.runtime_state().core.file_platform.use_sdk_for_test();
    let mut socket = crate::host::events::TestHost::new(&server);
    let source_root = source.clone();
    let clear_count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let clear = clear_count.clone();
    let unavailable = Arc::new(std::sync::atomic::AtomicBool::new(missing_destination));
    let missing = unavailable.clone();
    let worker = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = socket.next().await {
            let request: Value = plain_libs::serde_json::from_str(&text).unwrap();
            let params = &request["params"];
            let result = match request["method"].as_str().unwrap() {
                "fileTaskScan" => json!(true),
                "systemCapabilities" => json!([]),
                "mdnsMulticast" => json!(false),
                "systemAccessFacts" => json!({"granted":{"FILES":true}}),
                "fileTaskMediaSnapshot" => {
                    let rows = params["paths"].as_array().unwrap().iter().filter_map(|path| {
                        let path = path.as_str().unwrap();
                        let old = PathBuf::from(path).starts_with(&source_root);
                        if missing.load(std::sync::atomic::Ordering::SeqCst) && !old { return None }
                        let (kind,id) = match PathBuf::from(path).file_name().unwrap().to_str().unwrap() {
                            "audio" => (1,1), "video" => (2,2), "image" => (3,3), "document" => (24,4), _ => panic!("unexpected path"),
                        };
                        assert!(PathBuf::from(path).is_file());
                        Some(json!({"providerType":match kind {1=>2,2=>3,3=>1,_=>0},"id":(if old{id}else{id+10}).to_string(),"mimeType":if kind==24 {"text/plain"} else {"application/octet-stream"},"path":path}))
                    }).collect::<Vec<_>>();
                    json!(rows)
                }
                "audioLibraryResolve" => {
                    let mut rows = Vec::new();
                    for id in params["ids"].as_array().unwrap() {
                        let id = id.as_str().unwrap();
                        let path = match id {
                            "1" => source_root.join("audio"),
                            "11" => source_root
                                .parent()
                                .unwrap()
                                .join("target/source (1)")
                                .join("audio"),
                            _ => continue,
                        };
                        if path.is_file() {
                            rows.push(json!({"mediaId":id,"path":path.to_str().unwrap(),"title":"fixture","artist":"","albumId":"","durationMs":5000000001_i64}));
                        }
                    }
                    json!(rows)
                }
                "audioEngineCommand" => {
                    assert_eq!(params["action"], "CLEAR");
                    clear.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    json!({"path":params["playback"]["path"],"positionMs":0,"revision":params["playback"]["revision"],"loaded":false})
                }
                method => panic!("unexpected method {method}"),
            };
            socket
                .send(Message::Text(
                    json!({"id":request["id"],"result":result})
                        .to_string()
                        .into(),
                ))
                .await
                .unwrap();
        }
    });
    let queued = call(
        server.port,
        &token,
        format!(
            "mutation {{ moveFiles(src:[{}],dstDir:{}) {{ id }} }}",
            json!(source.to_str().unwrap()),
            json!(target.to_str().unwrap())
        ),
    )
    .await;
    assert!(queued.get("errors").is_none(), "{queued}");
    let id = queued["data"]["moveFiles"]["id"].as_str().unwrap();
    let task = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let row = call(
                server.port,
                &token,
                "query { fileTasks(query:\"\",offset:0,limit:2147483647) { id status error completedPaths } }"
                    .to_owned(),
            )
            .await;
            let task = find_task(&row, id);
            if task["status"] == "DONE" || task["status"] == "ERROR" {
                break task;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    let moved = base.join("target/source (1)");
    assert!(!source.exists());
    assert!(duration_cache.all().unwrap().is_empty());
    assert!(!duration_cache.flush().unwrap());
    assert!(moved.join("audio").is_file());
    assert_eq!(task["completedPaths"][0], source.to_str().unwrap());
    assert_eq!(std::fs::read(&destination).unwrap(), b"existing");
    if missing_destination {
        assert_eq!(task["status"], "ERROR");
        assert!(
            task["error"]
                .as_str()
                .unwrap()
                .contains("moved media identity missing")
        );
        assert_eq!(clear_count.load(std::sync::atomic::Ordering::SeqCst), 0);
        db.with_conn(|c| {
            c.query_row(
                "SELECT target_key FROM tag_relations WHERE tag_id='audio'",
                [],
                |r| r.get::<_, String>(0),
            )
        })
        .map(|id| assert_eq!(id, "1"))
        .unwrap();
        unavailable.store(false, std::sync::atomic::Ordering::SeqCst);
        let row = call(
            server.port,
            &token,
            "query { fileTasks(query:\"\",offset:0,limit:2147483647) { id status } }".to_owned(),
        )
        .await;
        assert_eq!(find_task(&row, id)["status"], "ERROR");
        assert_eq!(clear_count.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert!(!base.join("target (2)").exists());
    } else {
        assert_eq!(task["status"], "DONE", "{task}");
        assert_eq!(clear_count.load(std::sync::atomic::Ordering::SeqCst), 1);
        db.with_conn(|c| -> plain_libs::rusqlite::Result<()> {
            for (tag, id) in [
                ("audio", "11"),
                ("video", "12"),
                ("image", "13"),
                ("document", "14"),
            ] {
                assert_eq!(
                    c.query_row(
                        "SELECT target_key FROM tag_relations WHERE tag_id=?1",
                        [tag],
                        |r| r.get::<_, String>(0)
                    )?,
                    id
                );
            }
            assert_eq!(
                c.query_row(
                    "SELECT target_key FROM tag_relations WHERE tag_id='file'",
                    [],
                    |r| r.get::<_, String>(0)
                )?,
                moved.join("document").to_str().unwrap()
            );
            assert_eq!(
                c.query_row(
                    "SELECT position_ms FROM media_play_history WHERE file_id='12'",
                    [],
                    |r| r.get::<_, i64>(0)
                )?,
                4000000001
            );
            assert_eq!(
                c.query_row("SELECT file_id FROM audio_queue_items", [], |r| r
                    .get::<_, String>(0))?,
                "11"
            );
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(
        plain_rs::features::media::audio::playback::snapshot(&db)
            .unwrap()
            .path,
        if missing_destination {
            audio_path
        } else {
            moved.join("audio").to_str().unwrap().to_owned()
        }
    );
    worker.abort();
    let _ = worker.await;
    server.shutdown().await;
}
#[tokio::test]
async fn directory_move_rebinds_actual_native_ids_and_stops_stale_playback() {
    media_move_case(false).await;
}
#[tokio::test]
async fn missing_native_destination_keeps_metadata_and_reports_actual_completed_move() {
    media_move_case(true).await;
}

#[tokio::test]
async fn enqueued_copy_results_preserve_partial_failure_receipts() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let server = ContentServer::open(&temp.path().join("core")).unwrap();
    let state = server.runtime_state().core;
    let (_generation, mut requests) = state.host.connect();
    let source = temp.path().join("source.txt");
    std::fs::write(&source, b"source").unwrap();
    let target = temp.path().join("target");
    std::fs::create_dir(&target).unwrap();
    let copied = target.join("source.txt");
    let native = server.native_graphql().unwrap();
    let document = r#"mutation($src:[String!]!,$dstDir:String!){copyFiles(src:$src,dstDir:$dstDir){id status error completedPaths}}"#;
    let response = native
        .execute(plain_graphql::Request::new(document).variables(
            plain_graphql::Variables::from_json(json!({"src":[source],"dstDir":target})),
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let result = response.data.into_json().unwrap();
    let task = completed_file_task(&state.files, &state.events, native.client_id(), &result["copyFiles"]).await;
    assert_eq!(task["status"], "DONE");
    assert_eq!(task["completedPaths"], json!([source]));
    assert_eq!(std::fs::read(&copied).unwrap(), b"source");
    let tree = temp.path().join("tree");
    std::fs::create_dir(&tree).unwrap();
    std::fs::write(tree.join("file.txt"), b"tree").unwrap();
    let child = tree.join("child");
    std::fs::create_dir(&child).unwrap();
    let partial = child.join("source.txt");
    let response = native
        .execute(plain_graphql::Request::new(document).variables(
            plain_graphql::Variables::from_json(json!({"src":[source,tree],"dstDir":child})),
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let result = response.data.into_json().unwrap();
    let task = completed_file_task(&state.files, &state.events, native.client_id(), &result["copyFiles"]).await;
    assert_eq!(task["status"], "ERROR");
    assert!(!task["error"].as_str().unwrap().is_empty());
    assert_eq!(task["completedPaths"], json!([source]));
    assert_eq!(std::fs::read(&partial).unwrap(), b"source");
    assert_eq!(std::fs::read(tree.join("file.txt")).unwrap(), b"tree");
    assert!(requests.try_recv().is_err());
    server.shutdown().await;
}

#[tokio::test]
async fn selection_and_zip_tasks_return_receipts_for_real_files() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let server = ContentServer::open(&temp.path().join("core")).unwrap();
    let native = server.native_graphql().unwrap();
    let state = server.runtime_state().core;
    let execute = |document: String| {
        let native = &native;
        let state = &state;
        async move {
            let response = native.execute(plain_graphql::Request::new(document)).await;
            assert!(response.errors.is_empty(), "{:?}", response.errors);
            let mut data = response.data.into_json().unwrap();
            if let Some(fields) = data.as_object_mut() {
                for receipt in fields.values_mut().filter(|value| value["status"] == "QUEUED") {
                    let result = completed_file_task(&state.files, &state.events, native.client_id(), receipt).await;
                    if let Some(paths) = receipt.get("sourcePaths") {
                        assert!(!paths.as_array().unwrap().is_empty());
                        assert_eq!(receipt["completedPaths"], json!([]));
                        for path in result["completedPaths"].as_array().unwrap() {
                            assert!(paths.as_array().unwrap().contains(path));
                        }
                    }
                    *receipt = result;
                }
            }
            data
        }
    };
    let source = temp.path().join("source.txt");
    std::fs::write(&source, b"synthetic").unwrap();
    let zip = temp.path().join("files.zip");
    let unpacked = temp.path().join("extracted");
    let selection = "id type status error sourcePaths completedPaths";
    let packed = execute(format!("mutation {{ createZip(paths:[{source:?}],target:{zip:?}){{{selection}}} }}")).await;
    assert_eq!(packed["createZip"]["status"], "DONE", "{packed}");
    assert_eq!(packed["createZip"]["completedPaths"], json!([source]));
    let extracted = execute(format!("mutation {{extractZip(path:{zip:?},target:{unpacked:?}){{{selection}}}}}")).await;
    assert_eq!(extracted["extractZip"]["status"], "DONE", "{extracted}");
    assert_eq!(extracted["extractZip"]["completedPaths"], json!([zip]));
    assert_eq!(std::fs::read(unpacked.join("source.txt")).unwrap(), b"synthetic");

    let trashed = execute(format!("mutation {{trashFiles(paths:[{source:?}]){{{selection}}}}}")).await;
    assert_eq!(trashed["trashFiles"]["status"], "DONE", "{trashed}");
    assert_eq!(trashed["trashFiles"]["completedPaths"], json!([source]));
    let list = "{ trashedFiles(query:\"\",offset:0,limit:20){path} }".to_owned();
    let rows = execute(list.clone()).await;
    let trash = rows["trashedFiles"][0]["path"].as_str().unwrap();
    let restored = execute(format!("mutation {{restoreFiles(paths:[{trash:?}]){{{selection}}}}}")).await;
    assert_eq!(restored["restoreFiles"]["status"], "DONE", "{restored}");
    assert_eq!(restored["restoreFiles"]["completedPaths"], json!([trash]));
    assert_eq!(std::fs::read(&source).unwrap(), b"synthetic");
    let stale = execute(format!("mutation {{deleteFiles(paths:[{trash:?}]){{{selection}}}}}")).await;
    assert_eq!(stale["deleteFiles"]["completedPaths"], json!([]));
    assert!(source.exists());

    execute(format!("mutation {{trashFiles(paths:[{source:?}]){{id status}}}}")).await;
    let rows = execute(list).await;
    let trash = rows["trashedFiles"][0]["path"].as_str().unwrap();
    let deleted = execute(format!("mutation {{deleteFiles(paths:[{zip:?},{trash:?}]){{{selection}}}}}")).await;
    assert_eq!(deleted["deleteFiles"]["status"], "DONE", "{deleted}");
    assert_eq!(deleted["deleteFiles"]["completedPaths"], json!([zip, trash]));
    assert!(!zip.exists());
    assert!(!std::path::Path::new(trash).exists());
    assert_eq!(std::fs::read(unpacked.join("source.txt")).unwrap(), b"synthetic");

    let host = state.host.clone();
    let (generation, mut requests) = host.connect();
    let provider = tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            assert_eq!(request["method"], "systemAccessFacts");
            host.reply(generation, json!({"id":request["id"],"result":{"granted":{"FILES":true}}})).unwrap();
        }
    });
    let selection = "id type status error completedPaths";
    let tasks = execute(format!("{{fileTasks(query:\"\",offset:0,limit:20){{{selection}}}}}")).await;
    assert!(tasks["fileTasks"].as_array().unwrap().contains(&deleted["deleteFiles"]));
    assert!(tasks["fileTasks"].as_array().unwrap().len() > 1);
    let invalid = crate::test_support::BLANK_QUERY_INPUTS.into_iter()
        .chain(["all:true", "ids:", "status:", "NOT", "status:unknown"])
        .map(|query| format!("mutation {{ deleteFileTasks(query:{}) }}", json!(query)))
        .chain([String::from("mutation { deleteFileTasks }"), String::from("mutation { deleteFileTasks(query:null) }")]);
    for document in invalid {
        let response = native.execute(plain_graphql::Request::new(&document)).await;
        assert_eq!(response.errors.len(), 1, "{document}: {:?}", response.errors);
        let actual = execute(format!("{{fileTasks(query:\"\",offset:0,limit:20){{{selection}}}}}")).await;
        assert_eq!(actual, tasks, "deleteFileTasks changed records for {document}");
        assert_eq!(std::fs::read(unpacked.join("source.txt")).unwrap(), b"synthetic");
    }
    let id = &extracted["extractZip"]["id"];
    let removal = format!("mutation {{deleteFileTasks(query:{})}}", json!(format!("ids:{}", id.as_str().unwrap())));
    assert_eq!(execute(removal.clone()).await["deleteFileTasks"], true);
    assert_eq!(execute(removal).await["deleteFileTasks"], false);
    let remaining = execute("{fileTasks(query:\"\",offset:0,limit:20){id}}".to_owned()).await;
    assert!(!remaining["fileTasks"].as_array().unwrap().iter().any(|task| task["id"] == *id));
    assert_eq!(std::fs::read(unpacked.join("source.txt")).unwrap(), b"synthetic");
    provider.abort();
    server.shutdown().await;
}

#[tokio::test]
async fn android_provider_restore_notifies_video_once() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let trashed = root.join(".trash-storage/.trashed-1799253307-clip.mp4");
    let restored = root.join("clip.mp4");
    std::fs::create_dir_all(trashed.parent().unwrap()).unwrap();
    std::fs::write(&trashed, b"fixture").unwrap();
    let token = plain_libs::utils::base64::base64_encode(&[27; 32]);
    let server = ContentServer::start_with_config(
        &root.join("core"),
        &token,
        Arc::new(plain_rs::features::prefs::Prefs::load(&root.join("prefs.json")).unwrap()),
        plain_rs::infrastructure::host::startup::StartupConfig {
            system_media_catalog: true,
            system_media_trash: true,
            ..plain_rs::infrastructure::platform::startup::config()
        },
    )
    .unwrap();
    let mut socket = crate::host::events::TestHost::new(&server);
    let source = trashed.clone();
    let target = restored.clone();
    let worker = tokio::spawn(async move {
        while let Some(Ok(Message::Text(text))) = socket.next().await {
            let request: Value = plain_libs::serde_json::from_str(&text).unwrap();
            let result = match request["method"].as_str().unwrap() {
                "systemCapabilities" => json!([]),
                "mdnsMulticast" => json!(false),
                "mediaProviderTrashRows" => json!([{
                    "id":"42", "path":source, "displayName":"clip.mp4",
                    "volumeRoot":root, "mediaType":3, "mimeType":"video/mp4"
                }]),
                "mediaProviderRows" => json!([{
                    "id":"42", "path":source, "trashed":true,
                    "mimeType":"video/mp4", "volumeRoot":root
                }]),
                "mediaProviderWrite" => {
                    let write = &request["params"]["writes"][0];
                    assert_eq!(write["expectedPath"], json!(source));
                    assert_eq!(write["setTrash"], false);
                    std::fs::rename(&source, &target).unwrap();
                    json!([{"id":"42","count":1,"row":{
                        "id":"42","path":target,"trashed":false,"mimeType":"video/mp4","volumeRoot":root
                    }}])
                }
                method => panic!("unexpected method {method}"),
            };
            socket
                .send(Message::Text(json!({"id":request["id"],"result":result}).to_string().into()))
                .await
                .unwrap();
        }
    });
    let mut events = server.runtime_state().events.subscribe();
    let response = call(
        server.port,
        &token,
        format!("mutation {{restoreFiles(paths:[{}]){{id status error completedPaths}}}}", json!(trashed)),
    )
    .await;
    let state = server.runtime_state().core;
    let task = completed_file_task(&state.files, &state.events, &state.native_client_id().unwrap(), &response["data"]["restoreFiles"]).await;
    assert_eq!(task["status"], "DONE", "{task}");
    assert_eq!(task["completedPaths"], json!([trashed]));
    assert!(!trashed.exists());
    assert!(restored.is_file());
    let mut content = 0;
    let mut videos = 0;
    while let Ok(event) = events.try_recv() {
        if event.event_type == "CONTENT_CHANGED" {
            content += 1;
        }
        if event.event_type == plain_rs::infrastructure::events::MEDIA_UPDATED
            && plain_rs::features::services::files::catalog_events::includes(
                &event.payload,
                plain_rs::features::enums::DataType::Video,
            )
        {
            videos += 1;
        }
    }
    assert_eq!(videos, 1, "the video library still needs its own update");
    assert_eq!(content, 0);
    worker.abort();
    let _ = worker.await;
    server.shutdown().await;
}

#[tokio::test]
async fn trash_and_delete_batches_update_volumes_on_completion() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let server = ContentServer::open(&temp.path().join("core")).unwrap();
    let native = server.native_graphql().unwrap();
    let state = server.runtime_state().core;
    let execute = |document: String| {
        let native = &native;
        let state = &state;
        async move {
            let response = native.execute(plain_graphql::Request::new(document)).await;
            assert!(response.errors.is_empty(), "{:?}", response.errors);
            let mut data = response.data.into_json().unwrap();
            if let Some(fields) = data.as_object_mut() {
                for receipt in fields.values_mut().filter(|value| value["status"] == "QUEUED") {
                    *receipt = completed_file_task(&state.files, &state.events, native.client_id(), receipt).await;
                }
            }
            data
        }
    };
    let paths = ["first.txt", "second.txt"].map(|name| {
        let path = temp.path().join(name);
        std::fs::write(&path, b"fixture").unwrap();
        path
    });
    let mut events = server.runtime_state().events.subscribe();
    let trash = execute(format!("mutation {{trashFiles(paths:{}){{id status}}}}", json!(paths))).await;
    assert_eq!(trash["trashFiles"]["status"], "DONE", "{trash}");
    let mut trash_updates = 0;
    while let Ok(event) = events.try_recv() {
        trash_updates += usize::from(event.event_type == plain_rs::infrastructure::events::VOLUME_CHANGED);
    }
    let rows = execute("{trashedFiles(query:\"\",offset:0,limit:10){path}}".to_owned()).await;
    let paths = rows["trashedFiles"].as_array().unwrap().iter()
        .map(|row| row["path"].as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(paths.len(), 2);
    let removed = execute(format!("mutation {{deleteFiles(paths:{}){{id status completedPaths}}}}", json!(paths))).await;
    assert_eq!(removed["deleteFiles"]["status"], "DONE", "{removed}");
    assert_eq!(removed["deleteFiles"]["completedPaths"], json!(paths));
    let mut delete_updates = 0;
    while let Ok(event) = events.try_recv() {
        delete_updates += usize::from(event.event_type == plain_rs::infrastructure::events::VOLUME_CHANGED);
    }
    assert_eq!((trash_updates, delete_updates), (1, 1));
    server.shutdown().await;
}

#[tokio::test]
async fn trashed_files_skips_missing_paths_before_pagination() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let server = ContentServer::open(&temp.path().join("core")).unwrap();
    let native = server.native_graphql().unwrap();
    let state = server.runtime_state().core;
    let execute = |document: String| {
        let native = &native;
        let state = &state;
        async move {
            let response = native.execute(plain_graphql::Request::new(document)).await;
            assert!(response.errors.is_empty(), "{:?}", response.errors);
            let mut data = response.data.into_json().unwrap();
            if let Some(fields) = data.as_object_mut() {
                for receipt in fields.values_mut().filter(|value| value["status"] == "QUEUED") {
                    *receipt = completed_file_task(&state.files, &state.events, native.client_id(), receipt).await;
                }
            }
            data
        }
    };
    let paths = ["a-gone.txt", "b-present.txt", "c-present.txt"].map(|name| {
        let path = temp.path().join(name);
        std::fs::write(&path, b"fixture").unwrap();
        path
    });
    let trash = execute(format!("mutation {{trashFiles(paths:{}){{id status}}}}", json!(paths))).await;
    assert_eq!(trash["trashFiles"]["status"], "DONE", "{trash}");
    let rows = execute("{trashedFiles(query:\"\",offset:0,limit:10){path}}".to_owned()).await;
    std::fs::remove_file(rows["trashedFiles"][0]["path"].as_str().unwrap()).unwrap();
    for (offset, name) in ["b-present.txt", "c-present.txt"].into_iter().enumerate() {
        let rows = execute(format!("{{trashedFiles(query:\"\",offset:{offset},limit:1){{name}}}}")).await;
        assert_eq!(rows["trashedFiles"], json!([{"name":name}]));
    }
    server.shutdown().await;
}

#[tokio::test]
#[ignore = "local synthetic directory restore benchmark"]
async fn benchmark_directory_restore_http() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let prefs = plain_rs::features::prefs::Prefs::load(&temp.path().join("prefs.json")).unwrap();
    let token = plain_libs::utils::base64::base64_encode(&[19; 32]);
    let server = ContentServer::start(&temp.path().join("core"), &token, Arc::new(prefs)).unwrap();
    let state = server.runtime_state().core;
    let native = server.native_graphql().unwrap();
    let root = temp.path().join("tree");
    let mut paths = vec![root.to_str().unwrap().to_owned()];
    for i in 0..240 {
        let dir = root.join(i.to_string());
        std::fs::create_dir_all(&dir).unwrap();
        paths.push(dir.to_str().unwrap().to_owned());
        for j in 0..100 {
            let path = dir.join(format!("{j}.txt"));
            std::fs::write(&path, []).unwrap();
            paths.push(path.to_str().unwrap().to_owned());
        }
    }
    let rows = state.db.record_file_paths(&paths, None).unwrap();
    let run = |field: &'static str, path: String| {
        let native = &native;
        let state = &state;
        async move {
            let query = format!("mutation {{ {field}(paths:[{path:?}]) {{ id status }} }}");
            let response = native.execute(plain_graphql::Request::new(query)).await;
            assert!(response.errors.is_empty(), "{:?}", response.errors);
            let data = response.data.into_json().unwrap();
            let id = data[field]["id"].as_str().unwrap();
            let mut events = state.events.subscribe();
            loop {
                let task = state.files.list(native.client_id().into(), format!("ids:{id}")).await.unwrap().remove(0);
                assert_ne!(task.status, FileTaskStatus::Error, "{}", task.error);
                if task.status == FileTaskStatus::Done {
                    break;
                }
                events.recv().await.unwrap();
            }
        }
    };
    let start = std::time::Instant::now();
    run("trashFiles", paths[0].clone()).await;
    eprintln!("trash {:?} entries={}", start.elapsed(), paths.len());
    let trash = plain_rs::features::files::trash::Trash::new(state.db.clone());
    let item = trash.load_item(&rows[0].id).unwrap().unwrap();
    let info = PathBuf::from(&item.disk).join(".plain-trash/info").join(format!("{}.json", item.id));
    let client = http_client::builder().build().unwrap();
    let start = std::time::Instant::now();
    let probe = async {
        while !root.exists() {
            tokio::task::yield_now().await;
        }
        for (path, text) in [("/health", "OK"), ("/", "<title>PlainApp</title>")] {
            let url = format!("http://127.0.0.1:{}{path}", server.port);
            let response = client.get(url).bearer_auth(&token).send().await.unwrap();
            assert_eq!(response.status(), 200);
            assert!(response.text().await.unwrap().contains(text));
            eprintln!("{path} {:?} pending={}", start.elapsed(), info.exists());
        }
        info.exists()
    };
    let (_, pending) = tokio::join!(run("restoreFiles", item.path.to_str().unwrap().into()), probe);
    eprintln!("restore {:?}", start.elapsed());
    assert!(!info.exists());
    assert_eq!(trash.trash_count("").unwrap(), 0);
    assert_eq!(state.db.file(&rows.last().unwrap().id).unwrap().unwrap().path, rows.last().unwrap().path);
    server.shutdown().await;
    assert!(pending, "HTTP requests must complete during the index update");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn catalog_waiter_keeps_http_available_during_a_write() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let prefs = plain_rs::features::prefs::Prefs::load(&temp.path().join("prefs.json")).unwrap();
    let token = plain_libs::utils::base64::base64_encode(&[19; 32]);
    let server = ContentServer::start(&temp.path().join("core"), &token, Arc::new(prefs)).unwrap();
    let state = server.runtime_state();
    let db = state.core.db.clone();
    let writer = db.clone();
    let (locked, ready) = tokio::sync::oneshot::channel();
    let (release, wait) = std::sync::mpsc::channel();
    let write = tokio::task::spawn_blocking(move || writer.with_conn(|conn| {
        let tx = conn.unchecked_transaction().unwrap();
        locked.send(()).unwrap();
        let served = wait.recv_timeout(std::time::Duration::from_secs(5)).is_ok();
        tx.commit().unwrap();
        served
    }));
    ready.await.unwrap();
    let (reading, started) = tokio::sync::oneshot::channel();
    let read = tokio::spawn(async move {
        reading.send(()).unwrap();
        plain_rs::features::files::trash::Trash::new(db).trash_count("").unwrap()
    });
    started.await.unwrap();
    assert!(!state.peer_status.connections.hint(&state.db, "unknown").unwrap());
    let client = http_client::builder().build().unwrap();
    for path in ["/health", "/"] {
        let response = client.get(format!("http://127.0.0.1:{}{path}", server.port))
            .bearer_auth(&token).send().await.unwrap();
        assert_eq!(response.status(), 200);
    }
    assert!(release.send(()).is_ok() && write.await.unwrap(), "HTTP waited for the catalog lock");
    read.await.unwrap();
    server.shutdown().await;
}
