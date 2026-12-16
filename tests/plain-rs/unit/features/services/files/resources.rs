use super::*;
use std::sync::Arc;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[tokio::test]
async fn native_app_paths_and_format_helpers_are_direct_and_do_not_restore_retired_commands() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let host = Arc::new(Host::default());
    let (_generation, mut requests) = host.connect();
    let db =
        Arc::new(crate::infrastructure::db::Db::open(&directory.path().join("plain.db")).unwrap());
    let path = crate::features::services::files::references::resolve(
        db.clone(),
        directory.path().to_path_buf(),
        "app://nested/file.txt",
    )
    .unwrap();
    assert_eq!(Path::new(&path), directory.path().join("nested/file.txt"));
    assert!(
        crate::features::services::files::references::resolve(
            db,
            directory.path().to_path_buf(),
            "app://../escape"
        )
        .is_err()
    );
    assert_eq!(
        read(&host, "mime", "photo.jpg", json!({})).await.unwrap(),
        Value::String("image/jpeg".into())
    );
    assert_eq!(
        read(&host, "decodePng", "/missing/photo.jpg", json!({}))
            .await
            .unwrap(),
        Value::Bool(false)
    );
    assert!(native("appDir", "", json!({})).await.is_err());
    assert!(native("zipExtract", "", json!({})).await.is_err());
    assert!(native("unknown", "", json!({})).await.is_err());
    assert!(requests.try_recv().is_err());
}

#[tokio::test]
async fn ordinary_mime_queries_are_portable_and_do_not_request_sdk_metadata() {
    let host = Host::default();
    let (_generation, mut requests) = host.connect();
    assert_eq!(
        read(&host, "mime", "track.MP3", json!({})).await.unwrap(),
        Value::String("audio/mpeg".into())
    );
    assert!(requests.try_recv().is_err());
}

#[tokio::test]
async fn opaque_mime_queries_use_the_existing_resource_primitive_on_every_platform() {
    let host = Arc::new(Host::default());
    let (generation, mut requests) = host.connect();
    let lookup = {
        let host = host.clone();
        tokio::spawn(async move { read(&host, "mime", "content://fixture/123", json!({})).await })
    };
    let request = requests.recv().await.unwrap();
    assert_eq!(request["method"], "systemFileResource");
    assert_eq!(
        request["params"],
        json!({"operation":"mime","path":"content://fixture/123","params":{}})
    );
    host.reply(
        generation,
        json!({"id":request["id"],"result":"video/3gpp"}),
    )
    .unwrap();
    assert_eq!(lookup.await.unwrap().unwrap(), json!("video/3gpp"));
    assert!(requests.try_recv().is_err());
}

#[tokio::test]
async fn probe_reads_avi_video_fourcc_in_process() {
    fn chunk(id: &[u8; 4], data: &[u8]) -> Vec<u8> {
        [id.as_slice(), &(data.len() as u32).to_le_bytes(), data].concat()
    }
    let mut stream = [0; 56];
    stream[..4].copy_from_slice(b"vids");
    let mut format = [0; 40];
    format[..4].copy_from_slice(&40u32.to_le_bytes());
    format[16..20].copy_from_slice(b"MJPG");
    let track = chunk(
        b"LIST",
        &[
            &b"strl"[..],
            &chunk(b"strh", &stream),
            &chunk(b"strf", &format),
        ]
        .concat(),
    );
    let header = chunk(
        b"LIST",
        &[&b"hdrl"[..], &chunk(b"avih", &[0; 56]), &track].concat(),
    );
    let dir = plain_libs::temporary::tempdir().unwrap();
    let path = dir.path().join("probe.avi");
    std::fs::write(&path, chunk(b"RIFF", &[&b"AVI "[..], &header].concat())).unwrap();
    assert_eq!(
        read(&Host::default(), "probe", path.to_str().unwrap(), json!({}))
            .await
            .unwrap(),
        json!("MJPG")
    );
}
