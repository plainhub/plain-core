use super::*;
#[test]
fn deleted_receipts_cascade_atomically_and_preserve_failed_and_foreign_records() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    db.with_conn(|c|c.execute_batch("INSERT INTO tags VALUES('video','video','VIDEO','t','t'),('foreign','foreign','NOTE','t','t'),('file','file','FILE','t','t'),('failed','failed','FILE','t','t'),('sibling','sibling','FILE','t','t'); INSERT INTO tag_relations(tag_id,target_key,created_at) VALUES('video','old','first'),('foreign','old','first'),('file','/root/deleted','first'),('failed','/root/failed','first'),('sibling','/root_sibling/file','first'); INSERT INTO media_play_history(media_type,file_id,position_ms,played_at,play_count) VALUES('VIDEO','old',4000000001,'first',0),('VIDEO','keep',4000000002,'first',0); INSERT INTO platform_audio_media(file_id,path,title,artist,duration_ms) VALUES('test:/root/deleted','/root/deleted','gone','',1),('test:/root/failed','/root/failed','keep','',1),('test:/root_sibling/file','/root_sibling/file','keep','',1); INSERT INTO audio_queue_items(file_id,sort_order) VALUES('test:/root/deleted',0),('test:/root/failed',1),('test:/root_sibling/file',2);")).unwrap();
    db.with_conn(|c|c.execute_batch("INSERT INTO image_embeddings(file_id,path,embedding) VALUES('private','/root/deleted',x'3f800000'),('pending','/root/failed',x'3f800000'),('sibling','/root_sibling/file',x'3f800000');")).unwrap();
    cleanup(
        &db,
        &[Item {
            media_type: 2,
            id: "old".into(),
            path: "/root/deleted".into(),
        }],
        &["/root/deleted".into()],
        &[],
    )
    .unwrap();
    db.with_conn(|c| {
        assert_eq!(
            c.query_row("SELECT count(*) FROM media_play_history", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM tag_relations", [], |r| r
                .get::<_, i64>(0))?,
            3
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM image_embeddings", [], |r| r
                .get::<_, i64>(0))?,
            2
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM audio_queue_items", [], |r| r
                .get::<_, i64>(0))?,
            2
        );
        Ok::<_, plain_libs::rusqlite::Error>(())
    })
    .unwrap();
    cleanup(&db, &[], &["/root".into()], &["/root".into()]).unwrap();
    assert_eq!(
        db.with_conn(
            |c| c.query_row("SELECT count(*) FROM image_embeddings", [], |r| r
                .get::<_, i64>(0))
        )
        .unwrap(),
        1
    );
    db.with_conn(|c| {
        assert_eq!(
            c.query_row("SELECT count(*) FROM audio_queue_items", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM tag_relations", [], |r| r
                .get::<_, i64>(0))?,
            2
        );
        Ok::<_, plain_libs::rusqlite::Error>(())
    })
    .unwrap();
}

fn catalog_file(data_type: DataType, path: &str) -> crate::infrastructure::db::MediaFileMetadata {
    crate::infrastructure::db::MediaFileMetadata {
        album: String::new(),
        album_artist: String::new(),

        data_type,
        path: path.into(),
        title: "Title".into(),
        artist: String::new(),
        bucket_id: std::path::Path::new(path)
            .parent()
            .unwrap()
            .to_string_lossy()
            .into_owned(),
        size_bytes: 10,
        duration_ms: 0,
        width: 0,
        height: 0,
        rotation: 0,
        taken_at: None,
        created_at: "2026-10-13T00:00:00.000Z".into(),
        updated_at: "2026-10-13T00:00:00.000Z".into(),
    }
}

#[test]
fn deletion_uses_current_catalog_identities_and_preserves_partial_failures_and_foreign_types() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let root = plain_libs::platform::volumes::locate(dir.path())
        .unwrap()
        .path;
    let path = |relative: &str| format!("{}/{relative}", root.display());
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let created = db
        .record_media_files(&[
            catalog_file(DataType::Video, &path("root/deleted.mp4")),
            catalog_file(DataType::Image, &path("root/failed.jpg")),
            catalog_file(DataType::Image, &path("root_sibling/keep.jpg")),
        ])
        .unwrap();
    let video = &created[0].id;
    db.with_conn(|c| -> plain_libs::rusqlite::Result<()> {
        c.execute_batch("INSERT INTO tags VALUES('media','media','VIDEO','t','t'),('foreign','foreign','NOTE','t','t')")?;
        c.execute("INSERT INTO tag_relations(tag_id,target_key,created_at) VALUES('media',?1,'first'),('foreign',?1,'first')",[video])?;
        c.execute("INSERT INTO media_play_history(media_type,file_id,position_ms,played_at,play_count) VALUES('VIDEO',?1,123,'first',0)",[video])?;
        Ok(())
    }).unwrap();
    cleanup(&db, &[], &[path("root/deleted.mp4")], &[]).unwrap();
    assert!(
        db.media_file_by_path(DataType::Video, &path("root/deleted.mp4"))
            .unwrap()
            .is_none()
    );
    assert!(
        db.media_file_by_path(DataType::Image, &path("root/failed.jpg"))
            .unwrap()
            .is_some()
    );
    assert!(
        db.media_file_by_path(DataType::Image, &path("root_sibling/keep.jpg"))
            .unwrap()
            .is_some()
    );
    db.with_conn(|c| -> plain_libs::rusqlite::Result<()> {
        assert_eq!(
            c.query_row(
                "SELECT count(*) FROM tag_relations JOIN tags ON tags.id=tag_id WHERE target_key=?1 AND type='VIDEO'",
                [video],
                |r| r.get::<_, i64>(0)
            )?,
            0
        );
        assert_eq!(
            c.query_row(
                "SELECT count(*) FROM tag_relations JOIN tags ON tags.id=tag_id WHERE target_key=?1 AND type='NOTE'",
                [video],
                |r| r.get::<_, i64>(0)
            )?,
            1
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM media_play_history", [], |r| r
                .get::<_, i64>(0))?,
            0
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn confirmed_directory_removal_cleans_descendants_using_literal_boundaries() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let root = plain_libs::platform::volumes::locate(dir.path())
        .unwrap()
        .path;
    let path = |relative: &str| format!("{}/{relative}", root.display());
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    db.record_media_files(&[
        catalog_file(DataType::Image, &path("root_%/child.jpg")),
        catalog_file(DataType::Image, &path("root_%/nested/child.jpg")),
        catalog_file(DataType::Image, &path("root_%_sibling/keep.jpg")),
        catalog_file(DataType::Image, &path("rootAB/keep.jpg")),
    ])
    .unwrap();
    cleanup(&db, &[], &[path("root_%")], &[path("root_%")]).unwrap();
    assert_eq!(db.media_file_count(DataType::Image).unwrap(), 2);
    assert!(
        db.media_file_by_path(DataType::Image, &path("root_%/child.jpg"))
            .unwrap()
            .is_none()
    );
    assert!(
        db.media_file_by_path(DataType::Image, &path("root_%_sibling/keep.jpg"))
            .unwrap()
            .is_some()
    );
    assert!(
        db.media_file_by_path(DataType::Image, &path("rootAB/keep.jpg"))
            .unwrap()
            .is_some()
    );
}

#[test]
fn catalog_deletion_failure_rolls_back_all_associated_state_cleanup() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let root = plain_libs::platform::volumes::locate(dir.path())
        .unwrap()
        .path;
    let path = |relative: &str| format!("{}/{relative}", root.display());
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let created = db
        .record_media_files(&[catalog_file(DataType::Video, &path("root/deleted.mp4"))])
        .unwrap()
        .remove(0);
    db.with_conn(|c| -> plain_libs::rusqlite::Result<()> {
        c.execute_batch("INSERT INTO tags VALUES('media','media','VIDEO','t','t')")?;
        c.execute("INSERT INTO tag_relations(tag_id,target_key,created_at) VALUES('media',?1,'first')",[&created.id])?;
        c.execute("INSERT INTO media_play_history(media_type,file_id,position_ms,played_at,play_count) VALUES('VIDEO',?1,123,'first',0)",[&created.id])?;
        c.execute_batch("CREATE TRIGGER reject_catalog_delete BEFORE DELETE ON files BEGIN SELECT RAISE(ABORT,'catalog delete rejected'); END;")?;
        Ok(())
    }).unwrap();
    assert!(cleanup(&db, &[], &[created.path.clone()], &[]).is_err());
    assert_eq!(db.media_file_count(DataType::Video).unwrap(), 1);
    db.with_conn(|c| -> plain_libs::rusqlite::Result<()> {
        assert_eq!(
            c.query_row("SELECT count(*) FROM tag_relations", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM media_play_history", [], |r| r
                .get::<_, i64>(0))?,
            1
        );
        Ok(())
    })
    .unwrap();
}

#[test]
fn missing_paths_keep_user_state_until_confirmed_permanent_deletion() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let root = plain_libs::platform::volumes::locate(dir.path())
        .unwrap()
        .path;
    let path = |relative: &str| format!("{}/{relative}", root.display());
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    db.record_media_files(&[
        catalog_file(DataType::Video, &path("root/gone.mp4")),
        catalog_file(DataType::Video, &path("root/kept.mp4")),
    ])
    .unwrap();
    let gone = db
        .media_file_by_path(DataType::Video, &path("root/gone.mp4"))
        .unwrap()
        .unwrap();
    db.with_conn(|c| -> plain_libs::rusqlite::Result<()> {
        c.execute_batch("INSERT INTO tags VALUES('media','media','VIDEO','t','t')")?;
        c.execute(
            "INSERT INTO tag_relations(tag_id,target_key,created_at) VALUES('media',?1,'first')",
            [&gone.id],
        )?;
        c.execute(
            "INSERT INTO media_play_history(media_type,file_id,position_ms,played_at,play_count) VALUES('VIDEO',?1,123,'first',0)",
            [&gone.id],
        )?;
        c.execute(
            "INSERT INTO image_embeddings(file_id,path,embedding) VALUES(?1,?2,x'3f800000')",
            params![&gone.id, &gone.path],
        )?;
        Ok(())
    })
    .unwrap();

    assert_eq!(db.forget_media_file(&path("root/gone.mp4")).unwrap(), 1);
    assert!(
        db.media_file_by_path(DataType::Video, &path("root/gone.mp4"))
            .unwrap()
            .is_none()
    );
    assert!(
        db.media_file_by_path(DataType::Video, &path("root/kept.mp4"))
            .unwrap()
            .is_some(),
        "forgetting one path must not touch a sibling"
    );
    db.with_conn(|c| -> plain_libs::rusqlite::Result<()> {
        let tags: i64 = c.query_row(
            "SELECT COUNT(*) FROM tag_relations WHERE target_key=?1",
            [&gone.id],
            |row| row.get(0),
        )?;
        let progress: i64 = c.query_row(
            "SELECT COUNT(*) FROM media_play_history WHERE file_id=?1",
            [&gone.id],
            |row| row.get(0),
        )?;
        let embeddings: i64 = c.query_row(
            "SELECT COUNT(*) FROM image_embeddings WHERE file_id=?1",
            [&gone.id],
            |row| row.get(0),
        )?;
        assert_eq!((tags, progress, embeddings), (1, 1, 1));
        Ok(())
    })
    .unwrap();

    assert_eq!(
        db.forget_media_file(&path("root/absent.mp4")).unwrap(),
        0,
        "a path that was never catalogued is not an error"
    );
}

#[test]
fn retired_identity_preserves_replacement_and_file_tags_at_the_same_path() {
    let dir = plain_libs::temporary::tempdir().unwrap();
    let root = plain_libs::platform::volumes::locate(dir.path())
        .unwrap()
        .path;
    let path = |relative: &str| format!("{}/{relative}", root.display());
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    let old = db
        .record_media_files(&[catalog_file(DataType::Video, &path("root/replaced.mp4"))])
        .unwrap()
        .remove(0);
    let new = db
        .record_media_files(&[catalog_file(DataType::Image, &path("root/replaced.mp4"))])
        .unwrap()
        .remove(0);
    db.with_conn(|connection| {
        connection.execute_batch("INSERT INTO tags VALUES('old','old','VIDEO','t','t'),('replacement','replacement','IMAGE','t','t'),('file','file','FILE','t','t'),('neighbor','neighbor','FILE','t','t')")?;
        connection.execute("INSERT INTO tag_relations(tag_id,target_key,created_at) VALUES('old',?1,'first'),('replacement',?2,'first'),('file',?3,'first'),('neighbor',?4,'first')", params![old.id,new.id,path("root/replaced.mp4"),path("root/neighbor")])?;
        connection.execute("INSERT INTO media_play_history(file_id,media_type,position_ms,played_at,play_count) VALUES(?1,'VIDEO',123,'first',0)", [&old.id])?;
        Ok::<_,plain_libs::rusqlite::Error>(())
    }).unwrap();
    retire_identity(
        &db,
        &Item {
            media_type: 2,
            id: old.id,
            path: old.path,
        },
    )
    .unwrap();
    assert!(
        db.media_file_by_path(DataType::Video, &path("root/replaced.mp4"))
            .unwrap()
            .is_none()
    );
    assert_eq!(
        db.media_file_by_path(DataType::Image, &path("root/replaced.mp4"))
            .unwrap()
            .unwrap()
            .id,
        new.id
    );
    db.with_conn(|connection| {
        assert_eq!(
            connection.query_row("SELECT count(*) FROM tag_relations", [], |row| row
                .get::<_, i64>(0))?,
            3
        );
        assert_eq!(
            connection.query_row("SELECT count(*) FROM media_play_history", [], |row| row
                .get::<_, i64>(0))?,
            0
        );
        Ok::<_, plain_libs::rusqlite::Error>(())
    })
    .unwrap();
}

#[test]
fn scan_reconciliation_is_bounded_preserves_gaps_and_cleans_associated_records_atomically() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    db.with_conn(|conn| conn.execute_batch("INSERT INTO volumes(id,identity,path,is_available) VALUES('scan','scan','/scan',1),('offline','offline','/scan/root_%/offline',0);
INSERT INTO files(id,volume_id,path,file_name,kind,updated_at,last_seen_scan_id,trashed_at,original_path) VALUES
('audio','scan','root_%/old.ogg','old.ogg','AUDIO','now',NULL,NULL,NULL),
('image','scan','root_%/old.jpg','old.jpg','IMAGE','now','previous',NULL,NULL),
('seen','scan','root_%/seen.rs','seen.rs','FILE','now','current',NULL,NULL),
('gap','scan','root_%/denied/old.rs','old.rs','FILE','now',NULL,NULL,NULL),
('outside','scan','root_%_sibling/old.rs','old.rs','FILE','now',NULL,NULL,NULL),
('trash','scan','root_%/trash.rs','trash.rs','FILE','now',NULL,'now','root_%/original.rs'),
('offline','offline','old.rs','old.rs','FILE','now',NULL,NULL,NULL);
INSERT INTO tags VALUES('audio','audio','AUDIO','t','t'),('path','path','FILE','t','t'),('foreign','foreign','NOTE','t','t'); INSERT INTO tag_relations(tag_id,target_key,created_at) VALUES('audio','audio','now'),('path','/scan/root_%/old.ogg','now'),('foreign','audio','now');
INSERT INTO audio_queue_items(file_id,sort_order) VALUES('audio',0);
INSERT INTO audio_playlists(id,name,created_at,updated_at) VALUES('playlist','Playlist','now','now');
INSERT INTO audio_playlist_items(id,playlist_id,file_id,sort_order,added_at) VALUES('item','playlist','audio',0,'now');
INSERT INTO media_play_history(media_type,file_id,position_ms,played_at,play_count) VALUES('AUDIO','audio',123,'now',1);
INSERT INTO image_embeddings(file_id,path,embedding) VALUES('image','/scan/root_%/old.jpg',x'3f800000');
CREATE TRIGGER reject_scan_delete BEFORE DELETE ON files BEGIN SELECT RAISE(ABORT,'rejected'); END;" )).unwrap();
    let root = std::path::Path::new("/scan/root_%");
    let gaps = [root.join("denied")];
    let mut candidates = scan_candidates(&db, "scan", root).unwrap();
    assert!(candidates.remove("seen").is_some());
    let mut stale = candidates.into_iter().collect::<Vec<_>>();
    stale.sort();
    assert_eq!(stale.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), ["audio", "gap", "image"]);
    assert!(reconcile_scan_batch(&db, "scan", &stale[..1], &gaps).is_err());
    assert!(db.file("audio").unwrap().is_some());
    db.with_conn(|conn| {
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM audio_queue_items", [], |row| row
                .get::<_, i64>(0))?,
            1
        );
        conn.execute_batch("DROP TRIGGER reject_scan_delete")
    })
    .unwrap();
    let mut removed = Vec::new();
    for batch in stale.chunks(1) {
        let rows = reconcile_scan_batch(&db, "scan", batch, &gaps).unwrap();
        assert!(rows.len() <= 1);
        removed.extend(rows.into_iter().map(|row| row.id));
    }
    assert_eq!(removed, ["audio", "image"]);
    assert!(reconcile_scan_batch(&db, "scan", &stale, &gaps).unwrap().is_empty());
    for id in ["seen", "gap", "outside", "trash", "offline"] {
        assert!(db.file(id).unwrap().is_some(), "{id}");
    }
    for id in ["audio", "image"] {
        assert!(db.file(id).unwrap().is_none());
    }
    db.with_conn(|conn| {
        for table in [
            "audio_queue_items",
            "audio_playlist_items",
            "media_play_history",
            "image_embeddings",
        ] {
            assert_eq!(
                conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| row
                    .get::<_, i64>(0))?,
                0,
                "{table}"
            );
        }
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM tag_relations JOIN tags ON tags.id=tag_id WHERE type IN ('AUDIO','FILE')",
                [],
                |row| row.get::<_, i64>(0)
            )?,
            0
        );
        assert_eq!(
            conn.query_row(
                "SELECT COUNT(*) FROM tag_relations JOIN tags ON tags.id=tag_id WHERE type='NOTE'",
                [],
                |row| row.get::<_, i64>(0)
            )?,
            1
        );
        Ok::<_, plain_libs::rusqlite::Error>(())
    })
    .unwrap();
}

#[test]
fn root_volume_reconciliation_preserves_other_mounted_volumes() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    db.with_conn(|conn| conn.execute_batch("INSERT INTO volumes(id,identity,path,is_available) VALUES('internal','internal','/fixture',1),('usb','usb','/fixture/mnt/usb1',1); INSERT INTO files(id,volume_id,path,file_name,kind,updated_at,last_seen_scan_id) VALUES('internal-old','internal','old.rs','old.rs','FILE','now','previous'),('usb-keep','usb','keep.txt','keep.txt','DOC','now','previous');")).unwrap();
    let candidates = scan_candidates(&db, "internal", std::path::Path::new("/fixture")).unwrap();
    let removed = reconcile_scan_batch(&db, "internal", &candidates.into_iter().collect::<Vec<_>>(), &[]).unwrap();
    assert_eq!(removed.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), vec!["internal-old"], "rebuilding a parent volume must not reconcile a mounted child volume");
    assert!(db.file("usb-keep").unwrap().is_some());
}

#[test]
fn scoped_reconciliation_does_not_scan_unrelated_catalog_paths() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    let measure = |unrelated| {
        let db = Db::open(std::path::Path::new(":memory:")).unwrap();
        db.with_conn(|conn| {
            conn.execute_batch(
                "INSERT INTO volumes(id,identity,path,is_available) VALUES('scan','scan','/fixture',1);
                 INSERT INTO files(id,volume_id,path,file_name,kind,updated_at) VALUES
                    ('gone','scan','root/gone','gone','FILE','now'),
                    ('gap','scan','root/gap/keep','keep','FILE','now');",
            )?;
            let transaction = conn.transaction()?;
            {
                let mut insert = transaction.prepare(
                    "INSERT INTO files(id,volume_id,path,file_name,kind,updated_at)
                     VALUES(?1,'scan',?2,?1,'FILE','now')",
                )?;
                for i in 0..unrelated {
                    insert.execute(params![format!("active-{i}"), format!("other/{i}")])?;
                }
            }
            transaction.commit()
        })
        .unwrap();
        let steps = Arc::new(AtomicUsize::new(0));
        let counter = steps.clone();
        db.with_conn(|conn| conn.progress_handler(100, Some(move || {
            counter.fetch_add(1, Ordering::Relaxed);
            false
        })))
        .unwrap();
        let root = std::path::Path::new("/fixture/root");
        let candidates = scan_candidates(&db, "scan", root).unwrap();
        let rows = reconcile_scan_batch(&db, "scan", &candidates.into_iter().collect::<Vec<_>>(), &[root.join("gap")]).unwrap();
        db.with_conn(|conn| conn.progress_handler(0, None::<fn() -> bool>))
            .unwrap();
        assert_eq!(rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), ["gone"]);
        assert!(db.file("gap").unwrap().is_some());
        steps.load(Ordering::Relaxed)
    };
    let baseline = measure(0);
    let expanded = measure(4096);
    assert!(expanded <= baseline + 2, "SQLite progress callbacks: {baseline} before, {expanded} after");
}

#[test]
fn root_tag_cleanup_seeks_both_the_directory_and_its_descendants() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    db.with_conn(|conn| {
        let plan = conn.prepare(&format!("EXPLAIN QUERY PLAN {DELETE_ROOT_TAGS}")).unwrap()
            .query_map(params![DataType::File, "/dir", "/dir/", "/dir0"], |row| row.get::<_, String>(3))
            .unwrap().collect::<Result<Vec<_>, _>>().unwrap();
        assert!(plan.iter().any(|line| line.contains("target_key=?")), "{plan:?}");
        assert!(plan.iter().any(|line| line.contains("target_key>? AND target_key<?")), "{plan:?}");
        assert!(plan.iter().any(|line| line.contains("SEARCH tags") && line.contains("id=?")), "{plan:?}");
    });
}

#[test]
fn directory_cleanup_uses_one_range_delete_without_loading_descendants() {
    use plain_libs::rusqlite::ffi;
    use std::ffi::{CStr, c_void};

    unsafe extern "C" fn record(event: u32, context: *mut c_void, stmt: *mut c_void, _: *mut c_void) -> i32 {
        unsafe {
            let sql = ffi::sqlite3_sql(stmt.cast());
            if sql.is_null() { return 0; }
            let sql = CStr::from_ptr(sql).to_string_lossy();
            let counts = &mut *context.cast::<[usize; 4]>();
            if sql.starts_with("SELECT") && (sql.contains("file_catalog") || sql.contains("FROM files ")) {
                counts[0] += usize::from(event == ffi::SQLITE_TRACE_ROW as u32);
                counts[3] += usize::from(sql.contains("file_catalog"));
            } else if event == ffi::SQLITE_TRACE_PROFILE as u32 && sql.starts_with("DELETE FROM files ") {
                counts[1] += 1;
                counts[2] += usize::from(sql.contains("path>=?") && sql.contains("path<?") && !sql.contains("json_each"));
            }
        }
        0
    }

    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    db.with_conn(|conn| conn.execute_batch(
        "INSERT INTO tags VALUES('file','file','FILE','t','t');
         INSERT INTO tag_relations VALUES('file','/directory/a','t');"
    )).unwrap();
    let check = |expected| {
        let mut counts = [0usize; 4];
        db.with_conn(|conn| unsafe {
            assert_eq!(ffi::sqlite3_trace_v2(conn.handle(), (ffi::SQLITE_TRACE_PROFILE | ffi::SQLITE_TRACE_ROW) as u32,
                Some(record), (&raw mut counts).cast()), ffi::SQLITE_OK);
        });
        let result = cleanup(&db, &[], &[], &["/directory".into()]);
        db.with_conn(|conn| unsafe {
            assert_eq!(ffi::sqlite3_trace_v2(conn.handle(), 0, None, std::ptr::null_mut()), ffi::SQLITE_OK);
        });
        result.unwrap();
        assert_eq!(counts, expected);
    };
    check([0, 0, 0, 0]);
    db.with_conn(|conn| {
        assert_eq!(conn.query_row("SELECT COUNT(*) FROM tag_relations", [], |row| row.get::<_, i64>(0)).unwrap(), 0);
        conn.execute_batch("INSERT INTO volumes(id,identity,path,is_available) VALUES('v','v','/',1);
            INSERT INTO files(id,volume_id,path,file_name,kind,updated_at) VALUES('root','v','directory','directory','DIRECTORY','t');
            WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<1024)
            INSERT INTO files(id,volume_id,path,file_name,kind,updated_at)
            SELECT 'id'||i,'v','directory/sub/'||i,'item'||i,'FILE','t' FROM n;").unwrap();
    });
    check([0, 1, 1, 0]);
    assert!(db.file("id1024").unwrap().is_none());
}

#[test]
fn windows_canonical_scan_root_reconciles_only_readable_entries_on_its_drive() {
    use std::path::{Path, PathBuf};

    let db = Db::open(Path::new(":memory:")).unwrap();
    db.with_conn(|conn| conn.execute_batch(
        "INSERT INTO volumes(id,identity,path,is_available) VALUES
            ('scan-c','scan-c','C:/',1), ('scan-d','scan-d','D:/',1);
         INSERT INTO files(id,volume_id,path,file_name,kind,updated_at,last_seen_scan_id) VALUES
            ('gone','scan-c','root/gone','gone','FILE','now',NULL),
            ('found','scan-c','root/found','found','FILE','now','current'),
            ('gap','scan-c','root/protected/keep','keep','FILE','now',NULL),
            ('neighbor','scan-c','root-other/keep','keep','FILE','now',NULL),
            ('other-drive','scan-d','root/gone','gone','FILE','now',NULL);",
    )).unwrap();
    let mut candidates = scan_candidates(&db, "scan-c", Path::new(r"\\?\C:\root")).unwrap();
    assert!(candidates.remove("found").is_some());
    let removed = reconcile_scan_batch(
        &db, "scan-c", &candidates.into_iter().collect::<Vec<_>>(),
        &[PathBuf::from(r"\\?\C:\root\protected")],
    ).unwrap();
    assert_eq!(removed.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), ["gone"]);
    db.with_conn(|conn| {
        for spelling in [r"\\?\C:\root\found", "C:/root/found"] {
            let rows = catalog_at_paths(conn, &[spelling.into()])?;
            assert_eq!(rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(), ["found"]);
        }
        Ok::<_, plain_libs::rusqlite::Error>(())
    }).unwrap();
    for id in ["found", "gap", "neighbor", "other-drive"] {
        assert!(db.file(id).unwrap().is_some(), "{id}");
    }
}

#[test]
fn native_removal_cleans_index_path_tags_without_touching_neighbors() {
    let db = Db::open(std::path::Path::new(":memory:")).unwrap();
    db.with_conn(|conn| {
        conn.execute_batch(
            "INSERT INTO tags VALUES('file','file','FILE','t','t');
         INSERT INTO tag_relations VALUES
             ('file','D:/docs','t'),('file','D:/docs/a.txt','t'),
             ('file','D:/docs-other/keep.txt','t'),('file','D:/item.txt','t');",
        )
    })
    .unwrap();
    cleanup(&db, &[], &[r"D:\item.txt".into()], &[r"\\?\D:\docs".into()]).unwrap();
    let remaining = db.with_conn(|conn| {
        conn.prepare("SELECT target_key FROM tag_relations")
            .unwrap()
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    });
    assert_eq!(remaining, ["D:/docs-other/keep.txt"]);
}
