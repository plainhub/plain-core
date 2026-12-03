use crate::infrastructure::db::Db;

#[test]
fn volume_bookmarks_reuse_ids_and_keep_selection_order() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let path = directory.path().join("application.db");
    let db = Db::open(&path).unwrap();
    let zulu = directory.path().join("Zulu");
    let alpha = directory.path().join("Alpha");
    let moved = directory.path().join("Moved");
    let zulu_path = zulu.to_str().unwrap();
    let alpha_path = alpha.to_str().unwrap();
    let moved_path = moved.to_str().unwrap();
    let first = db
        .save_volume_bookmark(None, zulu_path, &[0, 8, 255])
        .unwrap();
    let second = db.save_volume_bookmark(None, alpha_path, &[9]).unwrap();
    assert_eq!(
        db.set_volume_bookmark_alias(&first.id, "  Archive  ")
            .unwrap(),
        "Archive"
    );
    let selected_again = db.save_volume_bookmark(None, zulu_path, &[2]).unwrap();
    assert_eq!(selected_again.id, first.id);
    assert_eq!(selected_again.alias, "Archive");
    let refreshed = db
        .save_volume_bookmark(Some(&first.id), moved_path, &[3, 4])
        .unwrap();
    assert_eq!(refreshed.id, first.id);
    assert_eq!(refreshed.alias, "Archive");
    drop(db);

    let db = Db::open(&path).unwrap();
    assert_eq!(db.volume_bookmarks().unwrap(), vec![refreshed, second]);
    assert!(db.volumes().unwrap().is_empty());
    db.refresh_volume_availability().unwrap();
    let stored: (bool, String, Vec<u8>) = db
        .with_conn(|conn| {
            conn.query_row(
                "SELECT is_available,typeof(bookmark),bookmark FROM volumes WHERE id=?1",
                [&first.id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
        })
        .unwrap();
    assert_eq!(stored, (true, "blob".into(), vec![3, 4]));
    assert!(db.delete_volume_bookmark(&first.id).unwrap());
    assert!(!db.delete_volume_bookmark(&first.id).unwrap());
    assert!(
        db.save_volume_bookmark(Some(&first.id), zulu_path, &[2])
            .is_err()
    );
    let added_again = db.save_volume_bookmark(None, zulu_path, &[5]).unwrap();
    assert!(added_again.alias.is_empty());
    assert_eq!(
        db.volume_bookmarks()
            .unwrap()
            .into_iter()
            .map(|grant| grant.path)
            .collect::<Vec<_>>(),
        [alpha_path, zulu_path]
    );
}

#[test]
fn volume_bookmarks_leave_existing_volumes_and_files_intact() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = Db::open(&directory.path().join("application.db")).unwrap();
    db.with_conn(|conn| conn.execute_batch(
        "INSERT INTO volumes(id,identity,path,alias,is_available) VALUES('photos','photos','ph://','Photo library',1);
         INSERT INTO files(id,volume_id,path,file_name,kind,updated_at) VALUES('photo','photos','asset','photo.jpg','IMAGE','2026-01-01T00:00:00Z');"
    )).unwrap();

    assert!(
        db.save_volume_bookmark(Some("photos"), directory.path().to_str().unwrap(), &[1])
            .is_err()
    );
    assert!(db.set_volume_bookmark_alias("photos", "Archive").is_err());
    assert!(!db.delete_volume_bookmark("photos").unwrap());
    assert!(db.volume_bookmarks().unwrap().is_empty());
    assert_eq!(db.volumes().unwrap()[0].alias, "Photo library");
    assert_eq!(db.file("photo").unwrap().unwrap().volume_id, "photos");
}
