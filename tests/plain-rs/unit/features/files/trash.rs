use super::*;
use plain_libs::chrono::TimeZone;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

fn store(directory: &Path) -> Trash {
    Trash::new(Arc::new(Db::open(&directory.join("plain.db")).unwrap()))
}

#[test]
fn bucket_path_layout() {
    let relative = compute_bucket_rel_path(
        "file",
        "12",
        "hello world.mp4",
        Utc.with_ymd_and_hms(2026, 3, 15, 0, 0, 0).unwrap(),
    );
    assert!(relative.starts_with("data/2026/03/f_12_"));
}

#[test]
fn catalog_trash_cursor_preserves_siblings_around_the_skipped_subtree() {
    let trash = Trash::new(Arc::new(Db::open(Path::new(":memory:")).unwrap()));
    trash.db.with_conn(|conn| conn.execute_batch(
        "INSERT INTO volumes(id,identity,path,is_available) VALUES('fixture','fixture','/fixture',1);
         INSERT INTO files(id,volume_id,path,file_name,kind,updated_at,trashed_at,original_path,missing)
         VALUES
            ('parent','fixture','.plain-trash/data/2026/12/dir','dir','DIRECTORY','now','now','dir',0),
            ('duplicate','fixture','.plain-trash/data/2026/12/dir','dir','DIRECTORY','now','now','dir',1),
            ('before','fixture','.plain-trash/data/2026/12/dir-extra','before','FILE','now','now','before',0),
            ('child','fixture','.plain-trash/data/2026/12/dir/sub/file','file','FILE','now','now','dir/sub/file',0),
            ('boundary','fixture','.plain-trash/data/2026/12/dir0','boundary','FILE','now','now','boundary',0);"
    )).unwrap();
    let ids: Vec<_> = trash.catalog_trash_rows().unwrap().into_iter().map(|row| row.id).collect();
    assert_eq!(ids, ["parent", "before", "boundary"]);
}

#[tokio::test]
async fn unicode_trash_search_preserves_case_folding_before_paging() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let trash = store(directory.path());
    let paths = [
        directory.path().join("Ωmega.txt"),
        directory.path().join("other.txt"),
    ];
    for path in &paths {
        std::fs::write(path, b"data").unwrap();
    }
    trash
        .trash_paths(
            paths
                .iter()
                .map(|path| path.to_str().unwrap().into())
                .collect(),
        )
        .await
        .unwrap();
    let found = trash.list_with(Vec::new(), 0, 1, "ωMEGA").unwrap();
    assert_eq!(found.len(), 1);
    assert!(found[0].original_path.ends_with("Ωmega.txt"));
    assert_eq!(trash.trash_count("  ωMEGA  ").unwrap(), 1);
    assert_eq!(trash.trash_count("missing-name").unwrap(), 0);
    assert_eq!(trash.trash_count(" ").unwrap(), 2);
    assert_eq!(trash.trash_count("%").unwrap(), 0);
    assert!(
        trash
            .list_with(Vec::new(), 1, 1, "ωMEGA")
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn trash_and_restore_preserve_file_identity_favorite_and_text_store() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let trash = store(directory.path());
    let path = directory.path().join("report.txt");
    std::fs::write(&path, b"restore").unwrap();
    let first = trash
        .db
        .record_file_paths(&[path.to_str().unwrap().into()], None)
        .unwrap()
        .remove(0);
    trash
        .db
        .with_conn(|conn| conn.execute("UPDATE files SET favorited=1 WHERE id=?1", [&first.id]))
        .unwrap();
    let moved = trash
        .trash_paths(vec![path.to_str().unwrap().into()])
        .await
        .unwrap()
        .remove(0);
    assert!(!path.exists());
    assert_eq!(trash.trash_count("").unwrap(), 1);
    let row = trash.load_item(&first.id.to_string()).unwrap().unwrap();
    assert_eq!(
        Path::new(&row.original_path).parent().unwrap(),
        directory.path().canonicalize().unwrap()
    );
    assert_eq!(
        Path::new(&row.original_path).file_name().unwrap(),
        "report.txt"
    );
    assert_eq!(Trash::physical_path(&row), Path::new(&moved));
    assert!(trash.db.file(&first.id).unwrap().unwrap().favorited);
    std::fs::write(&path, b"existing").unwrap();
    let restored = trash
        .restore_paths(vec![first.id.to_string()])
        .await
        .unwrap()
        .remove(0);
    assert!(restored.ends_with("report (1).txt"));
    assert_eq!(std::fs::read(&restored).unwrap(), b"restore");
    assert_eq!(std::fs::read(&path).unwrap(), b"existing");
    assert_eq!(trash.trash_count("").unwrap(), 0);
    let row = trash.db.file(&first.id).unwrap().unwrap();
    assert!(row.favorited);
    assert!(row.trashed_at.is_none() && row.original_path.is_none());
    assert_eq!(trash.db.key_values().iter().count(), 0);
}

#[tokio::test]
async fn permanent_deletion_waits_for_filesystem_success() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let trash = store(directory.path());
    let path = directory.path().join("report.txt");
    std::fs::write(&path, b"deleted").unwrap();
    let moved = trash
        .trash_paths(vec![path.to_str().unwrap().into()])
        .await
        .unwrap()
        .remove(0);
    let row = trash
        .list_with(Vec::new(), 0, 10, "report")
        .unwrap()
        .remove(0);
    let id = &row.id;
    let info = Path::new(&row.disk)
        .join(".plain-trash/info")
        .join(format!("{id}.json"));
    assert!(info.is_file());
    let parent = Path::new(&moved).parent().unwrap();
    let saved = parent.with_extension("saved");
    std::fs::rename(parent, &saved).unwrap();
    std::fs::write(parent, b"blocked").unwrap();
    assert!(trash.delete_trash_by_path(&row.id).await.is_err());
    assert!(trash.db.file(id).unwrap().unwrap().trashed_at.is_some());
    assert!(info.is_file());
    std::fs::remove_file(parent).unwrap();
    std::fs::rename(&saved, parent).unwrap();
    trash.delete_trash_by_path(&row.id).await.unwrap();
    assert!(!Path::new(&moved).exists());
    assert!(!info.exists());
    assert!(trash.db.file(id).unwrap().is_none());
}

#[tokio::test]
async fn trash_lists_only_the_directory_root_and_restores_descendant_ids() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let trash = store(directory.path());
    let root = directory.path().join("folder");
    std::fs::create_dir(&root).unwrap();
    let child = root.join("child.txt");
    std::fs::write(&child, b"child").unwrap();
    let original = trash
        .db
        .record_file_paths(
            &[
                root.to_str().unwrap().into(),
                child.to_str().unwrap().into(),
            ],
            None,
        )
        .unwrap();
    let moved = trash
        .trash_paths(vec![root.to_str().unwrap().into()])
        .await
        .unwrap()
        .remove(0);
    assert_eq!(trash.trash_count("").unwrap(), 1);
    assert_eq!(trash.trash_count("child.txt").unwrap(), 0);
    let trashed = trash.db.file(&original[1].id).unwrap().unwrap();
    assert!(trashed.trashed_at.is_some());
    assert!(trashed.path.ends_with("child.txt"));
    use plain_libs::rusqlite::hooks::{AuthAction, AuthContext, Authorization};
    let (writes, observed) = std::sync::mpsc::channel();
    trash.db.with_conn(|conn| {
        conn.authorizer(Some(move |context: AuthContext<'_>| {
            match context.action {
                AuthAction::Update { table_name: "files", column_name: "path" | "missing" }
                | AuthAction::Update { table_name: "image_embeddings", column_name: "path" }
                | AuthAction::Insert { table_name: "tag_relations" }
                | AuthAction::Delete { table_name: "tag_relations" } => writes.send(()).unwrap(),
                _ => {}
            }
            Authorization::Allow
        }))
    }).unwrap();
    trash.restore_paths(vec![moved]).await.unwrap();
    assert_eq!(observed.try_iter().count(), 1);
    assert_eq!(std::fs::read(child).unwrap(), b"child");
    assert_eq!(
        trash.db.file(&original[1].id).unwrap().unwrap().path,
        original[1].path
    );
}

#[test]
fn inaccessible_volume_trash_uses_the_selected_files_parent_without_changing_filesystems() {
    for kind in [
        std::io::ErrorKind::PermissionDenied,
        std::io::ErrorKind::ReadOnlyFilesystem,
        std::io::ErrorKind::NotFound,
    ] {
        let mut attempted = Vec::new();
        let selected = writable_disk(Path::new("/volume/owned/report.txt"), "/volume", |path| {
            attempted.push(path.to_owned());
            if path == "/volume" {
                Err(std::io::Error::from(kind))
            } else {
                Ok(())
            }
        })
        .unwrap();
        assert_eq!(attempted, ["/volume", "/volume/owned"]);
        assert_eq!(selected, "/volume/owned");
        assert_eq!(
            abs_trash_path(&selected, "data/file"),
            Path::new("/volume/owned/.plain-trash/data/file")
        );
    }
}

#[test]
fn volume_trash_failures_other_than_access_do_not_silently_select_another_root() {
    let mut calls = 0;
    let result = writable_disk(Path::new("/volume/owned/report.txt"), "/volume", |_| {
        calls += 1;
        Err(std::io::Error::from(std::io::ErrorKind::StorageFull))
    });
    assert!(result.is_err());
    assert_eq!(calls, 1);
}

#[cfg(unix)]
#[test]
fn a_symlink_cannot_replace_an_owned_trash_root() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let other = directory.path().join("other");
    std::fs::create_dir(&other).unwrap();
    std::os::unix::fs::symlink(&other, directory.path().join(".plain-trash")).unwrap();
    assert_eq!(
        prepare_trash_parent(directory.path().to_str().unwrap(), "data/file")
            .unwrap_err()
            .kind(),
        std::io::ErrorKind::InvalidInput
    );
    assert!(!other.join("data").exists());
}

#[cfg(unix)]
#[test]
fn nested_trash_symlinks_are_rejected_before_creating_any_outside_directories() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let root = directory.path().join(".plain-trash");
    let outside = directory.path().join("outside");
    std::fs::create_dir(&root).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::create_dir(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("data")).unwrap();
    let error =
        prepare_trash_parent(directory.path().to_str().unwrap(), "data/2026/01/file").unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    assert!(!outside.join("2026").exists());
}

#[cfg(unix)]
#[test]
fn a_shared_trash_root_on_a_posix_volume_is_rejected() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let root = directory.path().join(".plain-trash");
    std::fs::create_dir(&root).unwrap();
    std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o770)).unwrap();
    let error = prepare_trash_parent(directory.path().to_str().unwrap(), "data/file").unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::InvalidInput);
    assert!(!root.join("data").exists());
}

#[tokio::test]
async fn per_item_metadata_round_trips_with_the_file() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let trash = store(directory.path());
    let file = directory.path().join("report.txt");
    std::fs::write(&file, b"report").unwrap();
    let moved = trash
        .trash_paths(vec![file.to_string_lossy().into()])
        .await
        .unwrap()
        .remove(0);
    let item = trash.list_with(Vec::new(), 0, 1, "").unwrap().remove(0);
    let root = Path::new(&item.disk).join(".plain-trash");
    let info = root.join("info").join(format!("{}.json", item.id));
    let json: plain_libs::serde_json::Value =
        plain_libs::serde_json::from_slice(&std::fs::read(&info).unwrap()).unwrap();
    let location = plain_libs::platform::volumes::locate(&file).unwrap();
    let original = crate::infrastructure::db::files::relative_path(
        location.path.strip_prefix(&location.volume.path).unwrap(),
    )
    .unwrap();
    assert_eq!(json["originalPath"], original);
    assert_eq!(
        json["trashPath"],
        Path::new(&moved)
            .strip_prefix(root)
            .unwrap()
            .to_str()
            .unwrap()
    );
    assert!(DateTime::parse_from_rfc3339(json["trashedAt"].as_str().unwrap()).is_ok());
    assert_eq!(json.as_object().unwrap().len(), 3);
    trash.restore_paths(vec![item.id]).await.unwrap();
    assert_eq!(std::fs::read(file).unwrap(), b"report");
    assert!(!info.exists());
}

#[tokio::test]
async fn the_sidecar_is_authoritative_and_the_payload_can_rebuild_a_missing_index() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let trash = store(directory.path());
    let file = directory.path().join("original.txt");
    std::fs::write(&file, b"original bytes").unwrap();
    let moved = trash
        .trash_paths(vec![file.to_string_lossy().into()])
        .await
        .unwrap()
        .remove(0);
    let item = trash.list_with(Vec::new(), 0, 1, "").unwrap().remove(0);
    trash
        .db
        .with_conn(|conn| {
            conn.execute(
                "UPDATE files SET original_path='wrong.txt' WHERE id=?1",
                [&item.id],
            )
        })
        .unwrap();
    let restored = trash
        .restore_paths(vec![item.id.clone()])
        .await
        .unwrap()
        .remove(0);
    assert_eq!(Path::new(&restored).file_name().unwrap(), "original.txt");
    let moved_again = trash.trash_paths(vec![restored]).await.unwrap().remove(0);
    assert_eq!(
        parse_trash_id_from_path(Path::new(&moved)),
        Some(item.id.clone())
    );
    let fresh = Trash::new(Arc::new(
        Db::open(&directory.path().join("fresh.db")).unwrap(),
    ));
    let restored = fresh
        .restore_paths(vec![moved_again])
        .await
        .unwrap()
        .remove(0);
    assert_eq!(std::fs::read(restored).unwrap(), b"original bytes");
    let rebuilt = fresh.db.file(&item.id).unwrap().unwrap();
    assert!(rebuilt.original_path.is_none() && rebuilt.trashed_at.is_none());
}

#[tokio::test]
async fn invalid_or_missing_sidecars_never_move_the_payload() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let trash = store(directory.path());
    let file = directory.path().join("report.txt");
    std::fs::write(&file, b"keep").unwrap();
    let moved = trash
        .trash_paths(vec![file.to_string_lossy().into()])
        .await
        .unwrap()
        .remove(0);
    let item = trash.list_with(Vec::new(), 0, 1, "").unwrap().remove(0);
    let info = Path::new(&item.disk)
        .join(".plain-trash/info")
        .join(format!("{}.json", item.id));
    let mut json: plain_libs::serde_json::Value =
        plain_libs::serde_json::from_slice(&std::fs::read(&info).unwrap()).unwrap();
    json["originalPath"] = plain_libs::serde_json::Value::String("../elsewhere.txt".into());
    std::fs::write(&info, json.to_string()).unwrap();
    assert!(trash.restore_paths(vec![item.id.clone()]).await.is_err());
    std::fs::remove_file(&info).unwrap();
    assert!(trash.restore_paths(vec![item.id]).await.is_err());
    assert!(!file.exists());
    assert_eq!(std::fs::read(moved).unwrap(), b"keep");
}

#[tokio::test]
async fn directory_trash_rewrites_catalog_paths_without_resampling_file_identity() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let source = directory.path().join("Album Ω");
    let nested = source.join("nested");
    std::fs::create_dir_all(&nested).unwrap();
    let child = nested.join("cover.jpg");
    let sibling = directory.path().join("Album Ω-extra");
    for path in [&child, &sibling] {
        std::fs::write(path, b"test").unwrap();
    }
    let paths = [&source, &nested, &child, &sibling].map(|path| path.to_str().unwrap().to_owned());
    let trash = store(directory.path());
    let rows = trash.db.record_file_paths(&paths, None).unwrap();
    let photo = &rows[2];
    let old_child = child.canonicalize().unwrap().to_str().unwrap().to_owned();
    trash.db.with_conn(|conn| {
        conn.execute("UPDATE files SET favorited=1 WHERE id=?1", [&photo.id])?;
        conn.execute("INSERT INTO tags (id,name,type,created_at,updated_at) VALUES('tag','Fixture',?1,'2026','2026')",
            [crate::features::enums::DataType::File])?;
        conn.execute("INSERT INTO tag_relations VALUES('tag',?1,'2026')", [&old_child])?;
        conn.execute("INSERT INTO image_embeddings VALUES(?1,?2,X'01')", [&photo.id, &old_child])?;
        conn.execute_batch("CREATE TRIGGER no_identity_resampling BEFORE UPDATE OF file_identity ON files
            WHEN NEW.trashed_at IS NOT NULL OR OLD.trashed_at IS NOT NULL BEGIN SELECT RAISE(ABORT,'must preserve same-volume identity'); END;")
    }).unwrap();

    let moved = trash.trash_paths(vec![paths[0].clone()]).await.unwrap().remove(0);
    let new_child = Path::new(&moved).join("nested/cover.jpg");
    assert!(new_child.is_file());
    assert!(!source.exists());
    for row in &rows[..3] {
        let after = trash.db.file(&row.id).unwrap().unwrap();
        assert_eq!(after.original_path.as_deref(), Some(row.path.as_str()));
        assert_eq!(after.file_identity, row.file_identity);
        assert!(!after.missing);
    }
    assert_eq!(trash.db.file(&rows[3].id).unwrap().unwrap().path, rows[3].path);
    assert!(trash.db.file(&photo.id).unwrap().unwrap().favorited);
    trash.db.with_conn(|conn| {
        let tag: String = conn.query_row("SELECT target_key FROM tag_relations WHERE tag_id='tag'", [], |row| row.get(0))?;
        let embedded: String = conn.query_row("SELECT path FROM image_embeddings WHERE file_id=?1", [&photo.id], |row| row.get(0))?;
        assert_eq!(Path::new(&tag), new_child);
        assert_eq!(Path::new(&embedded), new_child);
        Ok::<_, plain_libs::rusqlite::Error>(())
    }).unwrap();
    assert_eq!(trash.trash_count("").unwrap(), 1);
    std::fs::create_dir(&source).unwrap();
    let restored = trash.restore_paths(vec![moved]).await.unwrap().remove(0);
    let restored = Path::new(&restored);
    assert_eq!(restored.file_name().unwrap(), "Album Ω (1)");
    let restored_child = restored.join("nested/cover.jpg");
    assert!(restored_child.is_file());
    let relative = Path::new(&rows[0].path).with_file_name(restored.file_name().unwrap());
    for (row, path) in rows.iter().zip([
        relative.clone(),
        relative.join("nested"),
        relative.join("nested/cover.jpg"),
        PathBuf::from(&rows[3].path),
    ]) {
        let after = trash.db.file(&row.id).unwrap().unwrap();
        assert_eq!(Path::new(&after.path), path);
        assert_eq!(after.file_name, path.file_name().unwrap().to_str().unwrap());
        assert_eq!(after.file_identity, row.file_identity);
        assert!(after.original_path.is_none());
        assert!(after.trashed_at.is_none());
        assert!(!after.missing);
    }
    assert_eq!(trash.trash_count("").unwrap(), 0);
    assert!(trash.db.file(&photo.id).unwrap().unwrap().favorited);
    trash.db.with_conn(|conn| {
        let tag: String = conn.query_row("SELECT target_key FROM tag_relations WHERE tag_id='tag'", [], |row| row.get(0))?;
        let embedded: String = conn.query_row("SELECT path FROM image_embeddings WHERE file_id=?1", [&photo.id], |row| row.get(0))?;
        assert_eq!(Path::new(&tag), restored_child);
        assert_eq!(Path::new(&embedded), restored_child);
        Ok::<_, plain_libs::rusqlite::Error>(())
    }).unwrap();
}

#[tokio::test]
#[ignore = "local synthetic directory trash benchmark"]
async fn benchmark_directory_trash_catalog() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let source = directory.path().join("tree");
    std::fs::create_dir(&source).unwrap();
    let mut paths = Vec::new();
    for group in 0..300 {
        let branch = source.join(format!("group-{group}"));
        std::fs::create_dir(&branch).unwrap();
        paths.push(branch.to_str().unwrap().to_owned());
        for i in 0..100 {
            let child = branch.join(format!("item-{i}.txt"));
            std::fs::write(&child, []).unwrap();
            paths.push(child.to_str().unwrap().to_owned());
        }
    }
    let trash = store(directory.path());
    trash.db.record_file_paths(&paths, None).unwrap();
    let started = std::time::Instant::now();
    trash.trash_paths(vec![source.to_str().unwrap().to_owned()]).await.unwrap();
    let duration = started.elapsed();
    assert_eq!(trash.trash_count("").unwrap(), 1);
    assert_eq!(trash.db.with_conn(|conn| conn.query_row(
        "SELECT count(*) FROM files WHERE trashed_at IS NOT NULL", [], |row| row.get::<_, i64>(0),
    )).unwrap(), paths.len() as i64 + 1);
    eprintln!("directory_trash entries={} elapsed_ms={}", paths.len(), duration.as_millis());
}
