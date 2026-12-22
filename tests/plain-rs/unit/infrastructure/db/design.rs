use crate::features::enums::DataType;
use crate::infrastructure::db::Db;
use crate::infrastructure::db::MediaFileMetadata;
use crate::infrastructure::db::TrashedMessageRow;
use std::path::Path;

fn media(path: String) -> MediaFileMetadata {
    MediaFileMetadata {
        album: String::new(),
        album_artist: String::new(),

        data_type: DataType::Audio,
        path,
        title: "Track".into(),
        artist: String::new(),
        bucket_id: "/".into(),
        size_bytes: 1,
        duration_ms: 1,
        width: 0,
        height: 0,
        rotation: 0,
        taken_at: None,
        created_at: "2026-01-01T08:00:00+08:00".into(),
        updated_at: "2026-01-01T08:00:00+08:00".into(),
    }
}

fn register(db: &Db) -> String {
    db.record_media_files(&[media("/track.mp3".into())])
    .unwrap()
    .remove(0)
    .id
}

#[test]
fn installed_schema_matches_generated_definitions() {
    fn definitions(conn: &plain_libs::rusqlite::Connection) -> Vec<(String, String, String)> {
        conn.prepare(
            "SELECT type,name,sql FROM sqlite_master WHERE sql IS NOT NULL ORDER BY type,name",
        )
        .unwrap()
        .query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get::<_, String>(2)?
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" "),
            ))
        })
        .unwrap()
        .collect::<plain_libs::rusqlite::Result<_>>()
        .unwrap()
    }
    let expected = plain_libs::rusqlite::Connection::open_in_memory().unwrap();
    expected
        .execute_batch(include_str!("../../../../../schema/database.sql"))
        .unwrap();
    let db = Db::open(Path::new(":memory:")).unwrap();
    assert_eq!(
        db.with_conn(|conn| definitions(conn)),
        definitions(&expected)
    );
}

#[test]
fn current_track_reopens_from_kv_without_playback_progress() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let path = directory.path().join("db");
    let db = Db::open(&path).unwrap();
    let id = register(&db);
    crate::features::media::audio::queue::save_audio_current(&db, "/track.mp3").unwrap();
    crate::features::media::audio::playback::seek(&db, 123).unwrap();
    let stored = db
        .key_values()
        .get("local_audio_current_file_id")
        .unwrap()
        .unwrap();
    assert_eq!(stored, id);
    drop(db);
    let reopened = Db::open(&path).unwrap();
    assert_eq!(
        crate::features::media::audio::playback::snapshot(&reopened)
            .unwrap()
            .position_ms,
        0
    );
    assert_eq!(reopened.audio_current_file_id(), Some(id));
}

#[test]
fn sms_and_mms_with_equal_ids_restore_independently() {
    let db = Db::open(Path::new(":memory:")).unwrap();
    let rows = [false, true].map(|is_mms| TrashedMessageRow {
        message_id: "42".into(),
        is_mms,
        trashed_at: "2026-01-01T00:00:00.000Z".into(),
    });
    db.trashed_message_save_many(&rows).unwrap();
    let mut ids = db.trashed_message_ids().unwrap();
    ids.sort();
    assert_eq!(ids, ["42", "mms_42"]);
    assert_eq!(db.trashed_message_delete_by_ids(&["42".into()]).unwrap(), 1);
    assert_eq!(db.trashed_message_ids().unwrap(), ["mms_42"]);
    assert_eq!(
        db.trashed_message_delete_by_ids(&["mms_42".into()])
            .unwrap(),
        1
    );
}

#[test]
fn media_storage_uses_nullable_cover_and_canonical_utc_times() {
    let db = Db::open(Path::new(":memory:")).unwrap();
    let id = register(&db);
    let item = db
        .media_file_by_path(DataType::Audio, "/track.mp3")
        .unwrap()
        .unwrap();
    assert_eq!(item.created_at, "2026-01-01T00:00:00.000Z");
    assert_eq!(item.updated_at, item.created_at);
    db.with_conn(|conn| {
        for assignment in [
            "id=''",
            "favorited=2",
            "missing=-1",
            "rotation=45",
            "size_bytes=-1",
            "duration_ms=-1",
        ] {
            assert!(
                conn.execute(&format!("UPDATE files SET {assignment} WHERE id=?1"), [&id])
                    .is_err(),
                "{assignment}"
            );
        }
    });
}

#[test]
fn embedding_storage_rejects_invalid_vectors() {
    let db = Db::open(Path::new(":memory:")).unwrap();
    for bytes in [
        Vec::new(),
        vec![0, 1, 2],
        f32::NAN.to_be_bytes().to_vec(),
        f32::INFINITY.to_be_bytes().to_vec(),
    ] {
        assert!(
            db.embedding_save(&crate::infrastructure::db::ImageEmbeddingRow {
                file_id: "image".into(),
                path: "/image.jpg".into(),
                embedding_base64: plain_libs::utils::base64::base64_encode(&bytes),
            })
            .is_err()
        );
    }
    assert_eq!(db.embedding_count().unwrap(), 0);
}

#[test]
fn feed_entry_identity_is_scoped_to_the_source_not_the_url() {
    let db = Db::open(Path::new(":memory:")).unwrap();
    let now = "2026-01-01T00:00:00.000Z";
    db.feed_save("feed", "Feed", "https://example.test/feed", false, now)
        .unwrap();
    let entry = |id: &str, source_id: &str| crate::infrastructure::db::notes_feeds::FeedEntryRow {
        id: id.into(),
        feed_id: "feed".into(),
        title: "Entry".into(),
        url: "https://example.test/article".into(),
        image: String::new(),
        description: String::new(),
        author: String::new(),
        content: String::new(),
        source_entry_id: source_id.into(),
        published_at: now.into(),
        is_read: false,
        created_at: now.into(),
        updated_at: now.into(),
    };
    let count = db
        .feed_entries_insert(&[
            entry("one", "source-one"),
            entry("two", "source-two"),
            entry("duplicate", "source-one"),
        ])
        .unwrap();
    assert_eq!(count.len(), 2);
    assert_eq!(db.feed_entry_count("").unwrap(), 2);
}

#[test]
fn tag_relations_take_their_type_only_from_the_tag() {
    let db = Db::open(Path::new(":memory:")).unwrap();
    let tag = crate::features::tags::create_tag(&db, DataType::Note, "fixture").unwrap();
    crate::features::tags::update_relations(&db, DataType::Note, &["shared".into()], &[tag.id.clone()], &[]).unwrap();
    db.with_conn(|c| {
        assert!(c.execute("INSERT INTO tag_relations(tag_id,target_key,type,created_at) VALUES(?1,'shared','IMAGE','t')", [&tag.id]).is_err());
        assert!(c.execute("INSERT INTO tag_relations(tag_id,target_key,created_at) VALUES(?1,'shared','t')", [&tag.id]).is_err());
        assert!(c.execute("INSERT INTO tag_relations(tag_id,target_key,created_at) VALUES('absent','shared','t')", []).is_err());
    });
    assert_eq!(crate::features::tags::tag_by_id(&db, &tag.id).unwrap().unwrap().count, 1);
}

#[test]
fn feed_page_uses_index_order_for_equal_publication_times() {
    let db = Db::open(Path::new(":memory:")).unwrap();
    db.with_conn(|c| c.execute_batch("INSERT INTO feed_entries SELECT 'b','','','','','','','first','b','2026-01-01',0,'t','t' UNION ALL SELECT 'a','','','','','','','first','a','2026-01-01',0,'t','t' UNION ALL SELECT 'c','','','','','','','second','c','2026-01-02',0,'t','t';")).unwrap();
    let ids = db.feed_entries_list("feed_id:first", 1, 1).unwrap();
    assert_eq!(ids[0].id,"a");
    db.with_conn(|c| {
        let plan = c.prepare("EXPLAIN QUERY PLAN SELECT * FROM feed_entries WHERE feed_id=?1 ORDER BY published_at DESC,id DESC LIMIT 1 OFFSET 1").unwrap()
            .query_map(["first"], |r|r.get::<_,String>(3)).unwrap().collect::<Result<Vec<_>,_>>().unwrap();
        assert!(!plan.iter().any(|s|s.contains("TEMP B-TREE")), "{plan:?}");
    });
}

#[path = "schema_benchmarks.rs"]
mod schema_benchmarks;

#[cfg(feature = "runtime")]
#[test]
fn bulk_operations_keep_statement_counts_constant() {
    use crate::features::{chat::attachments::app_file_store::chat_deletion, feeds, files::index_scope::Scope, media::{actions, audio::queue}, notes, services::bookmarks, tags};
    use crate::infrastructure::db::audio_catalog::AudioMedia;
    let run = |n: usize| {
        let dir = plain_libs::temporary::tempdir().unwrap();
        let db = Db::open(Path::new(":memory:")).unwrap();
        let ids: Vec<_> = (0..n).map(|i| i.to_string()).collect();
        let now = "2026-01-01T00:00:00.000Z";
        let mut counts = std::collections::BTreeMap::new();
        macro_rules! check {
            ($db:expr, $name:literal, $expr:expr) => {{
                let (result,count) = $db.count_sql(||$expr.unwrap());
                counts.insert($name,count);
                result
            }};
        }
        let store=db.key_values();
        let mut batch=store.batch();
        for id in &ids {
            batch.insert(format!("bulk:{id}"),id);
            db.with_conn(|c|c.execute("INSERT INTO sessions(client_id,client_ip,os_name,os_version,app_name,app_version,token,url_token,created_at,updated_at)
                VALUES(?1,'','','','','',zeroblob(32),zeroblob(32),?2,?2)",[id.as_str(),now])).unwrap();
        }
        check!(db,"kv write",store.apply_batch(batch));
        assert_eq!(store.scan_prefix("bulk:").count(),n);
        check!(db,"kv remove",store.update_json_prefix("bulk:",|values|{values.clear();Ok(())}));
        assert_eq!(store.scan_prefix("bulk:").count(),0);
        assert_eq!(db.session_touch(&ids.iter().map(|i|(i.clone(),now.to_owned())).collect::<Vec<_>>()).unwrap(),n);
        assert!(check!(db,"sessions",db.flush_session_activity(std::time::Instant::now(),true)));
        let opml = ids.iter().map(|i|format!(r#"<outline xmlUrl="https://example.org/{i}"/>"#)).collect::<String>();
        check!(db,"feed import",feeds::import_opml(&db,&format!("<opml><body>{opml}</body></opml>")));
        assert_eq!(db.feeds_list().unwrap().len(),n);
        db.feed_save("f","News","https://example.org",false,now).unwrap();
        let entries: Vec<_> = ids.iter().map(|id| crate::infrastructure::db::notes_feeds::FeedEntryRow {
            id:id.clone(), feed_id:"f".into(),source_entry_id:id.clone(),title:id.clone(),url:id.clone(),
            author:String::new(),image:String::new(),description:String::new(),content:String::new(),
            published_at:now.into(),created_at:now.into(),updated_at:now.into(),is_read:false,
        }).collect();
        assert_eq!(check!(db,"feed insert",db.feed_entries_insert(&entries)).len(),n);
        assert!(check!(db,"feed duplicate",db.feed_entries_insert(&entries)).is_empty());
        assert_eq!(check!(db,"save notes",notes::save_feed_entries(&db,"all:true")).len(),n);
        let labels: Vec<_> = ids.iter().map(|id| tags::create_tag(&db,DataType::Note,id).unwrap().id).collect();
        check!(db,"tags",tags::update_relations(&db,DataType::Note,&ids,&labels,&[]));
        let export = check!(db,"export",notes::export(&db,"all:true"));
        assert_eq!(plain_libs::serde_json::from_str::<plain_libs::serde_json::Value>(&export).unwrap()[0]["tags"].as_array().unwrap().len(),n);
        assert_eq!(check!(db,"feed delete",feeds::delete_entries(&db,"all:true")),n);
        assert_eq!(check!(db,"trash",notes::trash(&db,"all:true")),n);
        assert_eq!(check!(db,"restore",notes::restore(&db,"all:true")),n);
        notes::trash(&db,"all:true").unwrap();
        assert_eq!(check!(db,"purge",notes::delete(&db,"all:true")),n);
        let sms: Vec<_> = ids.iter().map(|id| TrashedMessageRow {message_id:id.clone(),is_mms:false,trashed_at:now.into()}).collect();
        assert_eq!(check!(db,"sms save",db.trashed_message_save_many(&sms)),n);
        assert_eq!(check!(db,"sms delete",db.trashed_message_delete_by_ids(&ids)),n);
        assert_eq!(check!(db,"bookmarks",bookmarks::add_bookmarks(&db,ids.iter().map(|i|format!("https://example.org/{i}")).collect(),None)).len(),n);
        db.with_conn(|c| {
            c.execute_batch("INSERT INTO volumes(id,identity,path,is_available) VALUES('v','v','/',1)").unwrap();
            for id in &ids {
                c.execute("INSERT INTO chats(id,from_id,to_id,content,created_at,updated_at) VALUES(?1,'a','b',?2,'t','t')",[id,&format!(r#"{{"type":"MESSAGE","value":{{"items":[{{"attachment":{{"uri":"fid:{id}"}}}}]}}}}"#)]).unwrap();
                c.execute("INSERT INTO app_files VALUES(?1,1,'text/plain',?1,2,'h','t','t')",[id]).unwrap();
                c.execute("INSERT INTO files(id,volume_id,path,file_name,kind,indexed,updated_at) VALUES(?1,'v',?1,?1,'IMAGE',1,'t')",[id]).unwrap();
            }
        });
        assert_eq!(check!(db,"chat",chat_deletion::delete(&db,dir.path(),chat_deletion::Selection::Ids(&ids))),n);
        assert_eq!(db.with_conn(|c| c.query_row("SELECT count(*) FROM app_files WHERE ref_count=1",[],|r|r.get::<_,i64>(0))).unwrap(),n as i64);
        let scope = Scope { directories:vec![], exclusions:vec!["/".into()], defaults:Default::default(), volumes:vec![] };
        check!(db,"visibility",db.update_index_visibility(&scope,None));
        check!(db,"subtrees",db.update_index_visibility(&scope,Some(&ids.iter().map(|id|format!("/{id}")).collect::<Vec<_>>())));
        let items: Vec<_> = ids.iter().map(|id| actions::Item{id:id.clone(),path:format!("/{id}"),destination_path:String::new(),destination_id:None}).collect();
        assert_eq!(check!(db,"media delete",actions::cleanup(&db,DataType::Image,actions::Action::Delete,&items)),n);
        assert!(db.file("0").unwrap().is_none());
        db.use_platform_audio_catalog().unwrap();
        let tracks: Vec<_> = ids.iter().map(|id| queue::AudioTrack::from_path_stem(&format!("/{id}.mp3"))).collect();
        let media: Vec<_> = tracks.iter().zip(&ids).map(|(track,id)| AudioMedia {file_id:Some(id.clone()),track:track.clone(),aliases:vec![format!("/alias/{id}")],size_bytes:None,updated_at:None}).collect();
        check!(db,"audio cache",db.cache_platform_audio(&media,true));
        check!(db,"enqueue",queue::enqueue(&db,&tracks,false));
        check!(db,"play next",queue::enqueue(&db,&tracks,true));
        check!(db,"reorder",queue::reorder_queued(&db,&ids));
        assert_eq!(queue::queue_total(&db).unwrap(),n);
        let pl = queue::create_playlist(&db,"list").unwrap();
        assert_eq!(check!(db,"playlist add",queue::add_playlist_items(&db,&pl.id,&tracks)),n);
        let covers=check!(db,"playlist covers",crate::features::media::audio::playlist_covers::playlist_cover_candidates(&db,&vec![pl.id.clone();n]));
        assert_eq!(covers,vec![tracks.iter().map(|t|t.path.clone()).collect::<Vec<_>>();n]);
        check!(db,"playlist remove",queue::remove_playlist_items(&db,&pl.id,&tracks.iter().map(|t| t.path.clone()).collect::<Vec<_>>()));
        assert_eq!(queue::add_playlist_items(&db,&pl.id,&tracks).unwrap(),n);
        assert_eq!(check!(db,"playlist clear",queue::remove_playlist_query(&db,&pl.id,"all:true")),n);
        use crate::infrastructure::db::{DChannel,DChat,DPeer,chat_store::{channels,messages,peers,SaveMode}};
        use crate::features::{chat::enums::DeviceType,media::images::embeddings};
        let peers: Vec<_> = ids.iter().map(|id|DPeer::new(id,id,"",None,DeviceType::Phone)).collect();
        let channels: Vec<_> = ids.iter().map(|id|DChannel::new(id,"owner")).collect();
        let messages: Vec<_> = ids.iter().map(|_|DChat::new("a","b","",r#"{"type":"MESSAGE","value":{"format":"PLAIN","items":[],"text":"ok"}}"#)).collect();
        check!(db,"peer save",peers::save(&db,&peers,SaveMode::Insert));
        check!(db,"channel save",channels::save(&db,&channels,SaveMode::Insert));
        check!(db,"message save",messages::save(&db,&messages,SaveMode::Insert));
        assert_eq!(check!(db,"peer delete",peers::delete(&db,&ids)),n);
        assert_eq!(check!(db,"channel delete",channels::delete(&db,&channels.iter().map(|v|v.id.clone()).collect::<Vec<_>>())),n);
        assert_eq!(check!(db,"message delete",messages::delete(&db,&messages.iter().map(|v|v.id.clone()).collect::<Vec<_>>())),n);
        let vectors: Vec<_> = ids.iter().map(|id|embeddings::EmbeddingInput{id:id.clone(),path:id.clone(),embedding:vec![1.0]}).collect();
        check!(db,"embeddings",embeddings::save(&db,&vectors));
        assert_eq!(embeddings::count(&db).unwrap(),n as i64);
        let old=dir.path().canonicalize().unwrap().join("old");
        std::fs::create_dir(&old).unwrap();
        let paths: Vec<_> = ids.iter().map(|i|{
            let path=old.join(format!("{i}.mp3"));
            std::fs::write(&path,b"test").unwrap();
            path.display().to_string()
        }).collect();
        let db = Db::open(Path::new(":memory:")).unwrap();
        let rows = check!(db,"scan",db.record_file_paths(&paths,None));
        let again = check!(db,"rescan",db.record_file_paths(&paths,None));
        assert_eq!(rows.iter().map(|r|&r.id).collect::<Vec<_>>(),again.iter().map(|r|&r.id).collect::<Vec<_>>());
        let metadata:Vec<_> = paths.into_iter().map(self::media).collect();
        assert_eq!(check!(db,"media import",db.record_media_files(&metadata)).len(),n);
        use crate::features::files::moves;
        use crate::infrastructure::db::files::PathChange;
        let bindings: Vec<_> = rows.iter().zip(&metadata).map(|(row,m)|moves::Binding{
            media_type:1,source_id:row.id.clone(),destination_id:format!("moved-{}",row.id),source_path:m.path.clone(),destination_path:format!("/new/{}",row.id)
        }).collect();
        assert_eq!(check!(db,"move metadata",moves::rebind(&db,&bindings,"/old","/new")),n);
        let new = dir.path().canonicalize().unwrap().join("new.moved");
        std::fs::rename(&old,&new).unwrap();
        check!(db,"move paths",db.finish_file_path_change(old.to_str().unwrap(),new.to_str().unwrap(),PathChange::Move,false,None));
        std::fs::rename(&new,&old).unwrap();
        let moved = rows.iter().map(|row| db.file(&row.id).unwrap().unwrap()).collect::<Vec<_>>();
        assert!(moved.iter().all(|row|row.path.contains(".moved/")), "{moved:?}");
        assert_eq!(check!(db,"forget",db.forget_media_path_types(new.to_str().unwrap())).len(),n);
        #[cfg(feature="sqlite_browse")]
        {
            let keys: Vec<_> = rows.iter().map(|r|plain_libs::serde_json::json!({"id":r.id}).as_object().unwrap().clone()).collect();
            assert_eq!(check!(db,"browse",crate::infrastructure::db::devtools::delete_table_rows(&db,"files",&keys)),n);
        }
        for id in &ids {
            db.with_conn(|c| c.execute("INSERT INTO volumes(id,identity,path,is_available) VALUES(?1,?1,?2,1)",[id,&format!("/unused-volume-{id}")])).unwrap();
        }
        check!(db,"volumes",db.refresh_volume_availability());
        counts
    };
    assert_eq!(run(1),run(12));
}

impl Db {
    pub(crate) fn count_sql<T>(&self, f: impl FnOnce()->T) -> (T,usize) {
    use plain_libs::rusqlite::ffi;
    use std::ffi::{CStr, c_void};
    thread_local! { static COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
    unsafe extern "C" fn profile(_: u32, _: *mut c_void, stmt: *mut c_void, _: *mut c_void) -> i32 {
        let sql = unsafe { ffi::sqlite3_sql(stmt.cast()) };
        if sql.is_null() { return 0; }
        let sql = unsafe { CStr::from_ptr(sql) }.to_string_lossy();
        // FTS5 maintains its shadow tables internally for every indexed row.
        if !sql.contains("'main'.'file_names_fts_") && !sql.starts_with("PRAGMA 'main'.data_version") {
            COUNT.with(|n| n.set(n.get()+1));
        }
        0
    }
        self.with_conn(|c| unsafe {
            assert_eq!(ffi::sqlite3_trace_v2(c.handle(),ffi::SQLITE_TRACE_PROFILE as u32,Some(profile),std::ptr::null_mut()),ffi::SQLITE_OK);
        });
        COUNT.set(0);
        let result=f();
        let count=COUNT.get();
        self.with_conn(|c| unsafe {
            assert_eq!(ffi::sqlite3_trace_v2(c.handle(),0,None,std::ptr::null_mut()),ffi::SQLITE_OK);
        });
        (result,count)
    }
}

#[cfg(feature = "runtime")]
#[test]
fn selected_operations_do_not_scan_unrelated_rows() {
    use crate::features::{files::{deletes, moves}, media::{actions, audio::playlist_covers}, notes};
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering}};
    let measure = |unrelated| {
        let db = Db::open(Path::new(":memory:")).unwrap();
        db.with_conn(|c| {
            c.execute_batch("INSERT INTO volumes(id,identity,path,is_available) VALUES('v','v','/',1);
                INSERT INTO files(id,volume_id,path,file_name,kind,updated_at) VALUES
                    ('a','v','selected/a','a','AUDIO','t'),('b','v','b','b','AUDIO','t');
                INSERT INTO audio_playlist_items VALUES('a','p','a',0,'t'),('b','q','b',0,'t');
                INSERT INTO notes VALUES('n','selected','body',NULL,'t','t');
                INSERT INTO tags VALUES('label','mine','NOTE','t','t');
                INSERT INTO tag_relations VALUES('label','n','t');")?;
            if unrelated {
                c.execute_batch("WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<4096)
                    INSERT INTO files(id,volume_id,path,file_name,kind,updated_at)
                    SELECT 'x'||i,'v','other/'||i,'x','AUDIO','t' FROM n;
                    INSERT INTO audio_playlist_items SELECT id,'other',id,rowid,'t' FROM files WHERE id LIKE 'x%';
                    INSERT INTO media_play_history SELECT id,'AUDIO',0,1,'t' FROM files WHERE id LIKE 'x%';
                    INSERT INTO chat_receipts SELECT id,id FROM files WHERE id LIKE 'x%';
                    INSERT INTO image_embeddings SELECT id,path,x'01' FROM files WHERE id LIKE 'x%';
                    INSERT INTO tags SELECT id,id,'NOTE','t','t' FROM files WHERE id LIKE 'x%';
                    INSERT INTO tag_relations SELECT id,id,'t' FROM files WHERE id LIKE 'x%';")?;
            }
            Ok::<_,plain_libs::rusqlite::Error>(())
        }).unwrap();
        let steps = Arc::new(AtomicUsize::new(0));
        let counter = steps.clone();
        db.with_conn(|c| c.progress_handler(1, Some(move || {
            counter.fetch_add(1, Ordering::Relaxed);
            false
        }))).unwrap();
        let mut work = std::collections::BTreeMap::new();
        let mut record = |name| { work.insert(name, steps.swap(0, Ordering::Relaxed)); };
        assert_eq!(playlist_covers::playlist_cover_candidates(&db, &["p".into()]).unwrap(), [vec!["/selected/a"]]);
        record("playlist");
        crate::infrastructure::db::chat_store::peers::delete(&db, &["gone".into()]).unwrap();
        record("peer");
        assert!(notes::export(&db, "ids:n").unwrap().contains("mine"));
        record("export");
        assert_eq!(notes::trash(&db, "ids:n").unwrap(), 1);
        record("trash note");
        moves::rebind(&db, &[], "/old", "/new").unwrap();
        record("move");
        moves::rebind(&db, &[moves::Binding {
            media_type: DataType::Video.kind(), source_id: "previous".into(), destination_id: "next".into(),
            source_path: "/old/a".into(), destination_path: "/new/a".into()
        }], "/old", "/new").unwrap();
        record("move IDs");
        let item = actions::Item { id:"b".into(), path:"/b".into(), destination_path:String::new(),destination_id:None };
        actions::cleanup(&db, DataType::Audio, actions::Action::Delete, &[item]).unwrap();
        record("delete audio");
        deletes::cleanup(&db, &[], &[], &["/selected".into()]).unwrap();
        record("purge");
        db.with_conn(|c| c.progress_handler(0, None::<fn() -> bool>)).unwrap();
        assert!(db.file("a").unwrap().is_none() && db.file("b").unwrap().is_none());
        db.with_conn(|c| {
            for table in ["files", "audio_playlist_items", "media_play_history", "image_embeddings", "tag_relations", "chat_receipts"] {
                let remaining = c.query_row(&format!("SELECT count(*) FROM {table}"), [], |row|row.get::<_,i64>(0)).unwrap();
                assert_eq!(remaining, if unrelated {4096} else {0}, "{table}");
            }
            assert_eq!(c.execute("INSERT INTO chat_receipts VALUES('target','gone'),('neighbor','keep')", []).unwrap(), 2);
        });
        crate::infrastructure::db::chat_store::peers::delete(&db, &["gone".into()]).unwrap();
        assert_eq!(db.with_conn(|c| c.query_row("SELECT group_concat(receipt_id) FROM chat_receipts WHERE peer_id IN ('gone','keep')", [], |r|r.get::<_,String>(0))).unwrap(), "neighbor");
        work
    };
    let small = measure(false);
    let large = measure(true);
    eprintln!("VM steps: {small:?} vs {large:?}");
    for (name, steps) in large {
        assert!(steps <= small[name] + 128 && steps < 1000, "{name}: {} -> {steps}", small[name]);
    }
}
