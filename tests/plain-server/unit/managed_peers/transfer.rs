use crate::{native::uploads::fixture::Fixture, test_support::schema::completed_file_task};
use plain_libs::serde_json::{Value, json};
use std::{fs, path::Path};

async fn run(f: &Fixture, action: &str, source: &Path, dst: &Path) -> Value {
    let native = f.local.native_graphql().unwrap();
    let request = plain_graphql::Request::new(format!("mutation($src:[String!]!,$dstDir:String!,$peer:ID!){{{action}(src:$src,dstDir:$dstDir,dstPeerId:$peer){{id status error completedPaths}}}}"))
        .variables(plain_graphql::Variables::from_json(json!({"src":[source],"dstDir":dst,"peer":f.peer.id})));
    let response = native.execute(request).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let state = f.local.runtime_state();
    completed_file_task(
        &state.files,
        &state.events,
        native.client_id(),
        &response.data.into_json().unwrap()[action],
    )
    .await
}

#[tokio::test]
async fn managed_transfer_preserves_folders_and_verifies_moves() {
    let f = Fixture::new().await;
    let source = f.root.path().join("source");
    let dst = f.root.path().join("target");
    fs::create_dir_all(source.join("nested/empty")).unwrap();
    fs::create_dir(&dst).unwrap();
    let bytes = vec![32u8; 524301];
    fs::write(source.join("nested/file.bin"), &bytes).unwrap();
    fs::write(source.join("zero"), []).unwrap();
    let task = run(&f, "copyFiles", &source, &dst).await;
    assert_eq!(task["status"], "DONE", "{task}");
    assert!(source.exists());
    assert!(dst.join("source/nested/empty").is_dir());
    assert_eq!(fs::read(dst.join("source/nested/file.bin")).unwrap(), bytes);
    let task = run(&f, "moveFiles", &source, &dst).await;
    assert_eq!(task["status"], "DONE", "{task}");
    assert_eq!(task["completedPaths"], json!([source]));
    assert!(!source.exists());
    assert_eq!(
        fs::read(dst.join("source/nested/file (1).bin")).unwrap(),
        bytes
    );
    f.stop().await;
}

#[tokio::test]
async fn managed_transfer_keeps_source_on_destination_failure() {
    let f = Fixture::new().await;
    let source = f.root.path().join("source");
    let dst = f.root.path().join("not-a-directory");
    fs::write(&source, b"original").unwrap();
    fs::write(&dst, b"unrelated").unwrap();
    let task = run(&f, "moveFiles", &source, &dst).await;
    assert_eq!(task["status"], "ERROR", "{task}");
    assert_eq!(fs::read(&source).unwrap(), b"original");
    assert_eq!(fs::read(&dst).unwrap(), b"unrelated");
    f.stop().await;
}
