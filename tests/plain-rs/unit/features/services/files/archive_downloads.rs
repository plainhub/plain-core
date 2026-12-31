use super::*;

static NEXT_STAGING: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[test]
fn zip_relative_paths_split_into_archive_and_prefix() {
    let dir = std::env::temp_dir().join(format!("plain_zip_path_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let archive = dir.join("pack.zip");
    std::fs::write(&archive, b"PK").unwrap();

    let (file, inner) = split_zip_path(&format!("{}!zip!/sub/deep", archive.display())).unwrap();
    assert_eq!(file, archive);
    assert_eq!(inner, "sub/deep");

    // A bare archive path is a plain file, exactly like `isZipPath` in the
    // Kotlin helper — only the explicit marker makes it a virtual path.
    assert!(split_zip_path(&archive.display().to_string()).is_none());
    let (file, inner) = split_zip_path(&format!("{}!zip!/", archive.display())).unwrap();
    assert_eq!(file, archive);
    assert_eq!(inner, "", "the archive root is an empty prefix");

    // A path that is not an existing archive is not a virtual path at all.
    assert!(split_zip_path(&format!("{}!zip!/x", dir.join("missing.zip").display())).is_none());
    assert!(split_zip_path(&dir.display().to_string()).is_none());
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn directory_walks_are_prefixed_and_recursive() {
    let dir = std::env::temp_dir().join(format!("plain_zip_walk_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("nested")).unwrap();
    std::fs::write(dir.join("top.txt"), b"a").unwrap();
    std::fs::write(dir.join("nested/inner.txt"), b"b").unwrap();
    let mut items = Vec::new();
    walk_directory(&dir, "bundle", &mut items).unwrap();
    let mut names: Vec<String> = items.iter().map(|(_, name)| name.clone()).collect();
    names.sort();
    assert_eq!(names, vec!["bundle/nested/inner.txt", "bundle/top.txt"]);
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn zip_files_requests_default_every_field() {
    let request: ZipFilesRequest = plain_libs::serde_json::from_str("{}").unwrap();
    assert!(request.r#type.is_empty());
    assert!(request.query.is_empty());
    assert!(request.id.is_empty());
    assert!(request.name.is_empty());
}

fn write_archive(path: &Path, files: &[(&str, &[u8])]) {
    let mut writer = plain_libs::zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = plain_libs::zip::write::SimpleFileOptions::default()
        .compression_method(plain_libs::zip::CompressionMethod::Deflated);
    for (name, body) in files {
        writer.start_file(*name, options).unwrap();
        writer.write_all(body).unwrap();
    }
    writer.finish().unwrap();
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "plain_zip_test_{}_{}_{}",
        name,
        std::process::id(),
        NEXT_STAGING.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn every_request_stages_into_its_own_directory() {
    let cache = plain_libs::temporary::tempdir().unwrap();
    let first = Staging::create(cache.path()).unwrap();
    let second = Staging::create(cache.path()).unwrap();
    assert_eq!(first.directory.path().parent(), Some(cache.path()));
    assert_eq!(second.directory.path().parent(), Some(cache.path()));
    assert_ne!(
        first.directory.path(),
        second.directory.path(),
        "two requests must not share one staging directory"
    );

    std::fs::write(first.entry_path(0), b"first").unwrap();
    std::fs::write(second.entry_path(0), b"second").unwrap();

    assert_eq!(std::fs::read(first.entry_path(0)).unwrap(), b"first");
    assert_eq!(
        std::fs::read(second.entry_path(0)).unwrap(),
        b"second",
        "a concurrent zip must not overwrite another request's entry"
    );
}

#[test]
fn a_request_with_many_entries_keeps_them_apart() {
    let cache = plain_libs::temporary::tempdir().unwrap();
    let staging = Staging::create(cache.path()).unwrap();
    std::fs::write(staging.entry_path(0), b"one").unwrap();
    std::fs::write(staging.entry_path(1), b"two").unwrap();

    assert_ne!(staging.entry_path(0), staging.entry_path(1));
    assert_eq!(std::fs::read(staging.entry_path(1)).unwrap(), b"two");
}

#[test]
fn staged_entries_disappear_when_the_request_ends() {
    let cache = plain_libs::temporary::tempdir().unwrap();
    let staging = Staging::create(cache.path()).unwrap();
    std::fs::write(staging.entry_path(0), b"payload").unwrap();
    let directory = staging.directory.path().to_owned();
    assert!(directory.is_dir());

    drop(staging);

    assert!(
        !directory.exists(),
        "the staging directory outlived the request"
    );
}

#[test]
fn archive_entries_are_extracted_into_the_request_directory() {
    let dir = scratch("extract");
    let archive = dir.join("pack.zip");
    write_archive(&archive, &[("a.txt", b"alpha"), ("sub/b.txt", b"beta")]);
    let cache = plain_libs::temporary::tempdir().unwrap();
    let staging = Staging::create(cache.path()).unwrap();
    let mut items = Vec::new();

    collect_archive_entries(&archive, "", &staging, &mut items).unwrap();

    assert_eq!(items.len(), 2);
    let mut names: Vec<String> = items.iter().map(|(_, name)| name.clone()).collect();
    names.sort();
    assert_eq!(names, vec!["a.txt", "sub/b.txt"]);
    for (path, _) in &items {
        assert_eq!(
            path.parent(),
            Some(staging.directory.path()),
            "entries must live inside this request's staging directory"
        );
        assert!(path.is_file());
    }
    assert_eq!(std::fs::read(&items[0].0).unwrap(), b"alpha");
    assert_eq!(std::fs::read(&items[1].0).unwrap(), b"beta");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn an_unreadable_archive_leaves_no_staged_files_behind() {
    let dir = scratch("broken");
    let archive = dir.join("broken.zip");
    std::fs::write(&archive, b"not a zip at all").unwrap();
    let cache = plain_libs::temporary::tempdir().unwrap();
    let staging = Staging::create(cache.path()).unwrap();
    let directory = staging.directory.path().to_owned();
    let mut items = Vec::new();

    let failed = collect_archive_entries(&archive, "", &staging, &mut items).is_err();

    assert!(failed);
    assert!(items.is_empty());
    drop(staging);
    assert!(
        !directory.exists(),
        "a failed request must not leave staging files behind"
    );
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn attachment_archive_batches_ids_and_keeps_requested_order() {
    let db = crate::infrastructure::db::Db::open(Path::new(":memory:")).unwrap();
    db.with_conn(|c|c.execute_batch("INSERT INTO app_files VALUES ('a',1,'text/plain','a.txt',1,'h','t','t'),('b',1,'text/plain','b.txt',1,'h','t','t')")).unwrap();
    let run = |selection| db.count_sql(|| app_file_entries(&db,Path::new("/fixture"),selection).unwrap());
    let (_,one)=run("ids:a.txt");
    let (files,many)=run("ids:b.txt,missing,a.txt,b.txt");
    assert_eq!(files.iter().map(|(path,_)|path.file_name().unwrap().to_str().unwrap()).collect::<Vec<_>>(),["b.txt","a.txt","b.txt"]);
    assert_eq!(one,many);
}

#[test]
fn directory_download_rejects_the_first_file_beyond_the_limit() {
    let root = plain_libs::temporary::tempdir().unwrap();
    std::fs::write(root.path().join("last"), b"data").unwrap();
    let mut items = vec![(PathBuf::new(), String::new()); MAX_ENTRIES - 1];
    walk_directory(root.path(), "", &mut items).unwrap();
    assert_eq!(items.len(), MAX_ENTRIES);
    let error = walk_directory(root.path(), "", &mut items).unwrap_err();
    assert!(matches!(error, Error::Invalid(message) if message.contains("100000")));
}

#[test]
fn nested_archive_download_rejects_overflow_before_staging_an_extra_file() {
    let root = plain_libs::temporary::tempdir().unwrap();
    let archive = root.path().join("source.zip");
    write_archive(&archive, &[("folder/last", b"a"), ("folder/extra", b"b")]);
    let staging = Staging::create(root.path()).unwrap();
    let mut items = vec![(PathBuf::new(), String::new()); MAX_ENTRIES - 1];
    let error = collect_archive_entries(&archive, "folder", &staging, &mut items).unwrap_err();
    assert!(matches!(error, Error::Invalid(message) if message.contains("100000")));
    assert_eq!(items.len(), MAX_ENTRIES);
    assert!(!staging.entry_path(MAX_ENTRIES).exists());
}

#[test]
fn chat_cost_archive_batches_selected_attachment_names() {
    use crate::infrastructure::db::{DChat, Db};
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let db = Db::open(Path::new(":memory:")).unwrap();
    db.with_conn(|c| c.execute(
        "INSERT INTO app_files VALUES
         ('a',1,'image/jpeg','files/a.jpg',1,'','2026-01-01','2026-01-01'),
         ('c',1,'image/jpeg','files/c.jpg',1,'','2026-01-01','2026-01-01')", []
    )).unwrap();
    let read = |query: &str| {
        let count = Arc::new(AtomicUsize::new(0));
        let steps = count.clone();
        db.with_conn(|c| {
            c.progress_handler(
                1,
                Some(move || {
                    steps.fetch_add(1, Ordering::Relaxed);
                    false
                }),
            )
        })
        .unwrap();
        let rows = app_file_entries(&db, Path::new("fixture"), query).unwrap();
        db.with_conn(|c| c.progress_handler(0, None::<fn() -> bool>))
            .unwrap();
        (rows, count.load(Ordering::Relaxed))
    };
    let chat = DChat::new(
        "me",
        "local",
        "",
        r#"{"value":{"items":[{"attachment":{"uri":"fid:a.jpg","fileName":"selected.jpg"}},{"attachment":{"uri":"fid:c","fileName":"third.jpg"}}]}}"#,
    );
    db.insert_chat(&chat).unwrap();
    for i in 0..512 {
        let mut unrelated = DChat::new(
            "me",
            "local",
            "",
            r#"{"value":{"items":[{"attachment":{"uri":"fid:b.jpg","fileName":"other.jpg"}}]}}"#,
        );
        unrelated.id = format!("other-{i}");
        db.insert_chat(&unrelated).unwrap();
    }
    let (one, single) = read("ids:a");
    let (both, batch) = read("ids:c,a");
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].1, "selected.jpg");
    assert_eq!(both.len(), 2);
    assert_eq!(both[0].1, "third.jpg");
    assert_eq!(both[1], one[0]);
    assert!(batch < single * 3 / 2, "{single} -> {batch}");
}
