use crate::graphql::resolvers::files::types::File;
use plain_rs::features::prefs::settings::FileSortBy;
use std::path::Path;
use super::*;
use crate::test_support::schema::SchemaFixture as PublicSchema;
use plain_rs::features::prefs::Prefs;
use plain_rs::infrastructure::db::Db;
use plain_rs::infrastructure::host::bridge::Host;
use plain_libs::serde_json::{Value, json};
use std::{fs, sync::Arc};

const GRANTED: &str = r#"["FILES"]"#;

#[tokio::test]
async fn volumes_preserve_saved_grants_before_ios_can_mount_them() {
    let (dir, schema) = fixture_with(GRANTED, |method, _| match method {
        "systemMountFacts" => json!([{
            "id": "physical", "path": "/storage", "name": "Internal",
        }]),
        other => panic!("unexpected host call {other}"),
    });
    schema.data::<Arc<FilePlatform>>().unwrap().use_sdk_for_test();
    let db = schema.data::<Arc<Db>>().unwrap();
    let path = dir.path().join("granted");
    let grant = db.save_volume_bookmark(None, path.to_str().unwrap(), &[0, 8, 255]).unwrap();
    db.set_volume_alias(&grant.id, "Photos", true).unwrap();
    let document = "{ volumes { id name path mountPoint isAvailable totalBytes usedBytes bookmark } }";
    let execute = |origin| plain_graphql::Request::new(document).data(origin);
    use crate::graphql::executor::RequestOrigin;
    let local = schema.execute(execute(RequestOrigin::Local)).await;
    assert!(local.errors.is_empty(), "{:?}", local.errors);
    let data = local.data.into_json().unwrap();
    let volumes = data["volumes"].as_array().unwrap();
    assert_eq!(volumes.iter().find(|row| row["id"] == grant.id).unwrap(), &json!({
        "id": grant.id, "name": "Photos", "path": path, "mountPoint": null,
        "isAvailable": false, "totalBytes": null, "usedBytes": null, "bookmark": "AAj/",
    }));
    let remote = schema.execute(execute(RequestOrigin::Remote)).await;
    assert!(remote.errors.is_empty(), "{:?}", remote.errors);
    let data = remote.data.into_json().unwrap();
    let volumes = data["volumes"].as_array().unwrap();
    assert!(volumes.iter().all(|row| row["id"] != grant.id && row["bookmark"].is_null()));
}

#[tokio::test]
async fn file_classification_is_available_in_the_main_file_contract_without_hiding_entries() {
    struct Files;
    #[plain_graphql::Object]
    impl Files {
        async fn entries(&self) -> Vec<File> {
            ["/etc", "/home/person/etc", "/System", "/Users"]
                .into_iter()
                .map(|path| file(&json!({"path":path})))
                .collect()
        }
    }
    let schema = plain_graphql::Schema::new(
        Files,
        plain_graphql::EmptyMutation,
        plain_graphql::EmptySubscription,
    );
    let response = schema.execute("{entries{path isSystem}}").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let value = response.data.into_json().unwrap();
    assert_eq!(
        value["entries"][0]["isSystem"],
        cfg!(any(target_os = "linux", target_os = "android"))
    );
    assert_eq!(value["entries"][1]["isSystem"], false);
    assert_eq!(value["entries"][2]["isSystem"], cfg!(target_os = "macos"));
    assert_eq!(value["entries"][3]["isSystem"], false);
    assert_eq!(value["entries"].as_array().unwrap().len(), 4);
}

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

fn fixture(permissions: &str) -> (plain_libs::temporary::TempDir, PublicSchema) {
    fixture_with(permissions, |method, params| match method {
        "systemAccessFacts" => {
            assert_eq!(params["features"], json!(["FILES"]));
            json!({"granted":{"FILES":true}})
        }
        other => panic!("unexpected host call {other}"),
    })
}

fn fixture_with(
    permissions: &str,
    handler: impl Fn(&str, Value) -> Value + Send + 'static,
) -> (plain_libs::temporary::TempDir, PublicSchema) {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(Prefs::load(&dir.path().join("prefs.json")).unwrap());
    prefs
        .set(
            "api_permissions",
            json!(plain_libs::serde_json::from_str::<Vec<String>>(permissions).unwrap()),
        )
        .unwrap();
    let db = Arc::new(Db::open(&dir.path().join("data.db")).unwrap());
    let host = Arc::new(Host::default());
    let (events, _) = tokio::sync::broadcast::channel(16);
    let schema =
        crate::test_support::schema::build(host.clone(), events, prefs, db, dir.path().into());
    stub(host, handler);
    (dir, schema)
}

fn schema_host(schema: &PublicSchema) -> Arc<Host> {
    schema.data::<Arc<Host>>().unwrap().clone()
}

fn sample_tree(dir: &std::path::Path) -> std::path::PathBuf {
    let root = dir.join("storage");
    fs::create_dir_all(root.join("nested")).unwrap();
    fs::write(root.join("alpha.txt"), b"alpha").unwrap();
    fs::write(root.join("beta.png"), b"beta").unwrap();
    fs::write(root.join("nested/gamma.txt"), b"gamma").unwrap();
    root
}

#[tokio::test]
async fn files_are_gated_on_storage_permission() {
    let (_dir, schema) = fixture("[]");
    let response = schema
        .execute(
            r#"query { files(root:"/storage", offset:0, limit:10, query:"", sortBy:NAME_ASC) { name } }"#,
        )
        .await;
    assert_eq!(response.errors.len(), 1);
    assert_eq!(response.errors[0].message, "NO_PERMISSION");
}

#[tokio::test]
async fn trash_count_matches_filtered_list_before_pagination() {
    let (dir, schema) = fixture(GRANTED);
    let root = sample_tree(dir.path());
    let paths = [root.join("alpha.txt"), root.join("beta.png")];
    let response = schema
        .execute(plain_graphql::Request::new(format!(
            "mutation {{ trashFiles(paths: {}) {{ id status }} }}",
            plain_libs::serde_json::to_string(&paths).unwrap()
        )).data("fixture".to_owned()))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(schema.complete_file_task("fixture", response, "trashFiles").await["status"], "DONE");
    for (query, expected) in [(" ALPHA.TXT ", 1_i32), ("missing-name", 0), ("", 2)] {
        let response = schema
            .execute(&format!(
                "query {{ trashedFileCount(query: {query:?}) trashedFiles(query: {query:?}, offset: 0, limit: 1) {{ name }} }}"
            ))
            .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        let data = response.data.into_json().unwrap();
        assert_eq!(data["trashedFileCount"], expected);
        assert_eq!(
            data["trashedFiles"].as_array().unwrap().len(),
            expected.min(1) as usize
        );
    }
    assert!(
        !schema.execute("{ trashedFileCount }").await.errors.is_empty()
    );
    let (_denied_dir, denied) = fixture("[]");
    let response = denied.execute(r#"{ trashedFileCount(query: "") }"#).await;
    assert_eq!(response.errors[0].message, "NO_PERMISSION");
}

#[tokio::test]
async fn a_directory_page_is_read_through_the_shared_filesystem_walk() {
    let (dir, schema) = fixture(GRANTED);
    let root = sample_tree(dir.path());
    let response = schema
        .execute(&format!(
            r#"query {{ files(root:{:?}, offset:0, limit:10, query:"", sortBy:NAME_ASC)
                      {{ name path size isDir childCount mediaId }} }}"#,
            root.to_string_lossy()
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let items = data["files"].as_array().unwrap();
    let names: Vec<&str> = items
        .iter()
        .map(|item| item["name"].as_str().unwrap())
        .collect();
    // Directories first, then files by name — the same ordering the app's
    // own file browser sees.
    assert_eq!(names, vec!["nested", "alpha.txt", "beta.png"]);
    assert_eq!(items[0]["isDir"], true);
    assert_eq!(items[1]["isDir"], false);
    assert_eq!(items[1]["size"], 5);
    assert_eq!(items[0]["childCount"], 1);
    // The empty sentinel is a null id, never "".
    assert_eq!(items[1]["mediaId"], Value::Null);
}

#[tokio::test]
async fn file_child_counts_follow_aliases_fragments_and_conditional_fields() {
    let (dir, schema) = fixture(GRANTED);
    let root = sample_tree(dir.path());
    let query = format!(
        r#"query($count: Boolean!) {{
            entries: files(root:{:?}, offset:0, limit:10, query:"", sortBy:NAME_ASC) {{
                name ...Counts
            }}
        }} fragment Counts on File {{ total: childCount @include(if:$count) }}"#,
        root.to_string_lossy()
    );
    for selected in [false, true] {
        let response = schema
            .execute(plain_graphql::Request::new(&query).variables(
                plain_graphql::Variables::from_json(json!({"count": selected})),
            ))
            .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        let data = response.data.into_json().unwrap();
        let child = &data["entries"][0];
        assert_eq!(child["name"], "nested");
        if selected {
            assert_eq!(child["total"], 1);
        } else {
            assert!(child.get("total").is_none());
        }
    }
}

#[tokio::test]
async fn a_file_count_ignores_paging_but_honours_the_query() {
    let (dir, schema) = fixture(GRANTED);
    let root = sample_tree(dir.path());
    let response = schema
        .execute(&format!(
            r#"query {{ all: fileCount(root:{:?}, query:"")
                      txt: fileCount(root:{:?}, query:".txt") }}"#,
            root.to_string_lossy(),
            root.to_string_lossy()
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(data["all"], 3);
    // A bare token is the DSL's name filter, and it searches recursively —
    // so gamma.txt counts even though it is one level down.
    assert_eq!(data["txt"], 2);
}

#[tokio::test]
async fn the_page_and_the_count_describe_the_same_query() {
    let (dir, schema) = fixture(GRANTED);
    let root = sample_tree(dir.path());
    let response = schema
        .execute(&format!(
            r#"query {{ files(root:{:?}, offset:0, limit:2, query:"", sortBy:SIZE_DESC) {{ name }}
                      fileCount(root:{:?}, query:"") }}"#,
            root.to_string_lossy(),
            root.to_string_lossy()
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(data["files"].as_array().unwrap().len(), 2);
    assert_eq!(data["fileCount"], 3);
}

#[tokio::test]
async fn file_info_combines_rust_gps_with_sdk_decode_bounds() {
    let (dir, schema) = fixture_with(GRANTED, |method, _| match method {
        "systemAccessFacts" => json!({"granted":{"FILES":true}}),
        "imageDecodeBounds" => json!({"width": 4032, "height": 3024}),
        other => panic!("unexpected host call {other}"),
    });
    let path = dir.path().join("pic.jpg");
    fs::write(&path, image_gps_metadata()).unwrap();
    let response = schema
        .execute(plain_graphql::Request::new(format!(
            r#"query {{ fileInfo(path:{:?}) {{ path size updatedAt
                      data {{ ... on ImageFileInfo {{ width height location {{ latitude longitude }} }} }} }} }}"#,
            path.to_string_lossy()
)).data(plain_rs::features::services::files::info::Info::sdk(schema_host(&schema))))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(data["fileInfo"]["size"], 200);
    assert_eq!(data["fileInfo"]["data"]["width"], 4032);
    assert_eq!(data["fileInfo"]["data"]["height"], 3024);
    assert_eq!(data["fileInfo"]["data"]["location"]["latitude"], 1.5);
    assert_eq!(data["fileInfo"]["data"]["location"]["longitude"], -2.5);
}

#[tokio::test]
async fn the_path_extension_selects_the_media_type_and_rust_sniffs_the_container() {
    let (dir, schema) = fixture_with(GRANTED, |method, _| match method {
        "systemAccessFacts" => json!({"granted":{"FILES":true}}),
        other => panic!("unexpected host call {other}"),
    });
    let path = dir.path().join("track.m4a");
    fs::copy(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../plain-rs/testdata/audio-untagged.mp3"
        ),
        &path,
    )
    .unwrap();
    let response = schema
        .execute(plain_graphql::Request::new(format!(
            r#"query {{ fileInfo(path:{:?})
                      {{ data {{ ... on AudioFileInfo {{ durationMs location {{ latitude longitude }} }} }} }} }}"#,
            path.to_string_lossy()
)).data(plain_rs::features::services::files::info::Info::sdk(schema_host(&schema))))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert!(data["fileInfo"]["data"]["durationMs"].as_i64().unwrap() > 0);
    assert_eq!(data["fileInfo"]["data"]["location"], Value::Null);
}

/// A plain-text name is not media: no probe runs at all, and `data` is null.
#[tokio::test]
async fn a_non_media_name_probes_nothing() {
    let (dir, schema) = fixture(GRANTED);
    let path = dir.path().join("notes.txt");
    fs::write(&path, b"notes").unwrap();
    let response = schema
        .execute(&format!(
            r#"query {{ fileInfo(path:{:?}) {{ data {{ ... on ImageFileInfo {{ width }} }} }} }}"#,
            path.to_string_lossy()
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["fileInfo"]["data"],
        Value::Null
    );
}

#[tokio::test]
async fn missing_file_info_is_null_and_empty_files_have_real_metadata() {
    let (dir, schema) = fixture(GRANTED);
    let empty = dir.path().join("empty.txt");
    fs::write(&empty, []).unwrap();
    let response = schema.execute(&format!(
        "{{ missing: fileInfo(path:{:?}) {{ size updatedAt }} empty: fileInfo(path:{:?}) {{ size updatedAt data {{ __typename }} }} }}",
        dir.path().join("missing.jpg").to_string_lossy(), empty.to_string_lossy()
    )).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert!(data["missing"].is_null());
    assert_eq!(data["empty"]["size"], 0);
    assert_ne!(data["empty"]["updatedAt"], "1970-01-01T00:00:00.000Z");
    assert!(data["empty"]["data"].is_null());
}

#[cfg(unix)]
#[tokio::test]
async fn file_info_preserves_filesystem_errors() {
    let (dir, schema) = fixture(GRANTED);
    let path = dir.path().join("cycle.jpg");
    std::os::unix::fs::symlink(&path, &path).unwrap();
    let response = schema.execute(&format!(
        "{{ fileInfo(path:{:?}) {{ size }} }}", path.to_string_lossy()
    )).await;
    assert_eq!(response.errors.len(), 1);
    assert!(response.data.into_json().unwrap()["fileInfo"].is_null());
}

#[tokio::test]
async fn extensionless_files_do_not_use_a_client_media_hint() {
    let (dir, schema) = fixture(GRANTED);
    let path = dir.path().join("extensionless");
    fs::write(&path, b"plain bytes").unwrap();
    let response = schema.execute(&format!(
        "{{ fileInfo(path:{:?}) {{ size data {{ __typename }} }} }}", path.to_string_lossy()
    )).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    assert_eq!(data["fileInfo"]["size"], 11);
    assert!(data["fileInfo"]["data"].is_null());
}

#[tokio::test]
async fn retired_file_roots_and_filename_override_are_rejected() {
    let (_dir, schema) = fixture(GRANTED);
    for document in [
        r#"{ pathExists(path:"/unused") }"#,
        r#"{ pathKind(path:"/unused") }"#,
        r#"mutation { copyFile(src:"/unused",dst:"/unused",overwrite:false) }"#,
        r#"mutation { moveFile(src:"/unused",dst:"/unused",overwrite:false) }"#,
        r#"{ fileInfo(path:"/unused",fileName:"audio.mp3") { size } }"#,
    ] {
        assert!(!schema.execute(document).await.errors.is_empty(), "{document}");
    }
}

#[tokio::test]
async fn a_denied_path_is_never_probed_for_media() {
    let (_dir, schema) = fixture_with(GRANTED, |method, _| match method {
        "systemAccessFacts" => json!({"granted":{"FILES":false}}),
        other => panic!("media probe ran for a denied path: {other}"),
    });
    schema.data::<Arc<plain_rs::features::services::files::platform::FilePlatform>>()
        .unwrap().use_sdk_for_test();
    let external = plain_libs::temporary::tempdir().unwrap();
    let path = external.path().join("denied.jpg");
    fs::write(&path, image_gps_metadata()).unwrap();
    let response = schema.execute(&format!(
        "{{ fileInfo(path:{:?}) {{ size data {{ ... on ImageFileInfo {{ width }} }} }} }}", path.to_string_lossy()
    )).await;
    assert_eq!(response.errors.len(), 1);
    assert!(response.errors[0].message.contains("permission"));
    assert!(response.data.into_json().unwrap()["fileInfo"].is_null());
}

#[tokio::test]
async fn remote_home_stats_without_files_permission_skip_volume_reads() {
    let (_dir, schema) = fixture("[]");
    schema
        .data::<Arc<plain_rs::features::services::files::platform::FilePlatform>>()
        .unwrap()
        .use_sdk_for_test();
    let host = schema_host(&schema);
    let (generation, mut requests) = host.connect();
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = calls.clone();
    tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            host.reply(generation, json!({
                "id": request["id"], "error": "Permission denied (os error 13)"
            })).unwrap();
        }
    });
    let response = schema.execute(
        plain_graphql::Request::new(r#"query homeStats { noteCount(query: "") volumes { id } }"#)
            .data(crate::graphql::executor::RequestOrigin::Remote),
    ).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(response.data.into_json().unwrap(), json!({"noteCount":0, "volumes":[]}));
    let refresh = schema.execute(
        plain_graphql::Request::new("mutation { refreshVolumeSizes }")
            .data(crate::graphql::executor::RequestOrigin::Remote),
    ).await;
    assert!(!refresh.errors.is_empty());
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn remote_volumes_with_files_permission_return_volume_facts() {
    let (_dir, schema) = fixture_with(GRANTED, |method, _| match method {
        "systemMountFacts" => json!([
            {"id":"path:/storage","name":"Internal","path":"/storage","mountPoint":"/storage",
             "fsType":"ext4","totalBytes":100,"freeBytes":60,"remote":false,
             "alias":"","driveType":"INTERNAL_STORAGE","diskId":""},
            {"id":"path:/storage/1234-5678","name":"","path":"/storage/1234-5678",
             "mountPoint":"/storage/1234-5678","fsType":"vfat","totalBytes":10,"usedBytes":4,
             "freeBytes":6,"remote":false,"alias":"Host alias","label":"USB","driveType":"USB_STORAGE","diskId":"1234"},
            {"id":"app-data","path":"/app","driveType":"APP","totalBytes":null,"freeBytes":null},
            {"id":"total-only","path":"/total-only","totalBytes":75},
            {"id":"zero","path":"/zero","totalBytes":0,"freeBytes":0},
        ]),
        other => panic!("unexpected host call {other}"),
    });
    schema
        .data::<Arc<plain_rs::features::services::files::platform::FilePlatform>>()
        .unwrap()
        .use_sdk_for_test();
    let response = schema
        .execute(
            r#"query { volumes { id name mountPoint fsType totalBytes usedBytes
                                remote driveType diskId } }"#,
        )
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let mounts = response.data.into_json().unwrap();
    let mounts = mounts["volumes"].as_array().unwrap();
    assert_eq!(mounts[0]["driveType"], "INTERNAL_STORAGE");
    assert_eq!(mounts[0]["totalBytes"], 100);
    assert_eq!(mounts[0]["usedBytes"], 40);
    assert_eq!(mounts[1]["usedBytes"], 4);
    assert_eq!(mounts[1]["driveType"], "USB_STORAGE");
    assert_eq!(mounts[1]["name"], "USB");
    assert_eq!(mounts[1]["diskId"], "1234");
    assert_eq!(mounts[2].get("totalBytes"), Some(&Value::Null));
    assert_eq!(mounts[2].get("usedBytes"), Some(&Value::Null));
    assert_eq!(mounts[3]["totalBytes"], 75);
    assert_eq!(mounts[3].get("usedBytes"), Some(&Value::Null));
    assert_eq!(mounts[4]["totalBytes"], 0);
    assert_eq!(mounts[4]["usedBytes"], 0);
}

/// The bookmarks come straight out of Rust SQLite — the host is never
/// asked, because doing so would re-enter this root once `main_graphql`
/// serves the public schema.
#[tokio::test]
async fn favorite_folders_are_read_from_the_rust_store() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(Prefs::load(&dir.path().join("prefs.json")).unwrap());
    let db = Arc::new(Db::open(&dir.path().join("data.db")).unwrap());
    let host = Arc::new(Host::default());
    stub(host.clone(), |method, _| {
        panic!("unexpected host call {method}")
    });
    plain_rs::features::favorites::add_full_path(
        &db,
        "/storage/emulated/0",
        "/storage/emulated/0/DCIM",
    )
    .unwrap();
    plain_rs::features::favorites::add_full_path(
        &db,
        "/storage/emulated/0",
        "/storage/emulated/0/Download",
    )
    .unwrap();
    plain_rs::features::favorites::set_alias(&db, "/storage/emulated/0", "DCIM", "Camera").unwrap();
    let (events, _) = tokio::sync::broadcast::channel(16);
    let schema = crate::test_support::schema::build(host, events, prefs, db, dir.path().into());

    let response = schema
        .execute(r#"query { favoriteFolders { rootPath fullPath alias } }"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let items = response.data.into_json().unwrap();
    let items = items["favoriteFolders"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["fullPath"], "/storage/emulated/0/DCIM");
    assert_eq!(items[0]["alias"], "Camera");
    assert_eq!(items[1]["fullPath"], "/storage/emulated/0/Download");
    assert_eq!(items[1]["alias"], Value::Null);
}

#[tokio::test]
async fn recent_files_are_gated_and_projected_from_the_store() {
    let (dir, schema) = fixture_with(GRANTED, |method, _| panic!("unexpected host call {method}"));
    let first = dir.path().join("a.txt");
    let second = dir.path().join("b.mp4");
    std::fs::write(&first, b"hello world!").unwrap();
    std::fs::write(&second, vec![0u8; 4096]).unwrap();
    let _prefs = schema
        .data::<Arc<plain_rs::features::prefs::Prefs>>()
        .unwrap()
        .clone();
    schema
        .data::<Arc<plain_rs::features::services::files::platform::FilePlatform>>()
        .unwrap()
        .recent_files
        .add(&first.to_string_lossy());
    schema
        .data::<Arc<plain_rs::features::services::files::platform::FilePlatform>>()
        .unwrap()
        .recent_files
        .add(&second.to_string_lossy());

    let response = schema
        .execute(r#"query { recentFiles { name path mediaId size isDir } }"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let items = data["recentFiles"].as_array().unwrap();
    assert_eq!(items.len(), 2, "{data}");
    assert_eq!(items[0]["name"], "b.mp4");
    assert_eq!(items[0]["size"], 4096);
    assert_eq!(items[1]["name"], "a.txt");
    assert_eq!(items[1]["size"], 12);
    assert_eq!(items[1]["mediaId"], Value::Null);
    assert_eq!(items[0]["isDir"], false);
}

/// Every mutation returns the whole list, so a client re-renders from the
/// response instead of guessing what happened to rows it did not touch.
#[tokio::test]
async fn favorite_folder_mutations_return_the_whole_list() {
    let (_dir, schema) = fixture("[]");
    let response = schema
        .execute(
            r#"mutation { addFavoriteFolder(rootPath:"/storage/emulated/0",
                                fullPath:"/storage/emulated/0/DCIM") { fullPath alias } }"#,
        )
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["addFavoriteFolder"],
        json!([{"fullPath": "/storage/emulated/0/DCIM", "alias": null}])
    );

    let response = schema
        .execute(
            r#"mutation { setFavoriteFolderAlias(fullPath:"/storage/emulated/0/DCIM", alias:"Camera")
                          { fullPath alias } }"#,
        )
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let list = response.data.into_json().unwrap();
    let list = &list["setFavoriteFolderAlias"];
    assert_eq!(list[0]["alias"], "Camera");

    let response = schema
        .execute(r#"mutation { removeFavoriteFolder(fullPath:"/storage/emulated/0/DCIM") { fullPath } }"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["removeFavoriteFolder"],
        json!([])
    );
}

/// Removing a folder that is already gone is a no-op, not an error: the
/// client cannot tell the two apart and would only show a spurious failure.
#[tokio::test]
async fn removing_an_unknown_favorite_folder_is_a_no_op() {
    let (_dir, schema) = fixture("[]");
    let response = schema
        .execute(r#"mutation { removeFavoriteFolder(fullPath:"/nope") { fullPath } }"#)
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["removeFavoriteFolder"],
        json!([])
    );
}

#[test]
fn sort_by_maps_onto_what_the_directory_walk_can_do() {
    assert!(matches!(
        FileSortBy::UpdatedAtDesc.into(),
        plain_libs::filesystem::SortBy::DateDesc
    ));
    assert!(matches!(
        FileSortBy::SizeAsc.into(),
        plain_libs::filesystem::SortBy::SizeAsc
    ));
    assert!(matches!(
        FileSortBy::NameDesc.into(),
        plain_libs::filesystem::SortBy::NameDesc
    ));
    assert!(plain_libs::serde_json::from_str::<FileSortBy>("\"TAKEN_AT_DESC\"").is_err());
}

#[tokio::test]
async fn video_details_and_stat_only_aliases_use_rust_without_whole_host_metadata() {
    let (dir, schema) = fixture_with(GRANTED, move |method, _| {
        panic!("Unexpected platform operation {method}")
    });
    let path = dir.path().join("video.mp4");
    fs::write(&path, b"sample").unwrap();
    let execute = |query: &str| {
        plain_graphql::Request::new(query)
            .variables(plain_graphql::Variables::from_json(json!({"path":path})))
            .data(plain_rs::features::services::files::info::Info::sdk(
                schema_host(&schema),
            ))
    };
    let response = schema
        .execute(execute(
            "query($path:String!){alias:fileInfo(path:$path){size path}}",
        ))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(response.data.into_json().unwrap()["alias"]["size"], 6);
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../plain-rs/testdata/video-h264-baseline.mp4"),
        &path,
    )
    .unwrap();
    let response = schema.execute(execute("query($path:String!){fileInfo(path:$path){metadata:data{... on VideoFileInfo{width height rotation displayWidth displayHeight durationMs bitrate frameRate takenAt title artist location{latitude longitude}}}}}")).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let facts = &data["fileInfo"]["metadata"];
    assert_eq!(facts["width"], 320);
    assert_eq!(facts["height"], 240);
    assert_eq!(facts["displayWidth"], 320);
    assert_eq!(facts["displayHeight"], 240);
    assert_eq!(facts["durationMs"], 6000);
    assert!(facts["frameRate"].as_f64().unwrap() > 0.0);
}

#[tokio::test]
async fn native_main_image_info_reads_directly_without_media_host_dispatch() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(&directory.path().join("core")).unwrap();
    let (_generation, mut requests) = core.runtime_state().host.connect();
    let path = directory.path().join("photo.png");
    plain_libs::image::RgbImage::new(3, 2).save(&path).unwrap();
    let response = core.native_graphql().unwrap().execute(plain_graphql::Request::new("query($path:String!){fileInfo(path:$path){data{... on ImageFileInfo{width height}}}}")
        .variables(plain_graphql::Variables::from_json(json!({"path":path})))).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["fileInfo"]["data"],
        json!({"width":3,"height":2})
    );
    assert!(requests.try_recv().is_err());
    core.stop_core().await;
}

#[tokio::test]
async fn batched_file_paths_use_native_rust_data_without_platform_requests() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let (_generation, mut requests) = state.host.connect();
    let paths = vec![
        "app://icons/image.png",
        "app://../outside",
        "fid:invalid",
        "file:///tmp/file%20name.png",
        "app://icons/image.png",
    ];
    let values = plain_libs::serde_json::to_value(
        core.native_management()
            .unwrap()
            .file_paths(paths.into_iter().map(str::to_owned).collect())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        values[0],
        directory
            .path()
            .join("icons/image.png")
            .to_string_lossy()
            .as_ref()
    );
    assert!(values[1].is_null());
    assert!(values[2].is_null());
    assert_eq!(values[3], "/tmp/file name.png");
    assert_eq!(values[0], values[4]);
    assert!(requests.try_recv().is_err());
    drop(state);
    core.shutdown().await;
}

#[tokio::test]
async fn native_file_actions_resolve_registered_attachments_without_graphql() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let source = directory.path().join("document.txt");
    std::fs::write(&source, b"attachment").unwrap();
    let file = plain_rs::features::chat::attachments::app_file_store::import_file(
        &state.db,
        &state.directory,
        &source,
        "document.txt",
        "text/plain",
    )
    .unwrap();
    let suffix = std::path::Path::new(&file.real_path)
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    let (_generation, mut requests) = state.host.connect();
    let paths = plain_libs::serde_json::to_value(
        core.native_management()
            .unwrap()
            .file_paths(vec![
                format!("fid:{suffix}"),
                format!("fid:{}.wrong", file.id),
                "documents/plain.txt".into(),
            ])
            .unwrap(),
    )
    .unwrap();
    let resolved = std::path::PathBuf::from(paths[0].as_str().unwrap());
    assert!(resolved.is_absolute());
    assert_eq!(std::fs::read(resolved).unwrap(), b"attachment");
    assert!(paths[1].is_null());
    assert_eq!(
        std::path::Path::new(paths[2].as_str().unwrap()),
        state.directory.join("documents/plain.txt")
    );
    assert!(requests.try_recv().is_err());
    assert!(
        plain_rs::features::chat::attachments::app_file_store::release(
            &state.db,
            &state.directory,
            &file.id,
        )
        .unwrap()
    );
    assert_eq!(
        core.native_management()
            .unwrap()
            .file_paths(vec![format!("fid:{suffix}")])
            .unwrap(),
        vec![None]
    );
    assert!(requests.try_recv().is_err());
    core.stop_core().await;
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tokio::test]
async fn native_main_audio_info_uses_shared_rust_parsing_without_the_media_feature_or_a_host() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(&directory.path().join("core")).unwrap();
    let path = directory.path().join("audio.mp3");
    std::fs::copy(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../plain-rs/testdata/audio-untagged.mp3"),
        &path,
    )
    .unwrap();
    let (_generation, mut requests) = core.runtime_state().host.connect();
    let response = core.native_graphql().unwrap().execute(plain_graphql::Request::new(
        "query($path:String!){fileInfo(path:$path){data{... on AudioFileInfo{durationMs location{latitude longitude}}}}}"
    ).variables(plain_graphql::Variables::from_json(json!({"path":path})))).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let info = response.data.into_json().unwrap()["fileInfo"]["data"].clone();
    assert_eq!(info["durationMs"].as_i64().unwrap() / 1000, 4);
    assert!(info["location"].is_null());
    assert!(requests.try_recv().is_err());
    core.stop_core().await;
}

fn image_gps_metadata() -> Vec<u8> {
    let mut bytes = vec![0; 200];
    bytes[..4].copy_from_slice(b"II\x2a\0");
    bytes[4..8].copy_from_slice(&8u32.to_le_bytes());
    bytes[8..10].copy_from_slice(&1u16.to_le_bytes());
    bytes[10..12].copy_from_slice(&0x8825u16.to_le_bytes());
    bytes[12..14].copy_from_slice(&4u16.to_le_bytes());
    bytes[14..18].copy_from_slice(&1u32.to_le_bytes());
    bytes[18..22].copy_from_slice(&64u32.to_le_bytes());
    bytes[64..66].copy_from_slice(&4u16.to_le_bytes());
    for (index, tag, kind, count, value) in [
        (0, 1u16, 2u16, 2u32, u32::from(b'N')),
        (1, 2, 5, 3, 128),
        (2, 3, 2, 2, u32::from(b'W')),
        (3, 4, 5, 3, 152),
    ] {
        let start = 66 + index * 12;
        bytes[start..start + 2].copy_from_slice(&tag.to_le_bytes());
        bytes[start + 2..start + 4].copy_from_slice(&kind.to_le_bytes());
        bytes[start + 4..start + 8].copy_from_slice(&count.to_le_bytes());
        bytes[start + 8..start + 12].copy_from_slice(&value.to_le_bytes());
    }
    for (start, degrees) in [(128, 1u32), (152, 2)] {
        for (index, value) in [degrees, 30, 0].into_iter().enumerate() {
            let position = start + index * 8;
            bytes[position..position + 4].copy_from_slice(&value.to_le_bytes());
            bytes[position + 4..position + 8].copy_from_slice(&1u32.to_le_bytes());
        }
    }
    bytes
}

#[tokio::test]
async fn duration_only_media_info_uses_shared_rust_probing_through_aliases_and_fragments() {
    let (directory, schema) = fixture(GRANTED);
    let path = directory.path().join("audio.mp3");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../plain-rs/testdata/audio-untagged.mp3"),
        &path,
    )
    .unwrap();
    let document = "query($path:String!){fileInfo(path:$path){metadata:data{__typename ...DurationOnly}}} fragment DurationOnly on AudioFileInfo{time:durationMs}";
    let request = plain_graphql::Request::new(document)
        .variables(plain_graphql::Variables::from_json(json!({"path":path})))
        .data(plain_rs::features::services::files::info::Info::sdk(
            schema_host(&schema),
        ));
    let response = schema.execute(request).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let metadata = response.data.into_json().unwrap()["fileInfo"]["metadata"].clone();
    assert_eq!(metadata["__typename"], "AudioFileInfo");
    assert_eq!(metadata["time"].as_i64().unwrap() / 1000, 4);
}

#[tokio::test]
async fn type_only_media_info_never_requests_sdk_metadata() {
    let (directory, schema) = fixture(GRANTED);
    for (name, kind) in [
        ("video.mp4", "VideoFileInfo"),
        ("photo.jpg", "ImageFileInfo"),
        ("audio.mp3", "AudioFileInfo"),
    ] {
        let path = directory.path().join(name);
        fs::write(&path, b"not a media container").unwrap();
        let response = schema.execute(plain_graphql::Request::new(
            "query($path:String!){fileInfo(path:$path){data{__typename}}}"
        ).variables(plain_graphql::Variables::from_json(json!({"path":path})))
            .data(plain_rs::features::services::files::info::Info::sdk(schema_host(&schema))))
            .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert_eq!(
            response.data.into_json().unwrap()["fileInfo"]["data"]["__typename"],
            kind
        );
    }
}

#[tokio::test]
async fn duration_only_video_info_does_not_read_stream_or_tag_metadata() {
    let (directory, schema) = fixture(GRANTED);
    let path = directory.path().join("video.mp4");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../plain-rs/testdata/video-h264-baseline.mp4"),
        &path,
    )
    .unwrap();
    let response = schema.execute(plain_graphql::Request::new(
        "query($path:String!){fileInfo(path:$path){metadata:data{... on VideoFileInfo{time:durationMs}}}}"
    ).variables(plain_graphql::Variables::from_json(json!({"path":path})))
        .data(plain_rs::features::services::files::info::Info::sdk(schema_host(&schema))))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap()["fileInfo"]["metadata"]["time"]
            .as_i64()
            .unwrap()
            / 1000,
        6
    );
}

#[tokio::test]
async fn unknown_duration_only_file_info_returns_null_without_platform_metadata() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let samples = Arc::new(AtomicUsize::new(0));
    let calls = samples.clone();
    let (directory, schema) = fixture_with(GRANTED, move |method, _| match method {
        "systemAccessFacts" => json!({"granted":{"FILES":true}}),
        other => {
            calls.fetch_add(1, Ordering::SeqCst);
            panic!("Unexpected host operation: {other}");
        }
    });
    let path = directory.path().join("unrecognized.mp4");
    fs::write(&path, b"unsupported container").unwrap();
    let response = schema.execute(plain_graphql::Request::new(
        "query($path:String!){fileInfo(path:$path){data{... on VideoFileInfo{durationMs}}}}"
    ).variables(plain_graphql::Variables::from_json(json!({"path":path})))
        .data(plain_rs::features::services::files::info::Info::sdk(schema_host(&schema))))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert!(response.data.into_json().unwrap()["fileInfo"]["data"].is_null());
    assert_eq!(samples.load(Ordering::SeqCst), 0);
}

#[test]
fn location_projection_preserves_decimal_precision_and_rejects_invalid_points() {
    let point = location(&json!({"rawLocation":"+12.345678-123.456789+3.25/"})).unwrap();
    assert_eq!(point.latitude, 12.345678);
    assert_eq!(point.longitude, -123.456789);
    assert!(location(&json!({"rawLocation":"junk+12.3456-123.1234/"})).is_none());
    assert!(location(&json!({"rawLocation":"+91.0000-123.1234/"})).is_none());
}

#[tokio::test]
async fn file_queries_resolve_shared_references_and_preserve_the_requested_path() {
    let (dir, schema) = fixture(GRANTED);
    let source = dir.path().join("clip.mp4");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../plain-rs/testdata/video-h264-baseline.mp4"),
        &source,
    )
    .unwrap();
    let store = plain_rs::features::files::app_files::FileStore::new(
        schema.data::<Arc<Db>>().unwrap().clone(),
        dir.path().to_path_buf(),
    );
    let stored = store
        .import_file(&source, "clip.mp4", "video/mp4", false)
        .unwrap();
    let suffix = Path::new(&stored.real_path)
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    let references = [
        "app://clip.mp4".to_owned(),
        format!("file://{}", source.display()),
        format!("fid:{suffix}"),
    ];
    for reference in references {
        let response = schema.execute(plain_graphql::Request::new(
            "query($path:String!){fileInfo(path:$path){path size data{... on VideoFileInfo{width height durationMs}}}}"
        ).variables(plain_graphql::Variables::from_json(json!({"path":reference})))).await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        let data = response.data.into_json().unwrap();
        assert_eq!(data["fileInfo"]["path"], reference);
        assert_eq!(
            data["fileInfo"]["size"],
            fs::metadata(&source).unwrap().len()
        );
        assert_eq!(data["fileInfo"]["data"]["width"], 320);
        assert_eq!(data["fileInfo"]["data"]["height"], 240);
        assert_eq!(data["fileInfo"]["data"]["durationMs"], 6000);
    }
    for reference in [
        "",
        " ",
        ".",
        "app://../clip.mp4",
        "fid:invalid",
        "file://remote/clip.mp4",
    ] {
        let response = schema.execute(plain_graphql::Request::new(
            "query($path:String!){fileInfo(path:$path){path size data{__typename}}}"
        ).variables(plain_graphql::Variables::from_json(json!({"path":reference})))).await;
        assert!(!response.errors.is_empty(), "invalid reference: {reference}");
    }
}

#[tokio::test]
async fn native_volumes_do_not_request_a_host_or_storage_permission() {
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let observed = calls.clone();
    let (_dir, schema) = fixture_with("[]", move |_, _| {
        observed.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        json!([])
    });
    let response = schema
        .execute(plain_graphql::Request::new("{ volumes { id path mountPoint totalBytes usedBytes } }")
            .data(crate::graphql::executor::RequestOrigin::Local))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert!(response.data.into_json().unwrap()["volumes"].is_array());
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[test]
fn volume_projection_preserves_stable_ids_and_explicit_statistics() {
    let partition = volume(&json!({"id":"part:disk:1", "path":null,"mountPoint":null,
        "totalBytes":100,"usedBytes":null,"freeBytes":null}));
    assert_eq!(partition.id.as_str(), "part:disk:1");
    assert!(partition.path.is_empty());
    assert!(partition.mount_point.is_none());
    assert_eq!(partition.total_bytes, Some(Long(100)));
    assert_eq!(partition.used_bytes, None);
    let mounted = volume(
        &json!({"id":"fsuuid:volume", "path":"/volume", "mountPoint":"/mounted",
        "totalBytes":100,"usedBytes":35,"freeBytes":60}),
    );
    assert_eq!(mounted.id.as_str(), "fsuuid:volume");
    assert_eq!(mounted.mount_point.as_deref(), Some("/mounted"));
    assert_eq!(mounted.used_bytes, Some(Long(35)));
    let sdk = volume(&json!({"path":"/storage", "totalBytes":100,"freeBytes":60}));
    assert_eq!(sdk.id.as_str(), "path:/storage");
    assert_eq!(sdk.mount_point.as_deref(), Some("/storage"));
    assert_eq!(sdk.used_bytes, Some(Long(40)));
}

#[tokio::test]
async fn media_duration_selection_uses_path_extensions_without_sdk_metadata() {
    let (directory, schema) = fixture(GRANTED);
    for (fixture_name, expected) in [("audio-untagged.mp3", 4), ("video-h264-baseline.mp4", 6)] {
        let path = directory.path().join(fixture_name);
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../plain-rs/testdata")
                .join(fixture_name),
            &path,
        )
        .unwrap();
        let response = schema.execute(plain_graphql::Request::new(
            "query($path:String!){fileInfo(path:$path){data{... on AudioFileInfo{durationMs} ... on VideoFileInfo{durationMs}}}}"
        ).variables(plain_graphql::Variables::from_json(json!({"path":path})))
            .data(plain_rs::features::services::files::info::Info::sdk(schema_host(&schema))))
            .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert_eq!(
            response.data.into_json().unwrap()["fileInfo"]["data"]["durationMs"]
                .as_i64()
                .unwrap()
                / 1000,
            expected
        );
    }
}

#[tokio::test]
async fn audio_duration_selection_keeps_null_for_missing_and_unknown_sources() {
    let (directory, schema) = fixture(GRANTED);
    let unsupported = directory.path().join("unsupported");
    fs::write(&unsupported, b"unsupported media bytes").unwrap();
    for path in [
        unsupported.to_string_lossy().into_owned(),
        directory
            .path()
            .join("missing")
            .to_string_lossy()
            .into_owned(),
    ] {
        let response = schema.execute(plain_graphql::Request::new(
            "query($path:String!){fileInfo(path:$path){data{... on AudioFileInfo{durationMs} ... on VideoFileInfo{durationMs}}}}"
        ).variables(plain_graphql::Variables::from_json(json!({"path":path})))
            .data(plain_rs::features::services::files::info::Info::sdk(schema_host(&schema))))
            .await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        assert!(response.data.into_json().unwrap()["fileInfo"]["data"].is_null());
    }
}

#[tokio::test]
async fn audio_duration_selection_preserves_permission_and_probe_errors() {
    let (_directory, schema) = fixture("[]");
    let response = schema.execute(
        "{fileInfo(path:\"missing\"){data{... on AudioFileInfo{durationMs}}}}"
    ).await;
    assert_eq!(response.errors.len(), 1);
    assert_eq!(response.errors[0].message, "NO_PERMISSION");
    let (directory, schema) = fixture(GRANTED);
    let path = directory.path().join("duration-source.mp3");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../plain-rs/testdata/audio-untagged.mp3"),
        &path,
    )
    .unwrap();
    schema
        .data::<Arc<plain_rs::features::services::files::duration_updates::Runtime>>()
        .unwrap()
        .shutdown()
        .await;
    let response = schema.execute(plain_graphql::Request::new(
        "query($path:String!){fileInfo(path:$path){data{... on AudioFileInfo{durationMs}}}}"
    ).variables(plain_graphql::Variables::from_json(json!({"path":path})))).await;
    assert_eq!(response.errors.len(), 1);
    assert_eq!(response.errors[0].message, "Media duration runtime stopped");
}

#[tokio::test]
async fn volume_schema_exposes_one_name_used_capacity_and_disk_reference() {
    let (_directory, schema) = fixture(GRANTED);
    let response = schema
        .execute("{mount:__type(name:\"Volume\"){fields{name}} disk:__type(name:\"Disk\"){fields{name}}}")
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let mount = data["mount"]["fields"].as_array().unwrap();
    let disk = data["disk"]["fields"].as_array().unwrap();
    assert!(mount.iter().any(|field| field["name"] == "diskId"));
    assert!(mount.iter().any(|field| field["name"] == "usedBytes"));
    assert!(mount.iter().any(|field| field["name"] == "name"));
    for removed in ["alias", "displayName", "label", "diskModel", "freeBytes"] {
        assert!(mount.iter().all(|field| field["name"] != removed));
    }
    assert!(disk.iter().any(|field| field["name"] == "model"));
}

#[tokio::test]
async fn trash_file_rows_match_directory_rows_before_the_move() {
    let (dir, schema) = fixture(GRANTED);
    let root = sample_tree(dir.path());
    fs::write(root.join("nested/.hidden"), b"hidden").unwrap();
    fs::create_dir(root.join("nested/child")).unwrap();
    fs::write(root.join("nested/child/deep"), b"deep").unwrap();
    let fields = "name size updatedAt isDir childCount";
    let q = format!(
        "{{files(root:{:?},query:\"show_hidden:true\",offset:0,limit:20,sortBy:NAME_ASC){{{fields}}}}}",
        root
    );
    let response = schema.execute(&q).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let before = response.data.into_json().unwrap()["files"].clone();
    let paths = [
        root.join("alpha.txt"),
        root.join("beta.png"),
        root.join("nested"),
    ];
    let response = schema
        .execute(plain_graphql::Request::new(format!(
            "mutation {{trashFiles(paths:{}){{id status}}}}",
            plain_libs::serde_json::to_string(&paths).unwrap()
        )).data("fixture".to_owned()))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(schema.complete_file_task("fixture", response, "trashFiles").await["status"], "DONE");
    let q = format!(
        "{{trashedFiles(query:\"\",offset:0,limit:20){{{fields}}}}}"
    );
    let response = schema.execute(&q).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let after = response.data.into_json().unwrap();
    let rows = after["trashedFiles"].as_array().unwrap();
    assert_eq!(rows.len(), before.as_array().unwrap().len());
    for item in before.as_array().unwrap() {
        assert!(
            rows.iter().any(|row| row == item),
            "{item}: {rows:?}"
        );
    }
}

#[tokio::test]
async fn trash_pages_include_hidden_names_and_order_duplicates_by_path() {
    let (dir, schema) = fixture(GRANTED);
    let root = sample_tree(dir.path());
    let paths = [root.join("nested/twin"), root.join(".hidden"), root.join("twin")];
    for path in &paths {
        fs::write(path, b"fixture").unwrap();
    }
    let response = schema.execute(plain_graphql::Request::new(format!(
        "mutation {{trashFiles(paths:{}){{id status}}}}",
        plain_libs::serde_json::to_string(&paths).unwrap()
    )).data("fixture".to_owned())).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(schema.complete_file_task("fixture", response, "trashFiles").await["status"], "DONE");
    let mut paths = Vec::new();
    for (offset, name) in [".hidden", "twin", "twin"].into_iter().enumerate() {
        let response = schema.execute(&format!(
            "{{trashedFiles(query:\"\",offset:{offset},limit:1){{name path}}}}"
        )).await;
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        let data = response.data.into_json().unwrap();
        let row = &data["trashedFiles"][0];
        assert_eq!(row["name"], name);
        paths.push(row["path"].as_str().unwrap().to_owned());
    }
    assert!(paths[1] < paths[2]);
}

#[tokio::test]
async fn trash_queries_do_not_scan_active_catalog_entries() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let (dir, schema) = fixture(GRANTED);
    let root = sample_tree(dir.path());
    let folder = root.join("nested");
    let child = folder.join("gamma.txt");
    fs::write(folder.join("second.txt"), b"fixture").unwrap();
    let db = schema.data::<Arc<Db>>().unwrap();
    db.record_file_paths(&[child.to_str().unwrap().into()], None)
        .unwrap();
    let response = schema
        .execute(plain_graphql::Request::new(format!(
            "mutation {{trashFiles(paths:[{folder:?}]){{id status completedPaths}}}}"
        )).data("fixture".to_owned()))
        .await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        schema.complete_file_task("fixture", response, "trashFiles").await["completedPaths"].as_array().unwrap().len(),
        1
    );

    let query = r#"{
        trashedFiles(query:"",offset:0,limit:200){name path size updatedAt isDir childCount}
        trashedFileCount(query:"")
    }"#;
    let measure = || async {
        let steps = Arc::new(AtomicUsize::new(0));
        let counter = steps.clone();
        db.with_conn(|conn| {
            conn.progress_handler(
                100,
                Some(move || {
                    counter.fetch_add(1, Ordering::Relaxed);
                    false
                }),
            )
        })
        .unwrap();
        let response = schema.execute(query).await;
        db.with_conn(|conn| conn.progress_handler(0, None::<fn() -> bool>))
            .unwrap();
        assert!(response.errors.is_empty(), "{:?}", response.errors);
        (
            response.data.into_json().unwrap(),
            steps.load(Ordering::Relaxed),
        )
    };
    let (before, baseline) = measure().await;
    assert_eq!(before["trashedFileCount"], 1);
    assert_eq!(before["trashedFiles"][0]["name"], "nested");
    assert_eq!(before["trashedFiles"][0]["isDir"], true);
    assert_eq!(before["trashedFiles"][0]["childCount"], 2);

    db.with_conn(|conn| {
        let (volume_id, trashed_rows): (String, i32) = conn.query_row(
            "SELECT volume_id,count(*) FROM files WHERE trashed_at IS NOT NULL GROUP BY volume_id",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        assert_eq!(trashed_rows, 2);
        let transaction = conn.transaction()?;
        {
            let mut insert = transaction.prepare(
                "INSERT INTO files(id,volume_id,path,file_name,kind,updated_at)
                 VALUES(?1,?2,?3,?1,'FILE','2000-01-01')",
            )?;
            for n in 0..4096 {
                insert.execute(plain_libs::rusqlite::params![
                    format!("active-{n}"),
                    volume_id,
                    format!("active/{n}")
                ])?;
            }
        }
        transaction.commit()
    })
    .unwrap();
    let (after, expanded) = measure().await;
    assert_eq!(after, before);
    assert!(
        expanded <= baseline + 2,
        "SQLite progress callbacks: {baseline} before, {expanded} after"
    );

    db.with_conn(|conn| {
        let (volume_id, payload, original, trashed_at): (String, String, String, String) = conn
            .query_row(
                "SELECT volume_id,path,original_path,trashed_at FROM files
                 WHERE trashed_at IS NOT NULL AND kind='DIRECTORY'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )?;
        let transaction = conn.transaction()?;
        {
            let mut insert = transaction.prepare(
                "INSERT INTO files(id,volume_id,path,file_name,kind,updated_at,trashed_at,original_path)
                 VALUES(?1,?2,?3,?1,'FILE',?4,?4,?5)",
            )?;
            for n in 0..4096 {
                insert.execute(plain_libs::rusqlite::params![
                    format!("descendant-{n}"),
                    volume_id,
                    format!("{payload}/nested/{n}"),
                    trashed_at,
                    format!("{original}/nested/{n}"),
                ])?;
            }
        }
        transaction.commit()
    })
    .unwrap();
    let (with_descendants, descendant_steps) = measure().await;
    assert_eq!(with_descendants, before);
    assert!(
        descendant_steps <= baseline + 2,
        "SQLite progress callbacks: {baseline} before, {descendant_steps} with descendants"
    );

    db.with_conn(|conn| {
        conn.execute(
            "UPDATE files SET missing=1 WHERE trashed_at IS NOT NULL AND kind='DIRECTORY'",
            [],
        )
    })
    .unwrap();
    let response = schema.execute(query).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    assert_eq!(
        response.data.into_json().unwrap(),
        json!({"trashedFiles": [], "trashedFileCount": 0})
    );
}
