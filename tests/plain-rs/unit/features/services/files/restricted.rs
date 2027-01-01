use super::*;
use plain_libs::serde_json::json;

#[tokio::test]
async fn only_local_system_folders_can_request_file_service() {
    let temp = plain_libs::temporary::tempdir().unwrap();
    let server = crate::test_runtime::Core::open(&temp.path().join("core")).unwrap();
    let state = server.runtime_state();
    state.file_platform.use_sdk_for_test();
    let host = state.host.clone();
    let (generation, mut requests) = host.connect();
    let folder = "/storage/emulated/0/Android/data";
    for (local, path) in [
        (false, folder),
        (true, "/storage/emulated/0/Android/media"),
        (true, "/storage/emulated/0/Android/database"),
        (true, "/storage/emulated/0/Download"),
        (true, "/data/data"),
    ] {
        assert!(
            RestrictedFiles::select(&state.file_platform, local, [path])
                .await
                .unwrap()
                .is_none()
        );
    }
    assert!(requests.try_recv().is_err());
    let worker = tokio::spawn(async move {
        for (method, result) in [
            ("systemCapabilities", json!(["ADB"])),
            (
                "systemRestrictedFile",
                json!({"name":"data","size":0,"directory":true,"modified":1}),
            ),
            (
                "systemRestrictedFile",
                json!({"name":"data","size":0,"directory":true,"modified":1,"children":2,"visible":1}),
            ),
            (
                "systemRestrictedFile",
                json!([
                    {"name":"item.txt","size":5,"directory":false,"modified":1},
                    {"name":".hidden","size":7,"directory":false,"modified":2}
                ]),
            ),
        ] {
            let request = requests.recv().await.unwrap();
            assert_eq!(request["method"], method);
            if method == "systemRestrictedFile" {
                assert_eq!(request["params"]["path"], folder);
                assert_eq!(
                    request["params"]["command"],
                    if result.is_array() { "LIST" } else { "STAT" }
                );
            }
            host.reply(generation, json!({"id":request["id"],"result":result}))
                .unwrap();
        }
    });
    let files = RestrictedFiles::select(&state.file_platform, true, [folder])
        .await
        .unwrap()
        .unwrap();
    assert!(files.stat(&format!("{folder}/../media")).await.is_err());
    let mut parents = [files.stat(folder).await.unwrap().unwrap()];
    files.count_roots(&mut parents, false).await.unwrap();
    let plan = plain_libs::filesystem::browse::Request {
        root: folder.into(),
        query: String::new(),
        sort_by: plain_libs::filesystem::SortBy::NameAsc,
        offset: 0,
        limit: None,
        count_only: false,
        count_children: false,
    }
    .plan()
    .unwrap();
    let page = files.page(plan).await.unwrap();
    assert_eq!(page.count, 1);
    assert_eq!(page.items[0].path, format!("{folder}/item.txt"));
    assert_eq!(parents[0].child_count as usize, page.items.len());
    worker.await.unwrap();
    state.host.disconnect(generation);
}
