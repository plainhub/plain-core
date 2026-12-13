use super::*;
use crate::features::{
    enums::DataType, prefs::settings::MediaSortBy, services::files::media_catalog,
};

#[test]
fn photo_snapshot_populates_shared_image_queries_and_preserves_identity() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = Db::open(&directory.path().join("db")).unwrap();
    let mut asset = Asset {
        id: "asset/L0/001".into(),
        name: "photo.jpg".into(),
        media_type: 1,
        duration_ms: 0,
        width: 800,
        height: 600,
        created_at: "2026-01-01T00:00:00Z".into(),
        updated_at: "2026-01-01T00:00:00Z".into(),
        favorite: false,
    };
    replace(&db, std::slice::from_ref(&asset)).unwrap();
    let rows = media_catalog::rows(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Image, "", MediaSortBy::NameAsc, 10, 0).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, "ph://asset/L0/001");
    assert_eq!(rows[0].size_bytes, 0);
    assert_eq!(rows[0].bucket_id, "ph://photos");
    let buckets = media_catalog::buckets(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Image).unwrap();
    assert_eq!(buckets[0].name, "photos");
    let id = rows[0].id.clone();
    assert_eq!(db.media_resource_location(&id).unwrap(), (rows[0].path.clone(), Some("photo.jpg".into())));
    let snapshot = crate::infrastructure::db::image_catalog::snapshot(&db).unwrap();
    assert_eq!(
        crate::infrastructure::db::image_catalog::page(&db, &snapshot.revision, "", 10)
            .unwrap()
            .items[0]
            .path,
        rows[0].path
    );
    let scope = crate::features::files::index_scope::Scope::new(
        db.volumes().unwrap(),
        &directory.path().join("private"),
        &directory.path().join("cache"),
        &[],
        crate::features::files::index_scope::Defaults {
            excluded_directories: vec![],
            excluded_names: vec![],
        },
    );
    for paths in [None, Some(vec!["/".to_owned()])] {
        db.update_index_visibility(&scope, paths.as_deref())
            .unwrap();
        assert_eq!(media_catalog::count(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Image, "").unwrap(), 1);
    }
    db.with_conn(|conn| conn.execute("UPDATE files SET indexed=0 WHERE volume_id='photos'", []))
        .unwrap();
    asset.name = "edited.jpg".into();
    asset.favorite = true;
    asset.created_at = "2026-01-02T00:00:00Z".into();
    replace(&db, &[asset]).unwrap();
    let rows = media_catalog::rows(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Image, "", MediaSortBy::NameAsc, 10, 0).unwrap();
    assert_eq!(rows[0].id, id);
    assert_eq!(rows[0].title, "edited.jpg");
    assert_eq!(db.media_resource_location(&id).unwrap().1.as_deref(), Some("edited.jpg"));
    assert!(rows[0].favorited);
    assert!(
        rows[0]
            .taken_at
            .as_deref()
            .unwrap()
            .starts_with("2026-01-02")
    );
    db.refresh_volume_availability().unwrap();
    assert_eq!(media_catalog::count(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Image, "").unwrap(), 1);
    replace(&db, &[]).unwrap();
    assert_eq!(media_catalog::count(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Image, "").unwrap(), 0);
}

#[tokio::test]
async fn photo_queries_use_raw_pages_once_per_revision_and_remove_hidden_assets() {
    use std::sync::Arc;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = Db::open(&directory.path().join("db")).unwrap();
    let host = Arc::new(Host::default());
    let (generation, mut requests) = host.connect();
    let replies = host.clone();
    let worker = tokio::spawn(async move {
        for (method, value) in [
            ("photoCatalogSnapshot", json!({"revision":"1","total":1})),
            (
                "photoCatalogPage",
                json!([{"id":"asset/L0/001","name":"photo.jpg","mediaType":1,"durationMs":0,"width":800,"height":600,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","favorite":false}]),
            ),
            ("photoCatalogVerify", json!(true)),
            ("photoCatalogSnapshot", json!({"revision":"1","total":1})),
            ("photoCatalogSnapshot", json!({"revision":"1","total":0})),
            ("photoCatalogVerify", json!(true)),
        ] {
            let request = requests.recv().await.unwrap();
            assert_eq!(request["method"], method);
            replies
                .reply(generation, json!({"id":request["id"],"result":value}))
                .unwrap();
        }
    });
    let catalog = PhotoCatalog::default();
    catalog.sync(&db, &host).await.unwrap();
    assert_eq!(media_catalog::count(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Image, "").unwrap(), 1);
    catalog.sync(&db, &host).await.unwrap();
    assert_eq!(media_catalog::count(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Image, "").unwrap(), 1);
    catalog.sync(&db, &host).await.unwrap();
    assert_eq!(media_catalog::count(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Image, "").unwrap(), 0);
    worker.await.unwrap();
}

#[tokio::test]
async fn first_photo_sync_reports_unstable_catalog_then_accepts_verified_empty_library() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = Db::open(&directory.path().join("db")).unwrap();
    let host = std::sync::Arc::new(Host::default());
    let (generation, mut requests) = host.connect();
    let replies = host.clone();
    let worker = tokio::spawn(async move {
        for revision in 1..=4 {
            for (method, value) in [
                ("photoCatalogSnapshot", json!({"revision": revision.to_string(), "total": usize::from(revision < 4)})),
                if revision < 4 { ("photoCatalogPage", json!(null)) } else { ("photoCatalogVerify", json!(true)) },
            ] {
                let request = requests.recv().await.unwrap();
                assert_eq!(request["method"], method);
                replies.reply(generation, json!({"id":request["id"],"result":value})).unwrap();
            }
        }
    });
    let catalog = PhotoCatalog::default();
    assert!(catalog.sync(&db, &host).await.is_err());
    catalog.sync(&db, &host).await.unwrap();
    assert_eq!(media_catalog::count(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Image, "").unwrap(), 0);
    worker.await.unwrap();
}

#[tokio::test]
async fn refresh_restarts_after_photos_change_during_a_page_or_final_check() {
    use std::sync::Arc;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = Db::open(&directory.path().join("db")).unwrap();
    let host = Arc::new(Host::default());
    let (generation, mut requests) = host.connect();
    let replies = host.clone();
    let old = json!({"id":"old/L0/001","name":"deleted.jpg","mediaType":1,"durationMs":0,"width":800,"height":600,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","favorite":false});
    let current = json!({"id":"new/L0/001","name":"retained.jpg","mediaType":1,"durationMs":0,"width":800,"height":600,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","favorite":false});
    let worker = tokio::spawn(async move {
        for (method, revision, value) in [
            ("photoCatalogSnapshot", None, json!({"revision":"1","total":1})),
            ("photoCatalogPage", Some("1"), json!([old.clone()])),
            ("photoCatalogVerify", Some("1"), json!(true)),
            ("photoCatalogSnapshot", None, json!({"revision":"2","total":1})),
            ("photoCatalogPage", Some("2"), json!(null)),
            ("photoCatalogSnapshot", None, json!({"revision":"3","total":1})),
            ("photoCatalogPage", Some("3"), json!([old])),
            ("photoCatalogVerify", Some("3"), json!(false)),
            ("photoCatalogSnapshot", None, json!({"revision":"4","total":1})),
            ("photoCatalogPage", Some("4"), json!([current])),
            ("photoCatalogVerify", Some("4"), json!(true)),
        ] {
            let request = requests.recv().await.unwrap();
            assert_eq!(request["method"], method);
            assert_eq!(request["params"]["revision"].as_str(), revision);
            replies
                .reply(generation, json!({"id":request["id"],"result":value}))
                .unwrap();
        }
    });
    let catalog = PhotoCatalog::default();
    let titles = || media_catalog::rows(&db, &crate::features::prefs::Prefs::in_memory(),
        DataType::Image, "", MediaSortBy::NameAsc, 10, 0).unwrap()
        .into_iter().map(|row| row.title).collect::<Vec<_>>();
    catalog.sync(&db, &host).await.unwrap();
    assert_eq!(titles(), ["deleted.jpg"]);
    catalog.sync(&db, &host).await.unwrap();
    assert_eq!(titles(), ["retained.jpg"]);
    worker.await.unwrap();
}

#[test]
fn photo_snapshot_stores_videos_in_the_shared_catalog_without_copying() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = Db::open(&directory.path().join("db")).unwrap();
    let assets: Vec<Asset> = plain_libs::serde_json::from_value(json!([
        {"id":"photo/L0/001","name":"photo.jpg","mediaType":1,"durationMs":0,"width":800,"height":600,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","favorite":false},
        {"id":"video/L0/001","name":"video.mov","mediaType":2,"durationMs":1250,"width":1920,"height":1080,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z","favorite":true}
    ])).unwrap();
    replace(&db, &assets).unwrap();
    let videos =
        media_catalog::rows(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Video, "", MediaSortBy::NameAsc, 10, 0).unwrap();
    assert_eq!(videos.len(), 1);
    assert_eq!(videos[0].path, "ph://video/L0/001");
    assert_eq!(videos[0].size_bytes, 0);
    assert_eq!(videos[0].duration_ms, 1250);
    assert_eq!(videos[0].width, 1920);
    assert_eq!(media_catalog::count(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Image, "").unwrap(), 1);
    assert_eq!(
        db.media_resource_location(&videos[0].id).unwrap().0,
        videos[0].path
    );
    replace(&db, &assets[..1]).unwrap();
    assert_eq!(media_catalog::count(&db, &crate::features::prefs::Prefs::in_memory(), DataType::Video, "").unwrap(), 0);
}

#[tokio::test]
async fn reading_a_photo_original_records_exact_bytes_until_it_is_edited() {
    use crate::infrastructure::host::{
        resource_stream::NativeResourceFile,
        resources::NativeResources,
    };
    use std::{io::Read, sync::Arc};
    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = Arc::new(Db::open(&directory.path().join("db")).unwrap());
    let mut asset: Asset = plain_libs::serde_json::from_value(json!({
        "id":"photo/L0/001","name":"photo.jpg","mediaType":1,"durationMs":0,"width":800,
        "height":600,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z",
        "favorite":false
    })).unwrap();
    replace(&db, std::slice::from_ref(&asset)).unwrap();
    let size = || media_catalog::rows(&db, &crate::features::prefs::Prefs::in_memory(),
        DataType::Image, "", MediaSortBy::NameAsc, 10, 0).unwrap()[0].size_bytes;
    assert_eq!(size(), 0);

    let host = Arc::new(Host::default());
    let (generation, mut requests) = host.connect();
    let resources = Arc::new(NativeResources::new(host.clone()));
    let (_stop, stopped) = tokio::sync::watch::channel(false);
    let path = "ph://photo/L0/001";
    let opened = {
        let (resources, db) = (resources.clone(), db.clone());
        tokio::spawn(async move { open_resource(&db, &resources, path, stopped).await.unwrap() })
    };
    let request = requests.recv().await.unwrap();
    assert_eq!(request["method"], "fileResourceStream");
    let stream = resources.attach_native(request["params"]["id"].as_str().unwrap(), generation).unwrap();
    host.reply(generation, json!({"id":request["id"],"result":null})).unwrap();
    let native: plain_libs::serde_json::Value =
        plain_libs::serde_json::from_str(&stream.next_request().await.unwrap().unwrap()).unwrap();
    assert_eq!(native, json!({"path":path,"file":true}));
    let bytes = b"complete photo resource";
    let file = directory.path().join("synthetic-photo");
    std::fs::write(&file, bytes).unwrap();
    stream.file(NativeResourceFile::new(std::fs::File::open(file).unwrap(),0,bytes.len() as i64).unwrap()).await.unwrap();
    let mut original = Vec::new();
    opened.await.unwrap().into_reader().unwrap().read_to_end(&mut original).unwrap();
    assert_eq!(original, bytes);
    assert_eq!(size(), bytes.len() as i64);
    replace(&db, std::slice::from_ref(&asset)).unwrap();
    assert_eq!(size(), bytes.len() as i64);
    asset.updated_at = "2026-01-02T00:00:00Z".into();
    replace(&db, &[asset]).unwrap();
    assert_eq!(size(), 0);
}

#[tokio::test]
async fn photo_list_measures_exact_sizes_in_background_and_discards_old_results() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::test_runtime::Core::open(directory.path()).unwrap();
    let state = core.runtime_state();
    let (generation, mut requests) = state.host.connect();
    let mut events = state.events.subscribe();
    let mut asset: Asset = plain_libs::serde_json::from_value(json!({
        "id":"photo/L0/001","name":"photo.jpg","mediaType":1,"durationMs":0,"width":800,
        "height":600,"createdAt":"2026-01-01T00:00:00Z","updatedAt":"2026-01-01T00:00:00Z",
        "favorite":false
    })).unwrap();
    replace(&state.db, std::slice::from_ref(&asset)).unwrap();
    let read_rows = || media_catalog::rows(&state.db, &state.prefs, DataType::Image, "", MediaSortBy::NameAsc, 10, 0).unwrap();
    let rows = |asset: &Asset| [json!({"path":"ph://photo/L0/001","updatedAt":asset.updated_at,"size":0})];
    let catalog = &state.file_platform.photos;
    let wait = std::time::Duration::from_secs(1);

    catalog.schedule_sizes(&state, &rows(&asset));
    let first = tokio::time::timeout(wait, requests.recv()).await.expect("background size request").unwrap();
    assert_eq!(first["method"], "systemFileResource");
    assert_eq!(first["params"]["operation"], "size");
    assert_eq!(first["params"]["path"], "ph://photo/L0/001");
    assert_eq!(read_rows()[0].size_bytes, 0);
    catalog.schedule_sizes(&state, &rows(&asset));

    asset.updated_at = "2026-01-02T00:00:00Z".into();
    replace(&state.db, std::slice::from_ref(&asset)).unwrap();
    catalog.schedule_sizes(&state, &rows(&asset));
    state.host.reply(generation, json!({"id":first["id"],"result":1234})).unwrap();

    let second = tokio::time::timeout(wait, requests.recv()).await.expect("updated size request").unwrap();
    assert_eq!(read_rows()[0].size_bytes, 0);
    state.host.reply(generation, json!({"id":second["id"],"result":5678})).unwrap();
    let event = tokio::time::timeout(wait, events.recv()).await.unwrap().unwrap();
    assert_eq!(event.event_type, crate::infrastructure::events::MEDIA_UPDATED);
    assert_eq!(read_rows()[0].size_bytes, 5678);
    core.stop_core().await;
}

#[test]
fn photo_replacement_batches_catalog_writes() {
    let run = |n| {
        let db=Db::open(std::path::Path::new(":memory:")).unwrap();
        let assets:Vec<_>=(0..n).map(|i|Asset{id:i.to_string(),name:format!("{i}.jpg"),media_type:1,
            duration_ms:0,width:1,height:1,created_at:"2026-01-01T00:00:00Z".into(),updated_at:"2026-01-01T00:00:00Z".into(),favorite:false}).collect();
        let first=db.count_sql(||replace(&db,&assets).unwrap()).1;
        let second=db.count_sql(||replace(&db,&assets).unwrap()).1;
        assert_eq!(db.with_conn(|c|c.query_row("SELECT count(*) FROM files WHERE missing=0",[],|r|r.get::<_,i32>(0))).unwrap(),n);
        (first,second)
    };
    assert_eq!(run(1),run(12));
}
