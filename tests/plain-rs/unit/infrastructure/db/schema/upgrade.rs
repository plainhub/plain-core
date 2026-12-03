use crate::infrastructure::db::Db;

#[test]
fn opens_v1_volume_database_with_bookmark_column() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let path = directory.path().join("application.db");
    {
        let db = Db::open(&path).unwrap();
        db.with_conn(|conn| {
            let has_bookmark: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM pragma_table_info('volumes') WHERE name='bookmark')",
                [],
                |row| row.get(0),
            )?;
            if has_bookmark {
                conn.execute_batch("ALTER TABLE volumes DROP COLUMN bookmark;")?;
            }
            conn.execute_batch(
                "PRAGMA user_version=1;
                 INSERT INTO volumes(id,identity,path,alias,is_available) VALUES('photos','photos','ph://','Photo library',1);
                 INSERT INTO files(id,volume_id,path,file_name,kind,updated_at) VALUES('photo','photos','asset','photo.jpg','IMAGE','2026-01-01T00:00:00Z');",
            )
        })
        .unwrap();
    }

    for _ in 0..2 {
        let db = Db::open(&path).unwrap();
        db.with_conn(|conn| -> plain_libs::rusqlite::Result<()> {
            assert_eq!(
                conn.pragma_query_value(None, "user_version", |row| row.get::<_, i32>(0))?,
                2
            );
            let row = conn.query_row(
                "SELECT v.identity,v.path,v.alias,v.bookmark,f.file_name FROM volumes v JOIN files f ON f.volume_id=v.id WHERE v.id='photos'",
                [],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<Vec<u8>>>(3)?,
                        row.get::<_, String>(4)?,
                    ))
                },
            )?;
            assert_eq!(
                row,
                ("photos".into(), "ph://".into(), "Photo library".into(), None, "photo.jpg".into())
            );
            assert!(!conn.prepare("PRAGMA foreign_key_check")?.exists([])?);
            Ok(())
        })
        .unwrap();
    }
}
