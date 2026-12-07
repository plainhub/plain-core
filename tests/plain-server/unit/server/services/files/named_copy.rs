use crate::server::ContentServer;
use plain_graphql::{Request, Response, Variables};
use plain_libs::serde_json::json;
use std::sync::Arc;

async fn execute(
    core: &ContentServer,
    source: &str,
    target: &std::path::Path,
    name: &str,
) -> Response {
    core.native_graphql().unwrap().execute(Request::new(
        "mutation($source:String!,$directory:String!,$name:String!){copyFileToDirectory(src:$source,directory:$directory,name:$name)}",
    ).variables(Variables::from_json(json!({"source":source,"directory":target,"name":name})))).await
}

async fn resource_request(
    state: &crate::server::ServerState,
    generation: u64,
    requests: &mut tokio::sync::mpsc::Receiver<plain_libs::serde_json::Value>,
) -> plain_libs::serde_json::Value {
    loop {
        let request = requests.recv().await.unwrap();
        if request["method"] == "systemCapabilities" {
            state
                .host
                .reply(generation, json!({"id":request["id"],"result":[]}))
                .unwrap();
            continue;
        }
        assert_eq!(request["method"], "fileResourceStream");
        return request;
    }
}

#[tokio::test]
async fn provider_failure_never_publishes_partial_output_and_releases_staging() {
    for succeeds in [true, false] {
        let dir = plain_libs::temporary::tempdir().unwrap();
        let core = Arc::new(ContentServer::open(&dir.path().join("data")).unwrap());
        let state = core.runtime_state();
        let (generation, mut requests) = state.host.connect();
        let target = dir.path().join("exports");
        let running = {
            let core = core.clone();
            let target = target.clone();
            tokio::spawn(async move {
                execute(&core, "content://fixture/picked", &target, "picked.txt").await
            })
        };
        let request = resource_request(&state, generation, &mut requests).await;
        let stream = state
            .resources
            .attach_native(request["params"]["id"].as_str().unwrap(), generation)
            .unwrap();
        state
            .host
            .reply(generation, json!({"id":request["id"],"result":true}))
            .unwrap();
        let metadata: plain_libs::serde_json::Value =
            plain_libs::serde_json::from_str(&stream.next_request().await.unwrap().unwrap())
                .unwrap();
        assert_eq!(metadata["path"], "content://fixture/picked");
        stream.write(b"first".to_vec()).await.unwrap();
        if succeeds {
            stream.write(b" second".to_vec()).await.unwrap();
            stream.finish().await.unwrap();
        } else {
            stream.fail().await.unwrap();
        }
        let result = running.await.unwrap();
        if succeeds {
            assert!(result.errors.is_empty(), "{:?}", result.errors);
            assert_eq!(
                std::fs::read(target.join("picked.txt")).unwrap(),
                b"first second"
            );
        } else {
            assert!(!result.errors.is_empty());
            assert!(!target.exists());
        }
        assert_eq!(
            std::fs::read_dir(state.cache.root())
                .unwrap()
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.file_type().unwrap().is_file())
                .count(),
            0
        );
        core.stop_core().await;
    }
}

#[tokio::test]
async fn cache_clear_waits_for_owned_copy_after_the_graphql_waiter_is_canceled() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let core = Arc::new(ContentServer::open(&dir.path().join("data")).unwrap());
    let state = core.runtime_state();
    let (generation, mut requests) = state.host.connect();
    let target = dir.path().join("exports");
    let running = {
        let core = core.clone();
        let target = target.clone();
        tokio::spawn(
            async move { execute(&core, "ph://fixture/picked", &target, "picked.txt").await },
        )
    };
    let request = resource_request(&state, generation, &mut requests).await;
    let stream = state
        .resources
        .attach_native(request["params"]["id"].as_str().unwrap(), generation)
        .unwrap();
    state
        .host
        .reply(generation, json!({"id":request["id"],"result":true}))
        .unwrap();
    stream.write(b"owned".to_vec()).await.unwrap();
    assert!(state.cache_changes.try_write().is_err());
    running.abort();
    assert!(running.await.unwrap_err().is_cancelled());
    let clearing = {
        let state = state.clone();
        tokio::spawn(
            async move { plain_rs::infrastructure::cache::clear_application(&state).await },
        )
    };
    assert!(!target.exists());
    stream.write(b" copy".to_vec()).await.unwrap();
    stream.finish().await.unwrap();
    clearing.await.unwrap().unwrap();
    assert_eq!(
        std::fs::read(target.join("picked.txt")).unwrap(),
        b"owned copy"
    );
    core.stop_core().await;
}

#[tokio::test]
async fn invalid_destinations_are_rejected_before_provider_reads_or_network_work() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let fetched = Arc::new(AtomicUsize::new(0));
    let observed = fetched.clone();
    let routes = plain_libs::axum::Router::new().route(
        "/file",
        plain_libs::axum::routing::get(move || {
            let observed = observed.clone();
            async move {
                observed.fetch_add(1, Ordering::SeqCst);
                "unused"
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        plain_libs::axum::serve(listener, routes).await.unwrap();
    });
    let dir = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(&dir.path().join("data")).unwrap();
    let state = core.runtime_state();
    let (generation, mut requests) = state.host.connect();
    for source in [
        "content://fixture/picked".to_owned(),
        format!("http://{address}/file"),
    ] {
        for name in ["", "..", "../escape", "bad\\name"] {
            let response = tokio::time::timeout(
                std::time::Duration::from_secs(5),
                execute(&core, &source, &dir.path().join("exports"), name),
            )
            .await
            .unwrap();
            assert!(!response.errors.is_empty());
        }
        let response = tokio::time::timeout(
            std::time::Duration::from_secs(5),
            execute(&core, &source, std::path::Path::new("relative"), "file.txt"),
        )
        .await
        .unwrap();
        assert!(!response.errors.is_empty());
    }
    while let Ok(request) = requests.try_recv() {
        assert_eq!(request["method"], "systemCapabilities");
        state
            .host
            .reply(generation, json!({"id":request["id"],"result":[]}))
            .unwrap();
    }
    assert_eq!(fetched.load(Ordering::SeqCst), 0);
    assert!(!dir.path().join("exports").exists());
    core.stop_core().await;
    server.abort();
}

#[tokio::test]
async fn remote_copy_follows_redirects_fetches_fresh_bytes_and_leaves_no_output_on_http_failure() {
    use plain_libs::axum::{Router, http::StatusCode, response::Redirect, routing::get};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let requests = Arc::new(AtomicUsize::new(0));
    let count = requests.clone();
    let routes = Router::new()
        .route("/redirect", get(|| async { Redirect::temporary("/file") }))
        .route(
            "/file",
            get(move || {
                let count = count.clone();
                async move { format!("bytes-{}", count.fetch_add(1, Ordering::SeqCst)) }
            }),
        )
        .route("/missing", get(|| async { StatusCode::NOT_FOUND }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        plain_libs::axum::serve(listener, routes).await.unwrap();
    });
    let dir = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(&dir.path().join("data")).unwrap();
    let target = dir.path().join("exports");
    for (suffix, expected) in [("", b"bytes-0".as_slice()), (" (1)", b"bytes-1".as_slice())] {
        let result = execute(
            &core,
            &format!("http://{address}/redirect"),
            &target,
            "download.txt",
        )
        .await;
        assert!(result.errors.is_empty(), "{:?}", result.errors);
        assert_eq!(
            std::fs::read(target.join(format!("download{suffix}.txt"))).unwrap(),
            expected
        );
    }
    assert_eq!(requests.load(Ordering::SeqCst), 2);
    let result = execute(
        &core,
        &format!("http://{address}/missing"),
        &target,
        "missing.txt",
    )
    .await;
    assert!(!result.errors.is_empty());
    assert!(!target.join("missing.txt").exists());
    assert_eq!(
        std::fs::read_dir(core.cache_paths().root().join("remote_files"))
            .unwrap()
            .count(),
        0
    );
    core.stop_core().await;
    server.abort();
}

#[cfg(feature = "http_transport")]
#[tokio::test]
async fn public_url_copy_rejects_untrusted_tls_even_after_a_peer_cache_client_was_used() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let (certificate_pem, certificate_key) =
        plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let config = plain_rs::infrastructure::tls_identity::config(
        certificate_pem.as_slice(),
        certificate_key.as_slice(),
    )
    .unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    let router = plain_libs::axum::Router::new().route(
        "/file",
        plain_libs::axum::routing::get(move || {
            let calls = observed.clone();
            async move {
                calls.fetch_add(1, Ordering::SeqCst);
                "fixture bytes"
            }
        }),
    );
    let server = tokio::spawn(async move {
        let (_stop, stopped) = tokio::sync::watch::channel(false);
        plain_libs::protocols::https::serve(listener, router, config, stopped, None, None)
            .await
            .unwrap();
    });
    let dir = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(&dir.path().join("data")).unwrap();
    let state = core.runtime_state();
    let url = format!("https://localhost:{port}/file");
    let legacy = state
        .remote_cache
        .download(&url, "peer.bin", None, state.stop.clone(), None)
        .await
        .unwrap();
    assert_eq!(std::fs::read(legacy).unwrap(), b"fixture bytes");
    let target = dir.path().join("exports");
    let response = execute(&core, &url, &target, "public.bin").await;
    assert!(!response.errors.is_empty());
    assert!(!target.exists());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    core.stop_core().await;
    server.abort();
}

#[tokio::test]
async fn native_provider_uri_copy_is_not_exposed_to_remote_filesystem_callers() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(&dir.path().join("data")).unwrap();
    let state = core.runtime_state();
    state
        .prefs
        .set("api_permissions", json!(["FILES"]))
        .unwrap();
    let (generation, mut requests) = state.host.connect();
    let target = dir.path().join("exports");
    for source in ["content://fixture/picked", "ph://fixture/picked"] {
        let request = Request::new(
            "mutation($source:String!,$directory:String!){copyFileToDirectory(src:$source,directory:$directory,name:\"picked.txt\")}",
        ).variables(Variables::from_json(json!({"source":source,"directory":target})));
        let response = crate::graphql::executor::execute_graphql(
            &state.public,
            request,
            crate::graphql::executor::RequestContext::remote(Some(state.clone())),
        )
        .await;
        assert_eq!(response.errors.len(), 1);
        assert_eq!(response.errors[0].message, "NO_PERMISSION");
    }
    while let Ok(request) = requests.try_recv() {
        assert_eq!(request["method"], "systemCapabilities");
        state
            .host
            .reply(generation, json!({"id":request["id"],"result":[]}))
            .unwrap();
    }
    assert!(!target.exists());
    core.stop_core().await;
}

#[tokio::test]
async fn copies_logical_image_references_without_changing_the_source() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let data = dir.path().join("data");
    let core = ContentServer::open(&data).unwrap();
    let source = dir.path().join("source.png");
    std::fs::write(&source, b"original image").unwrap();
    let target = dir.path().join("exports");
    let reference = core
        .native_management()
        .unwrap()
        .import_note_image(source.to_string_lossy().into_owned(), "source.png".into())
        .await
        .unwrap();
    let state = core.runtime_state();
    let stored = plain_rs::features::services::files::references::resolve(
        state.db.clone(),
        state.directory.clone(),
        &reference,
    )
    .unwrap();
    for reference in [reference, stored] {
        let response = execute(&core, &reference, &target, "saved.png").await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        let saved = response.data.into_json().unwrap()["copyFileToDirectory"]
            .as_str()
            .unwrap()
            .to_owned();
        assert!(std::path::Path::new(&saved).starts_with(&target));
        assert_eq!(std::fs::read(saved).unwrap(), b"original image");
        assert_eq!(std::fs::read(&source).unwrap(), b"original image");
    }
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 2);
    let rejected = dir.path().join("REJECTED");
    let response = execute(&core, "app://../outside.png", &rejected, "escape.png").await;
    assert!(!response.errors.is_empty());
    assert!(!rejected.exists());
    core.stop_core().await;
}

#[tokio::test]
async fn schema_contract_named_copy_propagates_the_completed_task_error() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(&dir.path().join("data")).unwrap();
    let source = dir.path().join("source");
    std::fs::create_dir(&source).unwrap();
    std::fs::write(source.join("preserved.txt"), b"preserved").unwrap();
    let response = execute(&core, source.to_str().unwrap(), &source, "nested").await;
    assert_eq!(response.errors.len(), 1, "{:?}", response.errors);
    assert_eq!(
        response.errors[0].message,
        "cannot copy or move into source"
    );
    assert!(!source.join("nested").exists());
    assert_eq!(
        std::fs::read(source.join("preserved.txt")).unwrap(),
        b"preserved"
    );
    core.stop_core().await;
}

#[tokio::test]
async fn schema_contract_pagination_rejects_negative_offset_and_limit() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let core = ContentServer::open(&dir.path().join("data")).unwrap();
    let schema = core.native_graphql().unwrap();
    for field in [
        format!(
            "files(root:{:?},sortBy:NAME_ASC,",
            dir.path().to_str().unwrap()
        ),
        "notifications(".to_owned(),
        "appFiles(".to_owned(),
        "fileTasks(".to_owned(),
    ] {
        for (offset, limit) in [(-1, 1), (0, -1), (-1, -1)] {
            let query = if field == "fileTasks(" { "" } else { "query:\"\"," };
            let document = format!("{{{field}{query}offset:{offset},limit:{limit}){{__typename}}}}");
            let response = schema.execute(Request::new(document)).await;
            assert_eq!(response.errors.len(), 1, "{field}: {:?}", response.errors);
            assert_eq!(response.errors[0].message, "invalid pagination", "{field}");
        }
    }
    core.stop_core().await;
}
