use super::*;

#[test]
fn moved_path_matches_catalog_paths_against_a_verbatim_windows_root() {
    let source = r"\\?\D:\Photos\Before";
    let destination = r"\\?\D:\Photos\After";
    let moved = moved_path("D:/Photos/Before/Sub/image.png", source, destination).unwrap();

    assert_eq!(index_text(&moved), "D:/Photos/After/Sub/image.png");
    assert_eq!(
        moved_path("D:/Photos/Before", source, destination).unwrap(),
        destination
    );
    assert!(moved_path("D:/Photos/Before-other/image.png", source, destination).is_err());
}

#[test]
fn identity_receipts_reject_empty_ids_duplicate_paths_foreign_paths_and_non_media_types() {
    let paths = vec!["/media/image.png".to_owned()];
    let row = Identity {
        media_type: 3,
        file_id: "42".into(),
        path: paths[0].clone(),
    };
    validate(&[row.clone()], &paths).unwrap();
    for rows in [
        vec![Identity {
            file_id: String::new(),
            ..row.clone()
        }],
        vec![row.clone(), row.clone()],
        vec![Identity {
            path: "/media/foreign.png".into(),
            ..row.clone()
        }],
        vec![Identity {
            media_type: 6,
            ..row.clone()
        }],
    ] {
        assert!(validate(&rows, &paths).is_err());
    }
}

#[tokio::test]
async fn indexed_identities_keep_the_requested_native_paths_for_file_operations() {
    let fixture = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(fixture.path()).unwrap();
    let state = core.runtime_state();
    let records =
        "INSERT INTO volumes(id,identity,path,is_available) VALUES('drive','drive','D:/',1);
        INSERT INTO files(id,volume_id,path,file_name,kind,updated_at) VALUES
            ('doc','drive','docs/a.txt','a.txt','DOC','t'),
            ('pic','drive','docs/b.jpg','b.jpg','IMAGE','t');";
    state
        .db
        .with_conn(|conn| conn.execute_batch(records))
        .unwrap();
    for (id, path) in [
        ("doc", r"\\?\D:\docs\a.txt"),
        ("pic", r"D:\docs\b.jpg"),
        ("doc", "D:/docs/a.txt"),
    ] {
        let items = identities(&state.file_platform, &[path.into()])
            .await
            .unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].file_id, id);
        assert_eq!(items[0].path, path);
    }
    let paths = [
        r"\\?\D:\docs\a.txt".to_owned(),
        r"D:\docs\b.jpg".to_owned(),
        r"D:\docs\missing.txt".to_owned(),
    ];
    let mut batch = identities(&state.file_platform, &paths).await.unwrap();
    batch.sort_by(|a, b| a.file_id.cmp(&b.file_id));
    assert_eq!(batch.len(), 2);
    assert_eq!(batch[0].path, paths[0]);
    assert_eq!(batch[1].path, paths[1]);
    core.stop_core().await;
}
