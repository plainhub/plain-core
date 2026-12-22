use super::*;

fn row(id: &str, path: &Path, trash: bool, root: Option<&Path>) -> Row {
    Row {
        id: id.into(),
        path: path.to_string_lossy().into_owned(),
        trashed: trash,
        mime_type: "text/plain".into(),
        volume_root: root.map(|root| root.to_string_lossy().into_owned()),
    }
}

#[test]
fn trash_selection_preserves_idempotence_missing_rows_and_document_filtering() {
    let ids = vec!["1".into(), "2".into(), "3".into(), "4".into()];
    let a = row("1", Path::new("/one"), false, None);
    let b = row("2", Path::new("/two"), true, None);
    let mut c = row("3", Path::new("/three"), false, None);
    c.mime_type = "image/jpeg".into();
    let (planned, _, failed) = plan(
        DataType::Doc,
        Action::Trash,
        &ids,
        false,
        None,
        vec![a, b, c],
    )
    .unwrap();
    assert_eq!(planned.len(), 1);
    assert_eq!(planned[0].write(Action::Trash).set_trash, Some(true));
    assert!(!planned[0].write(Action::Trash).delete);
    assert_eq!(failed, vec!["2", "3", "4"]);
}

#[test]
fn delete_selection_matches_the_requested_trash_state() {
    let ids = vec!["1".into(), "2".into()];
    let (planned, _, failed) = plan(
        DataType::Image,
        Action::Delete,
        &ids,
        true,
        None,
        vec![
            row("1", Path::new("/one"), false, None),
            row("2", Path::new("/two"), true, None),
        ],
    )
    .unwrap();
    assert_eq!(planned[0].before.id, "2");
    assert!(planned[0].write(Action::Delete).delete);
    assert_eq!(failed, vec!["1"]);
}

#[test]
fn move_names_consider_existing_files_and_every_other_item_in_the_batch() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let destination = root.join("target");
    for name in ["a", "b", "target"] {
        std::fs::create_dir(root.join(name)).unwrap();
    }
    let a = root.join("a/note.txt");
    let b = root.join("b/note.txt");
    for path in [&a, &b, &destination.join("note.txt")] {
        std::fs::write(path, b"data").unwrap();
    }
    let ids = vec!["1".into(), "2".into()];
    let (planned, _, failed) = plan(
        DataType::Doc,
        Action::Move,
        &ids,
        false,
        Some(&destination),
        vec![
            row("1", &a, false, Some(&root)),
            row("2", &b, false, Some(&root)),
        ],
    )
    .unwrap();
    assert!(failed.is_empty());
    assert_eq!(
        Path::new(&planned[0].destination),
        destination.join("note (1).txt")
    );
    assert_eq!(
        Path::new(&planned[1].destination),
        destination.join("note (2).txt")
    );
    assert!(!destination.join("note (1).txt").exists());
    assert!(!destination.join("note (2).txt").exists());
}

#[test]
fn cross_volume_moves_are_rejected_before_any_sdk_write() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let source_root = root.join("volume");
    let destination = root.join("other");
    std::fs::create_dir(&source_root).unwrap();
    std::fs::create_dir(&destination).unwrap();
    let source = source_root.join("note.txt");
    std::fs::write(&source, b"source").unwrap();
    let (planned, _, failed) = plan(
        DataType::Doc,
        Action::Move,
        &["1".into()],
        false,
        Some(&destination),
        vec![row("1", &source, false, Some(&source_root))],
    )
    .unwrap();
    assert!(planned.is_empty());
    assert_eq!(failed, vec!["1"]);
    assert_eq!(std::fs::read(source).unwrap(), b"source");
}

#[test]
fn delete_receipt_requires_a_changed_count_and_an_absent_provider_row() {
    let ids: Vec<String> = vec!["1".into(), "2".into(), "3".into()];
    let rows = ids
        .iter()
        .map(|id| row(id, Path::new("/file"), false, None))
        .collect();
    let (planned, _, mut failed) =
        plan(DataType::Doc, Action::Delete, &ids, false, None, rows).unwrap();
    let successful = evaluate(
        Action::Delete,
        planned,
        vec![
            Receipt {
                id: "1".into(),
                count: 1,
                row: None,
            },
            Receipt {
                id: "2".into(),
                count: 0,
                row: None,
            },
            Receipt {
                id: "3".into(),
                count: 1,
                row: Some(row("3", Path::new("/file"), false, None)),
            },
        ],
        &mut failed,
    )
    .unwrap();
    assert_eq!(successful.len(), 1);
    assert_eq!(successful[0].id, "1");
    assert_eq!(failed, vec!["2", "3"]);
}

#[tokio::test]
async fn provider_delete_uses_two_batch_exchanges_and_no_business_action_on_host() {
    use std::sync::Arc;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let host = Arc::new(Host::default());
    let db =
        Arc::new(crate::infrastructure::db::Db::open(&directory.path().join("plain.db")).unwrap());
    let platform = super::super::platform::FilePlatform::new(
        host.clone(),
        db,
        directory.path().to_path_buf(),
        directory.path().join("cache"),
        #[cfg(not(feature = "runtime-media"))]
        tokio::sync::broadcast::channel(8).0,
        #[cfg(feature = "runtime-media")]
        Arc::new(super::super::media_scans::MediaScans::new(
            tokio::sync::broadcast::channel(8).0,
            std::env::temp_dir().join("plain-media-scan-cache"),
        )),
    );
    let (generation, mut requests) = host.connect();
    let worker = {
        let host = host.clone();
        tokio::spawn(async move {
            let request = requests.recv().await.unwrap();
            assert_eq!(request["method"], "mediaProviderRows");
            assert_eq!(
                request["params"],
                json!({"type":24,"ids":["1","2"],"includeVolumes":false})
            );
            host.reply(generation, json!({"id":request["id"],"result":[{"id":"1","path":"/one","trashed":false,"mimeType":"text/plain","volumeRoot":null},{"id":"2","path":"/two","trashed":false,"mimeType":"text/plain","volumeRoot":null}]})).unwrap();
            let request = requests.recv().await.unwrap();
            assert_eq!(request["method"], "mediaProviderWrite");
            let writes = request["params"]["writes"].as_array().unwrap();
            assert_eq!(writes.len(), 2);
            for write in writes {
                assert_eq!(write["delete"], true);
                assert!(write.get("action").is_none());
            }
            host.reply(generation, json!({"id":request["id"],"result":[{"id":"1","count":1,"row":null},{"id":"2","count":0,"row":null}]})).unwrap();
            let stale = requests.recv().await.unwrap();
            assert_eq!(stale["method"], "mediaProviderRows");
            host.reply(generation, json!({"id":stale["id"],"result":[{"id":"2","path":"/moved","trashed":true,"mimeType":"text/plain","volumeRoot":null}]})).unwrap();
        })
    };
    let outcome = run(
        &host,
        &platform,
        DataType::Doc,
        Action::Delete,
        &["1".into(), "2".into()],
        false,
        "",
        None,
    )
    .await
    .unwrap();
    assert_eq!(outcome.successful.len(), 1);
    assert_eq!(outcome.failed_ids, vec!["2"]);
    let stale = run(
        &host,
        &platform,
        DataType::Doc,
        Action::Delete,
        &["2".into()],
        true,
        "",
        Some("/two"),
    )
    .await;
    assert!(matches!(stale, Err(error) if error == "Selected media path changed"));
    worker.await.unwrap();
}

#[tokio::test]
async fn provider_move_into_the_current_folder_completes_without_calling_the_provider_write() {
    use std::sync::Arc;
    let directory = plain_libs::temporary::tempdir().unwrap();
    std::fs::create_dir(directory.path().join("media")).unwrap();
    let root = directory.path().join("media").canonicalize().unwrap();
    let source = root.join("note.txt");
    std::fs::write(&source, b"same").unwrap();
    std::fs::create_dir(directory.path().join("cache")).unwrap();
    let host = Arc::new(Host::default());
    let db =
        Arc::new(crate::infrastructure::db::Db::open(&directory.path().join("plain.db")).unwrap());
    let platform = super::super::platform::FilePlatform::new(
        host.clone(),
        db,
        directory.path().to_path_buf(),
        directory.path().join("cache"),
        #[cfg(not(feature = "runtime-media"))]
        tokio::sync::broadcast::channel(8).0,
        #[cfg(feature = "runtime-media")]
        Arc::new(super::super::media_scans::MediaScans::new(
            tokio::sync::broadcast::channel(8).0,
            std::env::temp_dir().join("plain-media-scan-cache"),
        )),
    );
    let (generation, mut requests) = host.connect();
    let worker = {
        let host = host.clone();
        let source = source.clone();
        let root = root.clone();
        tokio::spawn(async move {
            let request = requests.recv().await.unwrap();
            assert_eq!(request["method"], "mediaProviderRows");
            host.reply(
                generation,
                json!({"id":request["id"],"result":[{"id":"1","path":source,"trashed":false,"mimeType":"text/plain","volumeRoot":root}]}),
            )
            .unwrap();
            // No mediaProviderWrite must follow; answer anything else so a regression fails loudly instead of hanging.
            if let Ok(Some(extra)) =
                tokio::time::timeout(std::time::Duration::from_millis(300), requests.recv()).await
            {
                host.reply(
                    generation,
                    json!({"id":extra["id"],"error":"unexpected provider write"}),
                )
                .unwrap();
            }
        })
    };
    let outcome = run(
        &host,
        &platform,
        DataType::Doc,
        Action::Move,
        &["1".into()],
        false,
        root.to_str().unwrap(),
        None,
    )
    .await
    .unwrap();
    assert!(outcome.failed_ids.is_empty());
    assert_eq!(outcome.successful.len(), 1);
    assert_eq!(outcome.successful[0].id, "1");
    assert_eq!(
        outcome.successful[0].destination_path,
        source.to_string_lossy()
    );
    assert_eq!(std::fs::read(&source).unwrap(), b"same");
    worker.await.unwrap();
}

#[test]
fn moving_into_the_current_folder_is_a_no_op_success_without_a_provider_write() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let source_dir = root.join("a");
    let destination = root.join("target");
    std::fs::create_dir(&source_dir).unwrap();
    std::fs::create_dir(&destination).unwrap();
    let same = source_dir.join("note.txt");
    let other = destination.join("other.txt");
    std::fs::write(&same, b"same").unwrap();
    std::fs::write(&other, b"other").unwrap();
    let ids = vec!["1".into(), "2".into()];
    let (planned, unchanged, failed) = plan(
        DataType::Doc,
        Action::Move,
        &ids,
        false,
        Some(&source_dir),
        vec![
            row("1", &same, false, Some(&root)),
            row("2", &other, false, Some(&root)),
        ],
    )
    .unwrap();
    assert!(failed.is_empty());
    assert_eq!(unchanged.len(), 1);
    assert_eq!(unchanged[0].id, "1");
    assert_eq!(unchanged[0].path, same.to_string_lossy());
    assert_eq!(unchanged[0].destination_path, same.to_string_lossy());
    assert_eq!(planned.len(), 1);
    assert_eq!(planned[0].before.id, "2");
    assert_eq!(std::fs::read(&same).unwrap(), b"same");
    assert!(!source_dir.join("note (1).txt").exists());
}

#[test]
fn moving_only_items_already_in_the_folder_plans_no_provider_write() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let source = root.join("note.txt");
    std::fs::write(&source, b"same").unwrap();
    let (planned, unchanged, failed) = plan(
        DataType::Doc,
        Action::Move,
        &["1".into()],
        false,
        Some(&root),
        vec![row("1", &source, false, Some(&root))],
    )
    .unwrap();
    assert!(planned.is_empty());
    assert!(failed.is_empty());
    assert_eq!(unchanged.len(), 1);
    assert_eq!(std::fs::read(&source).unwrap(), b"same");
}

#[test]
fn trashed_items_in_the_destination_folder_are_still_rejected() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let root = directory.path().canonicalize().unwrap();
    let source = root.join("note.txt");
    std::fs::write(&source, b"same").unwrap();
    let (planned, unchanged, failed) = plan(
        DataType::Doc,
        Action::Move,
        &["1".into()],
        false,
        Some(&root),
        vec![row("1", &source, true, Some(&root))],
    )
    .unwrap();
    assert!(planned.is_empty());
    assert!(unchanged.is_empty());
    assert_eq!(failed, vec!["1"]);
}

#[tokio::test]
async fn provider_move_keeps_the_original_row_and_checks_both_paths() {
    check_move_index("1", false).await;
}

#[tokio::test]
async fn provider_move_accepts_a_new_media_id_but_rejects_a_stale_source_row() {
    check_move_index("2", false).await;
    check_move_index("2", true).await;
}

async fn check_move_index(target_id: &str, stale: bool) {
    use std::sync::Arc;
    let dir = plain_libs::temporary::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let source = root.join("camera.jpg");
    let target = root.join("Pictures");
    let moved = target.join("camera.jpg");
    std::fs::write(&source, b"camera image").unwrap();
    for name in ["data", "cache"] {
        std::fs::create_dir(root.join(name)).unwrap();
    }
    let host = Arc::new(
        Host::with_startup_config(crate::infrastructure::host::startup::StartupConfig {
            system_media_catalog: true,
            system_media_trash: true,
            ..crate::infrastructure::platform::startup::config()
        })
        .unwrap(),
    );
    let platform = super::super::platform::FilePlatform::new(
        host.clone(),
        Arc::new(crate::infrastructure::db::Db::open(&root.join("data/plain.db")).unwrap()),
        root.join("data"),
        root.join("cache"),
        #[cfg(not(feature = "runtime-media"))]
        tokio::sync::broadcast::channel(8).0,
        #[cfg(feature = "runtime-media")]
        Arc::new(super::super::media_scans::MediaScans::new(
            tokio::sync::broadcast::channel(8).0,
            root.join("cache"),
        )),
    );
    let (generation, mut requests) = host.connect();
    let worker = async {
        let mut calls = Vec::new();
        while let Some(request) = requests.recv().await {
            let method = request["method"].as_str().unwrap();
            calls.push(method.to_owned());
            let result = match method {
                "mediaProviderRows" => {
                    json!([{"id":"1","path":source,"trashed":false,"mimeType":"image/jpeg","volumeRoot":root}])
                }
                "mediaProviderWrite" if target_id == "1" => {
                    let write = &request["params"]["writes"][0];
                    assert_eq!(write["relativePath"], "Pictures/");
                    assert_eq!(write["displayName"], "camera.jpg");
                    std::fs::rename(&source, &moved).unwrap();
                    json!([{"id":"1","count":1,"row":{"id":"1","path":moved,"trashed":false,"mimeType":"image/jpeg","volumeRoot":null}}])
                }
                "mediaProviderWrite" => json!([{"id":"1","count":0,"row":null}]),
                "fileTaskScan" => {
                    assert!(!source.exists());
                    assert_eq!(std::fs::read(&moved).unwrap(), b"camera image");
                    assert_eq!(request["params"]["paths"], json!([moved, source]));
                    json!(true)
                }
                "fileTaskMediaSnapshot" => {
                    assert_eq!(request["params"]["paths"], json!([moved, source]));
                    let mut rows = vec![
                        json!({"id":target_id,"path":moved,"providerType":1,"mimeType":"image/jpeg"}),
                    ];
                    if stale {
                        rows.push(json!({"id":"1","path":source,"providerType":1,"mimeType":"image/jpeg"}));
                    }
                    json!(rows)
                }
                _ => panic!("unexpected call {method}"),
            };
            host.reply(generation, json!({"id":request["id"],"result":result}))
                .unwrap();
            if method == "fileTaskMediaSnapshot" {
                break;
            }
        }
        calls
    };
    let ids = ["1".into()];
    let (outcome, calls) = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        tokio::join!(
            run(
                &host,
                &platform,
                DataType::Image,
                Action::Move,
                &ids,
                false,
                target.to_str().unwrap(),
                None
            ),
            worker
        )
    })
    .await
    .unwrap();
    let outcome = outcome.unwrap();
    assert!(
        !source.exists(),
        "source still exists after the provider changed its index"
    );
    assert_eq!(std::fs::read(&moved).unwrap(), b"camera image");
    assert_eq!(
        calls,
        ["mediaProviderRows", "mediaProviderWrite", "fileTaskScan", "fileTaskMediaSnapshot"]
    );
    if stale {
        assert_eq!(outcome.failed_ids, ids);
        assert!(outcome.successful.is_empty());
    } else {
        assert!(outcome.failed_ids.is_empty());
        assert_eq!(outcome.successful[0].id, "1");
        assert_eq!(outcome.successful[0].destination_id.as_deref(), Some(target_id));
        assert_eq!(
            outcome.successful[0].destination_path,
            moved.to_str().unwrap()
        );
    }
}
