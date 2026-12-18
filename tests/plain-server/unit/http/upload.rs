use super::*;
use plain_libs::protocols::http_client;

#[test]
fn upload_info_defaults_match_the_desktop_payload() {
    let info: UploadInfo = plain_libs::serde_json::from_str("{}").unwrap();
    assert!(info.dir.is_empty());
    assert!(!info.replace);
    assert!(!info.is_app_file);
    assert_eq!(info.size, 0);
    let chunk: ChunkInfo = plain_libs::serde_json::from_str("{}").unwrap();
    assert!(chunk.file_id.is_empty());
    assert_eq!(chunk.index, 0);
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) fn multipart_fixture(
    endpoint: &str,
    key: &[u8],
    info: plain_libs::serde_json::Value,
    bytes: &[u8],
    file_first: bool,
) -> (String, Vec<u8>) {
    let boundary = "plain-upload-regression-boundary";
    let metadata = format!(
        "{}|{}|{}",
        plain_libs::chrono::Utc::now().timestamp_millis(),
        plain_libs::utils::uuid::Uuid::new_v4(),
        info
    );
    let encrypted = plain_rs::infrastructure::transport::http_request::encrypt_raw(
        key,
        "POST",
        endpoint,
        metadata.as_bytes(),
    )
    .unwrap();
    let mut metadata =
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"info\"\r\n\r\n")
            .into_bytes();
    metadata.extend_from_slice(&encrypted);
    metadata.extend_from_slice(b"\r\n");
    let mut file = format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"part.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes();
    file.extend_from_slice(bytes);
    file.extend_from_slice(b"\r\n");
    let mut body = if file_first {
        let mut body = file;
        body.extend(metadata);
        body
    } else {
        metadata.extend(file);
        metadata
    };
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
async fn multipart_upload(
    core: &crate::server::ContentServer,
    endpoint: &str,
    client_id: &str,
    token: Option<&str>,
    key: &[u8],
    info: plain_libs::serde_json::Value,
    bytes: &[u8],
    file_first: bool,
) -> http_client::Response {
    let (content_type, body) = multipart_fixture(endpoint, key, info, bytes, file_first);
    let chunks = body
        .chunks(32768)
        .map(|chunk| Ok::<_, std::io::Error>(plain_libs::axum::body::Bytes::copy_from_slice(chunk)))
        .collect::<Vec<_>>();
    let mut request = http_client::builder()
        .build()
        .unwrap()
        .post(format!("http://127.0.0.1:{}{endpoint}", core.port))
        .header("c-id", client_id)
        .header("content-type", content_type)
        .body(http_client::Body::wrap_stream(futures_util::stream::iter(
            chunks,
        )));
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    request.send().await.unwrap()
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tokio::test]
async fn multipart_regular_upload_streams_without_host_preserves_replacements_and_validates_parts()
{
    let directory = plain_libs::temporary::tempdir().unwrap();
    let prefs = std::sync::Arc::new(
        plain_rs::features::prefs::Prefs::load(&directory.path().join("prefs.json")).unwrap(),
    );
    prefs.set("remote_access", true).unwrap();
    let core = crate::server::ContentServer::start(
        directory.path(),
        &plain_libs::utils::base64::base64_encode(&[7; 32]),
        prefs,
    )
    .unwrap();
    let state = core.runtime_state();
    let (_generation, mut requests) = state.host.connect();
    let session =
        plain_rs::features::services::sessions::create(&state, "upload fixture".into()).unwrap();
    let key = plain_libs::utils::base64::base64_decode(&session.token);
    let destination = directory.path().join("files");
    std::fs::create_dir(&destination).unwrap();
    let data = (0..(2 * 1024 * 1024 + 17))
        .map(|index| (index % 251) as u8)
        .collect::<Vec<_>>();
    let info = plain_libs::serde_json::json!({"dir":destination,"replace":false,"size":data.len()});
    let response = multipart_upload(
        &core,
        "/upload",
        &session.client_id,
        None,
        &key,
        info.clone(),
        &data,
        false,
    )
    .await;
    assert_eq!(response.status(), 201);
    assert_eq!(response.text().await.unwrap(), "part.bin");
    assert_eq!(std::fs::read(destination.join("part.bin")).unwrap(), data);
    let response = multipart_upload(
        &core,
        "/upload",
        &session.client_id,
        None,
        &key,
        info.clone(),
        &data,
        false,
    )
    .await;
    assert_eq!(response.status(), 201);
    assert_eq!(response.text().await.unwrap(), "part (1).bin");
    let invalid = plain_libs::serde_json::json!({"dir":destination,"replace":true,"size":10});
    let response = multipart_upload(
        &core,
        "/upload",
        &session.client_id,
        None,
        &key,
        invalid,
        b"short",
        false,
    )
    .await;
    assert_eq!(response.status(), 400);
    assert_eq!(std::fs::read(destination.join("part.bin")).unwrap(), data);
    assert!(std::fs::read_dir(&destination).unwrap().all(|entry| {
        !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".upload_tmp")
    }));
    let response = multipart_upload(
        &core,
        "/upload",
        &session.client_id,
        None,
        &key,
        info.clone(),
        b"invalid",
        true,
    )
    .await;
    assert_eq!(response.status(), 400);
    let response =
        multipart_upload(&core, "/upload", "", None, &key, info, b"invalid", false).await;
    assert_eq!(response.status(), 401);
    assert!(requests.try_recv().is_err());
    core.shutdown().await;
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tokio::test]
async fn multipart_note_attachment_needs_no_filesystem_destination() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let prefs = std::sync::Arc::new(
        plain_rs::features::prefs::Prefs::load(&directory.path().join("prefs.json")).unwrap(),
    );
    prefs.set("remote_access", true).unwrap();
    let core = crate::server::ContentServer::start(
        directory.path(),
        &plain_libs::utils::base64::base64_encode(&[7; 32]),
        prefs,
    )
    .unwrap();
    let state = core.runtime_state();
    let session =
        plain_rs::features::services::sessions::create(&state, "note clipboard fixture".into())
            .unwrap();
    let key = plain_libs::utils::base64::base64_decode(&session.token);
    let image = b"synthetic clipboard image";
    let mut info = plain_libs::serde_json::json!({"dir":"","replace":false,"isAppFile":true,"size":image.len()});
    let response = multipart_upload(
        &core, "/upload", &session.client_id, None, &key, info.clone(), image, false,
    )
    .await;
    let status = response.status();
    let suffix = response.text().await.unwrap();
    assert_eq!(status, 201, "{suffix}");
    let store = plain_rs::features::files::app_files::FileStore::new(
        state.db.clone(), directory.path().to_owned(),
    );
    assert_eq!(std::fs::read(store.resolve(&suffix).unwrap()).unwrap(), image);

    info["isAppFile"] = false.into();
    let response = multipart_upload(
        &core, "/upload", &session.client_id, None, &key, info, image, false,
    )
    .await;
    assert_eq!(response.status(), 400);
    core.shutdown().await;
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tokio::test]
async fn native_upload_chunks_use_the_main_identity_key_and_the_owned_chunk_directory() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let token = plain_libs::utils::base64::base64_encode(&[8; 32]);
    let prefs = std::sync::Arc::new(
        plain_rs::features::prefs::Prefs::load(&directory.path().join("prefs.json")).unwrap(),
    );
    prefs.set("remote_access", true).unwrap();
    let core = crate::server::ContentServer::start(directory.path(), &token, prefs).unwrap();
    let state = core.runtime_state();
    let client_id = state.native_client_id().unwrap();
    let key = plain_libs::utils::base64::base64_decode(&core.runtime_state().token);
    let data = vec![42; MAX_UPLOAD_WRITE_BYTES * 3 + 19];
    let info = plain_libs::serde_json::json!({"fileId":"fixture","index":0,"size":data.len()});
    let response = multipart_upload(
        &core,
        "/upload_chunk",
        &client_id,
        Some(&token),
        &key,
        info,
        &data,
        false,
    )
    .await;
    assert_eq!(response.status(), 201);
    let path = plain_rs::features::files::uploads::chunk_path(
        state.upload_chunks.directory(),
        "fixture",
        0,
    )
    .unwrap();
    assert_eq!(std::fs::read(path).unwrap(), data);
    assert_eq!(state.upload_chunks.directory(), state.cache.root().join("uploads"));
    assert!(!directory.path().join("uploads").exists());
    let info = plain_libs::serde_json::json!({"fileId":"fixture","index":0,"size":20});
    let response = multipart_upload(
        &core,
        "/upload_chunk",
        &client_id,
        Some(&token),
        &key,
        info,
        b"short",
        false,
    )
    .await;
    assert_eq!(response.status(), 400);
    assert_eq!(
        state.upload_chunks.list("fixture").await.unwrap(),
        vec![plain_rs::features::files::uploads::UploadedChunk { index: 0, size_bytes: data.len() as u64 }]
    );
    let response = multipart_upload(
        &core,
        "/upload_chunk",
        &client_id,
        Some(&token),
        &key,
        plain_libs::serde_json::json!({"fileId":"empty","index":0,"size":0}),
        b"",
        false,
    )
    .await;
    assert_eq!(response.status(), 201);
    assert_eq!(response.text().await.unwrap(), "0:0");
    assert_eq!(
        state.upload_chunks.list("empty").await.unwrap(),
        vec![plain_rs::features::files::uploads::UploadedChunk { index: 0, size_bytes: 0 }]
    );
    assert_eq!(
        state.upload_chunks.list("fixture").await.unwrap(),
        vec![plain_rs::features::files::uploads::UploadedChunk { index: 0, size_bytes: data.len() as u64 }]
    );
    let completed_file = directory.path().join("completed.bin");
    std::fs::write(&completed_file, b"keep").unwrap();
    let legacy = directory.path().join("uploads/legacy/chunk_0");
    std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
    std::fs::write(&legacy, b"legacy").unwrap();
    assert!(plain_rs::infrastructure::cache::size(&state.cache).unwrap() >= data.len() as u64);
    plain_rs::infrastructure::cache::clear_application(&state).await.unwrap();
    assert!(state.upload_chunks.list("fixture").await.unwrap().is_empty());
    assert_eq!(std::fs::read(completed_file).unwrap(), b"keep");
    assert_eq!(std::fs::read(legacy).unwrap(), b"legacy");
    core.shutdown().await;
}
