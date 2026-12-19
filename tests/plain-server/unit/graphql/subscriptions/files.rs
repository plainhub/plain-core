use crate::server::ContentServer;
use plain_libs::serde_json::{Value, json};

#[tokio::test]
async fn file_task_returns_at_admission_and_subscription_restores_its_state() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let server = ContentServer::open(&directory.path().join("core")).unwrap();
    let state = server.runtime_state();
    let host = state.host.clone();
    let (generation, mut incoming) = host.connect();
    let provider = tokio::spawn(async move {
        while let Some(request) = incoming.recv().await {
            assert_eq!(request["method"], "systemAccessFacts");
            host.reply(generation, json!({"id":request["id"],"result":{"granted":{"FILES":true}}})).unwrap();
        }
    });
    let executor = server.native_graphql().unwrap();
    let source = directory.path().join("source.txt");
    let destination = directory.path().join("destination");
    std::fs::write(&source, b"fixture").unwrap();
    std::fs::create_dir(&destination).unwrap();
    let (release, gate) = tokio::sync::oneshot::channel();
    let foreign = state.files.enqueue("another-client", plain_rs::features::files::tasks::FileTaskType::CreateZip, vec![], async { (vec![], Ok(())) }).unwrap();
    state.files.enqueue(executor.client_id(), plain_rs::features::files::tasks::FileTaskType::CreateZip, vec![], async {
        gate.await.unwrap();
        (vec![], Ok(()))
    }).unwrap();
    let response = tokio::time::timeout(std::time::Duration::from_secs(2), executor.execute(
        plain_graphql::Request::new("mutation($source:[String!]!,$destination:String!){copyFiles(src:$source,dstDir:$destination){id status sourcePaths completedPaths createdAt}}")
            .variables(plain_graphql::Variables::from_json(json!({"source":[source], "destination":destination}))),
    )).await.expect("copy must return while the worker is busy");
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let task = &data["copyFiles"];
    assert_eq!(task["status"], "QUEUED");
    assert_eq!(task["sourcePaths"], json!([source]));
    assert_eq!(task["completedPaths"], json!([]));
    let created_at = task["createdAt"].as_str().expect("createdAt is exposed").to_owned();
    created_at.parse::<plain_rs::infrastructure::types::Instant>().expect("createdAt is an Instant");
    assert!(!destination.join("source.txt").exists());

    let handle = executor.open_subscriptions(Default::default()).unwrap();
    let session = executor.subscription_session(handle).unwrap();
    let subscribe = |id: &str| session.send(&json!({"type":"subscribe","id":id,"payload":{
        "query":"subscription { fileTasksChanged { id status sourcePaths completedPaths createdAt } }"
    }}).to_string()).unwrap();
    let foreign_id = foreign.id.as_str();
    let next = |id: &'static str, status: &'static str| {
        let session = &session;
        async move {
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let message: Value = plain_libs::serde_json::from_str(&session.read().await.unwrap()).unwrap();
                assert_ne!(message["type"], "error", "{message}");
                if message["id"] == id
                    && let Some(tasks) = message["payload"]["data"]["fileTasksChanged"].as_array()
                {
                    assert!(tasks.iter().any(|row| row["id"] == foreign_id));
                    if let Some(row) = tasks.iter().find(|row| row["id"] == task["id"] && row["status"] == status) {
                        break row.clone();
                    }
                }
            }
            }).await.unwrap()
        }
    };
    subscribe("in-progress");
    let queued = next("in-progress", "QUEUED").await;
    assert_eq!(queued["sourcePaths"], json!([source]));
    assert_eq!(queued["createdAt"], json!(created_at));
    release.send(()).unwrap();
    let done = next("in-progress", "DONE").await;
    assert_eq!(done["completedPaths"], json!([source]));
    assert_eq!(done["createdAt"], json!(created_at), "createdAt is preserved across completion");
    assert_eq!(std::fs::read(destination.join("source.txt")).unwrap(), b"fixture");
    session.send(r#"{"type":"complete","id":"in-progress"}"#).unwrap();
    subscribe("reattached");
    assert_eq!(next("reattached", "DONE").await["sourcePaths"], json!([]));
    let other = state.files.enqueue("another-client", plain_rs::features::files::tasks::FileTaskType::Trash, vec![], async { (vec![], Ok(())) }).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            let message: Value = plain_libs::serde_json::from_str(&session.read().await.unwrap()).unwrap();
            if message["payload"]["data"]["fileTasksChanged"].as_array().is_some_and(|rows|
                rows.iter().any(|row| row["id"] == other.id && row["status"] == "DONE")) {
                break;
            }
        }
    }).await.expect("another client's completed task must be pushed");
    let response = executor.execute("query { fileTasks(query: \"\", offset: 0, limit: 20) { id } }".into()).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert!(response.data.into_json().unwrap()["fileTasks"].as_array().unwrap().iter().any(|row| row["id"] == other.id));
    assert!(!state.files.delete_finished(executor.client_id(), &format!("ids:{}", other.id)).unwrap());
    executor.close_subscriptions(handle);
    server.shutdown().await;
    provider.abort();
}

#[tokio::test]
async fn volume_snapshot_starts_current_and_tracks_committed_changes() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let source = directory.path().join("source");
    std::fs::create_dir_all(source.join("nested")).unwrap();
    std::fs::write(source.join("nested/test"), b"abc").unwrap();
    std::fs::write(source.join(".hidden"), b"de").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&source, source.join("loop")).unwrap();
    let server = ContentServer::open(&directory.path().join("core")).unwrap();
    let state = server.runtime_state();
    let bookmark = state.db.save_volume_bookmark(None, source.to_str().unwrap(), b"fixture").unwrap();
    state.file_platform.use_sdk_for_test();
    let host = state.host.clone();
    let (generation, mut incoming) = host.connect();
    let (reported, facts) = tokio::sync::watch::channel(json!([
        {"bookmarkId":bookmark.id,"name":"Folder","path":source,"driveType":"INTERNAL_STORAGE"}
    ]));
    let provider = tokio::spawn(async move {
        while let Some(request) = incoming.recv().await {
            let result = match request["method"].as_str().unwrap() {
                "systemMountFacts" => facts.borrow().clone(),
                "systemAccessFacts" => json!({"granted":{"FILES":true}}),
                method => panic!("unexpected {method}"),
            };
            host.reply(generation, json!({"id":request["id"],"result":result})).unwrap();
        }
    });
    let executor = server.native_graphql().unwrap();
    let handle = executor.open_subscriptions(Default::default()).unwrap();
    let session = executor.subscription_session(handle).unwrap();
    let subscribe = |id: &str| session.send(&json!({"type":"subscribe","id":id,"payload":{
        "query":"subscription { volumeChanged { id name totalBytes usedBytes } }"
    }}).to_string()).unwrap();
    subscribe("volumes");
    let next_volumes = || async {
        tokio::time::timeout(std::time::Duration::from_secs(5), async {
            loop {
                let message: Value = plain_libs::serde_json::from_str(&session.read().await.unwrap()).unwrap();
                assert_eq!(message["type"], "next", "{message}");
                if message["payload"]["extensions"]["subscriptionReady"] != true {
                    assert!(message["payload"]["errors"].is_null(), "{message}");
                    return message["payload"]["data"]["volumeChanged"].clone();
                }
            }
        }).await.unwrap()
    };
    assert_eq!(next_volumes().await, json!([{"id":bookmark.id,"name":"Folder","totalBytes":null,"usedBytes":null}]));
    assert_eq!(next_volumes().await[0]["usedBytes"], 5);
    std::fs::write(source.join("nested/test"), b"changed").unwrap();
    let rename = |name: &str| plain_graphql::Request::new(
        "mutation($id:ID!, $name:String!) { setVolumeName(id:$id, name:$name) }"
    ).variables(plain_graphql::Variables::from_json(json!({"id":bookmark.id,"name":name})));
    let renamed = executor.execute(rename("New title")).await;
    assert!(renamed.errors.is_empty(), "{:?}", renamed.errors);
    assert_eq!(next_volumes().await, json!([{"id":bookmark.id,"name":"New title","totalBytes":null,"usedBytes":5}]));
    let reset = executor.execute(rename("")).await;
    assert!(reset.errors.is_empty(), "{:?}", reset.errors);
    assert_eq!(next_volumes().await, json!([{"id":bookmark.id,"name":"Folder","totalBytes":null,"usedBytes":5}]));
    let refresh = executor.execute("mutation { refreshVolumeSizes }".into()).await;
    assert!(refresh.errors.is_empty(), "{:?}", refresh.errors);
    assert_eq!(next_volumes().await[0]["usedBytes"], 9);
    let query = executor.execute("{ volumes { usedBytes } }".into()).await;
    assert_eq!(query.data.into_json().unwrap()["volumes"][0]["usedBytes"], 9);
    state.files.delete(source.join(".hidden").to_string_lossy().into_owned()).await.unwrap();
    assert_eq!(next_volumes().await[0]["usedBytes"], 9);
    session.send(r#"{"type":"complete","id":"volumes"}"#).unwrap();
    subscribe("reopened");
    assert_eq!(next_volumes().await[0]["usedBytes"], 9);
    assert_eq!(next_volumes().await[0]["usedBytes"], 7);
    reported.send_replace(json!([]));
    state.events.send(plain_rs::infrastructure::events::WsEvent::broadcast("ACCESS_UPDATED", "true".into())).unwrap();
    assert_eq!(next_volumes().await, json!([{"id":bookmark.id,"name":"source","totalBytes":null,"usedBytes":null}]));
    executor.close_subscriptions(handle);
    server.shutdown().await;
    provider.abort();
}

#[tokio::test]
async fn native_directory_search_streams_unindexed_files_in_excluded_directories_and_finishes() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let source = directory.path().join("node_modules");
    std::fs::create_dir(&source).unwrap();
    for index in 0..300 {
        std::fs::write(source.join(format!("needle-{index:03}.rs")), b"source").unwrap();
    }
    let server = ContentServer::open(&directory.path().join("core")).unwrap();
    let host = server.runtime_state().host.clone();
    let (generation, mut incoming) = host.connect();
    let permissions = tokio::spawn(async move {
        while let Some(request) = incoming.recv().await {
            assert_eq!(request["method"], "systemAccessFacts");
            host.reply(
                generation,
                json!({"id":request["id"],"result":{"granted":{"FILES":true}}}),
            )
            .unwrap();
        }
    });
    let executor = server.native_graphql().unwrap();
    let handle = executor.open_subscriptions(Default::default()).unwrap();
    let session = executor.subscription_session(handle).unwrap();
    session.send(&json!({"type":"subscribe","id":"search","payload":{
        "query":"subscription($root:String!){ fileSearchResults(root:$root,query:\"needle\",offset:0,limit:5,sortBy:NAME_ASC){items{name} count complete}}",
        "variables":{"root":directory.path().to_str().unwrap()}
    }}).to_string()).unwrap();
    let mut counts = Vec::new();
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while let Ok(message) = session.read().await {
            let message: Value = plain_libs::serde_json::from_str(&message).unwrap();
            if message["type"] == "complete" {
                break;
            }
            assert_eq!(message["type"], "next", "{message}");
            if message["payload"]["extensions"]["subscriptionReady"] == true {
                continue;
            }
            let page = &message["payload"]["data"]["fileSearchResults"];
            counts.push(page["count"].as_i64().unwrap());
            if page["complete"] == true {
                assert_eq!(page["count"], 300);
                assert_eq!(page["items"][0]["name"], "needle-000.rs");
            } else {
                assert!(page["count"].as_i64().unwrap() < 300);
            }
        }
    })
    .await
    .unwrap();
    assert!(counts.len() >= 2);
    executor.close_subscriptions(handle);
    server.shutdown().await;
    permissions.abort();
}

#[tokio::test]
async fn large_search_keeps_frames_bounded_and_waits_for_a_slow_reader() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let source = directory.path().join("source");
    std::fs::create_dir(&source).unwrap();
    for index in 0..10000 {
        std::fs::write(source.join(format!("needle-{index:05}.txt")), b"source").unwrap();
    }
    let server = ContentServer::open(&directory.path().join("core")).unwrap();
    let host = server.runtime_state().host.clone();
    let (generation, mut incoming) = host.connect();
    let permissions = tokio::spawn(async move {
        while let Some(request) = incoming.recv().await {
            host.reply(
                generation,
                json!({"id":request["id"],"result":{"granted":{"FILES":true}}}),
            )
            .unwrap();
        }
    });
    let executor = server.native_graphql().unwrap();
    let handle = executor.open_subscriptions(Default::default()).unwrap();
    let session = executor.subscription_session(handle).unwrap();
    session.send(&json!({"type":"subscribe","id":"search","payload":{
        "query":r#"subscription($root:String!){fileSearchResults(root:$root,query:"needle",offset:0,limit:10000,sortBy:NAME_ASC){items{name path size isDir createdAt updatedAt permission childCount} offset count complete}}"#,
        "variables":{"root":source.to_str().unwrap()}
    }}).to_string()).unwrap();
    let mut names = Vec::new();
    let mut final_page = false;
    tokio::time::timeout(std::time::Duration::from_secs(20), async {
        while let Ok(message) = session.read().await {
            assert!(message.len() < 1024 * 1024 - 48);
            let message: Value = plain_libs::serde_json::from_str(&message).unwrap();
            if message["type"] == "complete" {
                break;
            }
            assert_eq!(message["type"], "next", "{message}");
            if message["payload"]["extensions"]["subscriptionReady"] == true {
                continue;
            }
            let page = &message["payload"]["data"]["fileSearchResults"];
            let offset = page["offset"].as_i64().unwrap() as usize;
            if offset == 0 {
                names.clear();
            }
            assert_eq!(offset, names.len());
            let items = page["items"].as_array().unwrap();
            assert!(items.len() <= 128);
            names.extend(
                items
                    .iter()
                    .map(|item| item["name"].as_str().unwrap().to_owned()),
            );
            final_page |= page["complete"] == true;
            tokio::time::sleep(std::time::Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap();
    assert!(final_page);
    assert_eq!(names.len(), 1000);
    assert_eq!(names.first().unwrap(), "needle-00000.txt");
    assert_eq!(names.last().unwrap(), "needle-00999.txt");
    executor.close_subscriptions(handle);
    server.shutdown().await;
    permissions.abort();
}

#[test]
fn long_paths_split_by_byte_budget_before_the_record_count_limit() {
    let page = plain_libs::filesystem::browse::Page {
        count: 20,
        items: (0..20)
            .map(|index| plain_libs::filesystem::record::FileRecord {
                name: format!("needle-{index:03}"),
                path: format!("/{}-{index}", "segment/".repeat(4000)),
                permission: String::new(),
                created_at: None,
                updated_at: 0,
                size: 0,
                is_dir: false,
                child_count: 0,
                file_id: String::new(),
            })
            .collect(),
    };
    let batches = super::batches(page, true);
    assert_eq!(batches.len(), 3);
    let mut offset = 0;
    for (index, batch) in batches.into_iter().enumerate() {
        let batch = batch.unwrap();
        assert_eq!(batch.offset.0, offset);
        assert_eq!(batch.count.0, 20);
        assert_eq!(batch.complete, index == 2);
        assert!(batch.items.len() <= 8);
        offset += batch.items.len() as i64;
    }
    assert_eq!(offset, 20);
}
