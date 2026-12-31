use super::*;
use plain_libs::serde_json::json;
use plain_rs::features::enums::DataType;
use std::io::Read;

#[test]
fn download_names_are_percent_encoded() {
    assert_eq!(plain_libs::utils::query::url_encode("plain.zip"), "plain.zip");
    assert_eq!(
        plain_libs::utils::query::url_encode("报告 2024.zip"),
        "%E6%8A%A5%E5%91%8A%202024.zip"
    );
    assert_eq!(plain_libs::utils::query::url_encode("a\"b.zip"), "a%22b.zip");
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tokio::test]
async fn encrypted_media_download_preserves_all_selected_bytes_and_disambiguates_names() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let (_generation, mut requests) = state.host.connect();
    let names = [
        "album-a/image.jpg",
        "album-b/image.jpg",
        "album-c/image (1).jpg",
        "album-a/README",
        "album-b/README",
        "album-a/not-selected.jpg",
    ];
    let rows = names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            let path = directory.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, format!("bytes-{index}")).unwrap();
            plain_rs::infrastructure::db::MediaFileMetadata {
                data_type: DataType::Image,
                path: path.to_string_lossy().into_owned(),
                title: format!("display title {index}"),
                artist: String::new(),
                album: String::new(),
                album_artist: String::new(),
                bucket_id: "fixture".into(),
                size_bytes: 7,
                duration_ms: 0,
                width: 0,
                height: 0,
                rotation: 0,
                taken_at: None,
                created_at: "2026-01-01T00:00:00.000Z".into(),
                updated_at: format!("2026-01-01T00:00:0{}.000Z", names.len() - index),
            }
        })
        .collect::<Vec<_>>();
    let recorded = state.db.record_media_files(&rows).unwrap();
    let ids = recorded[..5]
        .iter()
        .map(|row| row.id.as_str())
        .collect::<Vec<_>>()
        .join(",");
    let payload =
        json!({"type":"IMAGE","query":format!("ids:{ids}"),"name":"selected.zip"}).to_string();
    let token = plain_libs::utils::base64::base64_encode(
        &plain_rs::features::sessions::token_key(&state.native_url_token().unwrap()).unwrap(),
    );
    let id = plain_rs::features::files::resource_link::encrypt(
        &plain_rs::features::files::resource_link::Scope::Session(
            state.native_client_id().unwrap(),
        ),
        plain_libs::aad::ResourcePurpose::ZipFiles,
        &plain_libs::utils::base64::base64_decode(&token),
        payload.as_bytes(),
    )
    .unwrap();
    let response = files(
        State(state.clone()),
        Query(Params { id }),
        Request::new(Body::empty()),
    )
    .await;
    let status = response.status();
    let bytes = plain_libs::axum::body::to_bytes(response.into_body(), 1024 * 1024)
        .await
        .unwrap();
    assert_eq!(
        status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&bytes)
    );
    let mut archive = plain_libs::zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(archive.len(), 5);
    let entry_names = [
        "image.jpg",
        "image (2).jpg",
        "image (1).jpg",
        "README",
        "README (1)",
    ];
    for (index, name) in entry_names.into_iter().enumerate() {
        let expected = format!("bytes-{index}");
        let mut bytes = String::new();
        archive
            .by_name(name)
            .unwrap()
            .read_to_string(&mut bytes)
            .unwrap();
        assert_eq!(bytes, expected);
        assert_eq!(
            std::fs::read_to_string(directory.path().join(names[index])).unwrap(),
            expected
        );
    }
    assert!(archive.by_name("not-selected.jpg").is_err());
    assert!(requests.try_recv().is_err());
    core.stop_core().await;
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tokio::test]
async fn encrypted_media_download_includes_photokit_originals() {
    check_photo_archive(false).await;
    check_photo_archive(true).await;
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn check_photo_archive(mixed: bool) {
    use plain_rs::features::files::resource_link::{self, ResourcePurpose, Scope};
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    state.db.with_conn(|conn| conn.execute_batch(
        "INSERT INTO volumes(id,identity,path,is_available) VALUES('photos','photos','ph://',1);
         INSERT INTO files(id,volume_id,path,file_name,kind,title,updated_at)
         VALUES('photos:fixture/L0/001','photos','fixture/L0/001','Actual.HEIC','IMAGE','Actual.HEIC','2026-01-01T00:00:00Z');",
    )).unwrap();
    let query = if mixed {
        let path = directory.path().join("neighbor.jpg");
        std::fs::write(&path, b"ordinary image").unwrap();
        state.db.with_conn(|conn| {
            conn.execute(
                "INSERT INTO volumes(id,identity,path,is_available) VALUES('fixture','fixture',?1,1)",
                [directory.path().to_str().unwrap()],
            ).unwrap();
            conn.execute_batch(
                "INSERT INTO files(id,volume_id,path,file_name,kind,updated_at)
                 VALUES('ordinary','fixture','neighbor.jpg','neighbor.jpg','IMAGE','2026-01-01T00:00:00Z');",
            )
        }).unwrap();
        "ids:photos:fixture/L0/001,ordinary"
    } else {
        "ids:photos:fixture/L0/001"
    };
    let scope = Scope::Session(state.native_client_id().unwrap());
    let key = plain_rs::features::sessions::token_key(&state.native_url_token().unwrap()).unwrap();
    let payload = json!({"type":"IMAGE","query":query,"name":"selected.zip"}).to_string();
    let id = resource_link::encrypt(&scope, ResourcePurpose::ZipFiles, &key, payload.as_bytes()).unwrap();
    let (generation, mut requests) = state.host.connect();
    let response = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        files(State(state.clone()), Query(Params { id }), Request::new(Body::empty())),
    ).await.expect("headers must be available before the photo is supplied");
    assert_eq!(response.status(), StatusCode::OK);
    let body = plain_libs::axum::body::to_bytes(response.into_body(), 1024 * 1024);
    tokio::pin!(body);
    let request = tokio::select! {
        _ = &mut body => panic!("archive ended before reading the selected photo"),
        request = requests.recv() => request.expect("photo resource stream"),
        () = tokio::time::sleep(std::time::Duration::from_secs(5)) => panic!("photo resource request timed out"),
    };
    assert_eq!(request["method"], "fileResourceStream");
    let stream = state.resources.attach_native(request["params"]["id"].as_str().unwrap(), generation).unwrap();
    state.host.reply(generation, json!({"id":request["id"],"result":null})).unwrap();
    let metadata: plain_libs::serde_json::Value =
        plain_libs::serde_json::from_str(&stream.next_request().await.unwrap().unwrap()).unwrap();
    assert_eq!(metadata, json!({"path":"ph://fixture/L0/001","file":true}));
    let original = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../plain-rs/testdata/still-images/rgb.heic"));
    let mut file = plain_libs::temporary::tempfile().unwrap();
    std::io::Write::write_all(&mut file, b"prefix").unwrap();
    std::io::Write::write_all(&mut file, original).unwrap();
    std::io::Write::write_all(&mut file, b"suffix").unwrap();
    stream.file(plain_rs::infrastructure::host::resource_stream::NativeResourceFile::new(
        file, 6, original.len() as i64,
    ).unwrap()).await.unwrap();
    let bytes = body.await.unwrap();
    let mut archive = plain_libs::zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert_eq!(archive.len(), if mixed { 2 } else { 1 });
    let mut bytes = Vec::new();
    archive.by_name("Actual.HEIC").unwrap().read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, original);
    if mixed {
        bytes.clear();
        archive.by_name("neighbor.jpg").unwrap().read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes, b"ordinary image");
    }
    core.stop_core().await;
}

#[tokio::test]
async fn shared_directory_download_preserves_empty_directories_and_excludes_outside_links() {
    for with_file in [false, true] {
        let directory = plain_libs::temporary::tempdir().unwrap();
        let core = crate::server::ContentServer::open(&directory.path().join("core")).unwrap();
        let state = core.runtime_state();
        let (_generation, mut requests) = state.host.connect();
        let folder = directory.path().join("photos");
        std::fs::create_dir_all(folder.join("empty")).unwrap();
        if with_file {
            std::fs::write(folder.join("a.txt"), "synthetic 中文").unwrap();
        }
        let outside = directory.path().join("outside.txt");
        std::fs::write(&outside, b"outside").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, folder.join("escape.txt")).unwrap();
        let shares =
            plain_rs::features::files::shares::Service::new(state.db.clone(), state.prefs.clone());
        let share = shares
            .create(plain_rs::features::files::shares::Input {
                name: "shared folder".into(),
                password: String::new(),
                data: (vec![folder.to_string_lossy().into_owned()])
                    .into_iter()
                    .map(|path: String| {
                        let path = std::path::PathBuf::from(path);
                        plain_rs::features::files::shares::SharePath {
                            virtual_path: format!(
                                "/{}",
                                path.file_name().unwrap().to_str().unwrap()
                            ),
                            real_path: path.to_str().unwrap().into(),
                            is_dir: path.is_dir(),
                        }
                    })
                    .collect(),
                read_only: true,
                expires_at: None,
            })
            .unwrap();
        let key = plain_libs::utils::base64::base64_decode(&share.url_token);
        let id = plain_rs::features::files::resource_link::seal(
            &plain_rs::features::files::resource_link::Scope::Share(share.id.clone()),
            &key,
            &plain_rs::features::files::resource_link::Resource {
                r#type: plain_rs::features::files::resource_link::ResourceType::SharedFile,
                id: "photos".into(),
                name: None,
            },
        )
        .unwrap();
        let response = dir(
            State(state.clone()),
            Query(Params { id }),
            Request::new(Body::empty()),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = plain_libs::axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let mut archive = plain_libs::zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut names = archive
            .file_names()
            .map(|name| name.unwrap().into_owned())
            .collect::<Vec<_>>();
        names.sort();
        assert_eq!(
            names,
            if with_file {
                vec!["a.txt", "empty/"]
            } else {
                vec!["empty/"]
            }
        );
        assert!(archive.by_name("empty/").unwrap().is_dir());
        if with_file {
            let mut text = String::new();
            archive
                .by_name("a.txt")
                .unwrap()
                .read_to_string(&mut text)
                .unwrap();
            assert_eq!(text, "synthetic 中文");
        }
        assert!(requests.try_recv().is_err());
        core.stop_core().await;
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tokio::test]
async fn bulk_zip_streams_before_reading_last_source_and_keeps_exclusive_access() {
    use futures_util::StreamExt;
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(&directory.path().join("core")).unwrap();
    let state = core.runtime_state();
    let source = directory.path().join("image.jpg");
    std::fs::write(&source, b"synthetic photo").unwrap();
    let last = directory.path().join("last.jpg");
    let id = plain_rs::features::files::resource_link::encrypt(
        &plain_rs::features::files::resource_link::Scope::Session(
            state.native_client_id().unwrap(),
        ),
        plain_libs::aad::ResourcePurpose::ZipFiles,
        &plain_rs::features::sessions::token_key(&state.native_url_token().unwrap()).unwrap(),
        json!({"type":"FILE","id":"selection"})
            .to_string()
            .as_bytes(),
    )
    .unwrap();
    let request = || {
        files(
            State(state.clone()),
            Query(Params { id: id.clone() }),
            Request::new(Body::empty()),
        )
    };
    let select = |count: usize| {
        std::fs::write(&last, b"last photo").unwrap();
        let items = (0..count)
            .map(|index| {
                let path = if index + 1 == count { &last } else { &source };
                json!({"path":path,"name":format!("{index}.jpg")})
            })
            .collect::<Vec<_>>();
        state
            .temp_values
            .set("selection".into(), json!(items).to_string());
    };
    for count in [100, 500, 1000] {
        select(count);
        let response = request().await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(!response.headers().contains_key(header::CONTENT_LENGTH));
        assert_eq!(request().await.status(), StatusCode::TOO_MANY_REQUESTS);
        let bytes = plain_libs::axum::body::to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap();
        let mut archive = plain_libs::zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        assert_eq!(archive.len(), count);
        for index in 0..count {
            let mut data = String::new();
            archive
                .by_name(&format!("{index}.jpg"))
                .unwrap()
                .read_to_string(&mut data)
                .unwrap();
            assert_eq!(
                data,
                if index + 1 == count {
                    "last photo"
                } else {
                    "synthetic photo"
                }
            );
        }
    }
    let data = (0..1024u32).flat_map(u32::to_le_bytes).collect::<Vec<_>>();
    std::fs::write(&source, data).unwrap();
    select(1000);
    let mut canceled = request().await.into_body().into_data_stream();
    assert!(canceled.next().await.unwrap().unwrap().starts_with(b"PK"));
    drop(canceled);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        while state.archives.acquire().is_none() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    select(1000);
    let mut stream = request().await.into_body().into_data_stream();
    assert!(stream.next().await.unwrap().unwrap().starts_with(b"PK"));
    std::fs::remove_file(&last).unwrap();
    while let Some(chunk) = stream.next().await {
        if chunk.is_err() {
            return;
        }
    }
    panic!("a late source failure must abort the HTTP body");
}
