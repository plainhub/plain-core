use super::*;

#[tokio::test]
async fn checked_listing_preserves_order_pagination_and_missing_directory_errors() {
    let temp = crate::temporary::tempdir().unwrap();
    std::fs::create_dir(temp.path().join("z-dir")).unwrap();
    std::fs::write(temp.path().join("a.txt"), b"synthetic").unwrap();
    std::fs::write(temp.path().join(".hidden"), b"synthetic").unwrap();
    let entries = list_dir_paged(temp.path(), false, 0, 10, SortBy::NameAsc)
        .await
        .unwrap();
    assert!(entries[0].is_dir);
    assert!(entries[1].path.ends_with("a.txt"));
    assert_eq!(entries.len(), 2);
    assert_eq!(
        list_dir_paged(temp.path(), false, 1, 1, SortBy::NameAsc)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        list_dir_paged(&temp.path().join("absent"), false, 0, 10, SortBy::NameAsc)
            .await
            .is_err()
    );
    assert!(
        list_dir(temp.path().join("a.txt").as_path(), true)
            .await
            .is_err()
    );
}
#[tokio::test]
async fn real_copy_and_move_preserve_existing_destination_and_return_actual_path() {
    let temp = crate::temporary::tempdir().unwrap();
    let source = temp.path().join("synthetic.bin");
    let destination = temp.path().join("out");
    std::fs::write(&source, b"source").unwrap();
    std::fs::create_dir(&destination).unwrap();
    std::fs::write(destination.join("synthetic.bin"), b"existing").unwrap();
    let copy = copy_path(&source, &destination, false).await.unwrap();
    assert_eq!(copy, destination.join("synthetic (1).bin"));
    assert_eq!(std::fs::read(&copy).unwrap(), b"source");
    assert_eq!(
        std::fs::read(destination.join("synthetic.bin")).unwrap(),
        b"existing"
    );
    let moved = move_path(&source, &destination, false).await.unwrap();
    assert_eq!(moved, destination.join("synthetic (2).bin"));
    assert_eq!(std::fs::read(&moved).unwrap(), b"source");
    assert!(!source.exists());
    let free = temp.path().join("free.bin");
    std::fs::write(&free, b"free").unwrap();
    assert_eq!(
        move_path(&free, &destination, false).await.unwrap(),
        destination.join("free.bin")
    );
}
#[tokio::test]
async fn interrupted_copy_never_publishes_partial_bytes() {
    for overwrite in [false, true] {
        let dir = crate::temporary::tempdir().unwrap();
        let source = dir.path().join("source");
        let target = dir.path().join("target");
        let data = vec![42; 256 * 1024];
        std::fs::write(&source, &data).unwrap();
        if overwrite {
            std::fs::write(&target, b"original").unwrap();
        }
        let interrupt = |_, _| Err(std::io::Error::other("interrupted"));
        let error = copy_path_with_progress(&source, &target, overwrite, Some(&interrupt))
            .await
            .unwrap_err();
        assert_eq!(error.to_string(), "interrupted");
        assert_eq!(std::fs::read(&source).unwrap(), data);
        if overwrite {
            assert_eq!(std::fs::read(&target).unwrap(), b"original");
        }
        assert_eq!(
            std::fs::read_dir(dir.path()).unwrap().count(),
            1 + usize::from(overwrite)
        );
        copy_path(&source, &target, overwrite).await.unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), data);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}

#[tokio::test]
async fn concurrent_destination_creation_prevents_move_and_preserves_source() {
    let dir = crate::temporary::tempdir().unwrap();
    let source = dir.path().join("source");
    let target = dir.path().join("target");
    std::fs::write(&source, b"source").unwrap();
    let other = target.clone();
    let compete = move |_, _| std::fs::write(&other, b"other");
    let error = copy_and_remove(&source, &target, false, Some(&compete))
        .await
        .unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists);
    assert_eq!(std::fs::read(source).unwrap(), b"source");
    assert_eq!(std::fs::read(target).unwrap(), b"other");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[tokio::test]
async fn shortened_source_cannot_replace_destination() {
    let dir = crate::temporary::tempdir().unwrap();
    let source = dir.path().join("source");
    let target = dir.path().join("target");
    std::fs::write(&source, vec![42; 256 * 1024]).unwrap();
    std::fs::write(&target, b"original").unwrap();
    let input = std::fs::File::options().write(true).open(&source).unwrap();
    let shorten = move |_, _| input.set_len(0);
    assert!(copy_and_remove(&source, &target, true, Some(&shorten)).await.is_err());
    assert!(source.exists());
    assert_eq!(std::fs::read(target).unwrap(), b"original");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[tokio::test]
async fn cross_device_pipeline_streams_a_complete_file_and_removes_source() {
    let temp = crate::temporary::tempdir().unwrap();
    let source = temp.path().join("source");
    let destination = temp.path().join("destination");
    let mut file = std::fs::File::create(&source).unwrap();
    std::io::Write::write_all(&mut file, &vec![42; 2 * 1024 * 1024]).unwrap();
    drop(file);
    copy_and_remove(&source, &destination, false, None).await.unwrap();
    assert!(!source.exists());
    assert_eq!(
        std::fs::read(&destination).unwrap(),
        vec![42; 2 * 1024 * 1024]
    );
}
#[tokio::test]
async fn failed_copy_keeps_source_and_existing_destination() {
    let temp = crate::temporary::tempdir().unwrap();
    let source = temp.path().join("source");
    let destination = temp.path().join("destination");
    std::fs::write(&source, b"source").unwrap();
    std::fs::write(&destination, b"existing").unwrap();
    assert!(copy_and_remove(&source, &destination, false, None).await.is_err());
    assert_eq!(std::fs::read(source).unwrap(), b"source");
    assert_eq!(std::fs::read(destination).unwrap(), b"existing");
}
#[cfg(unix)]
#[tokio::test]
async fn source_hardlink_or_symlink_directory_alias_cannot_be_overwritten() {
    let temp = crate::temporary::tempdir().unwrap();
    let source = temp.path().join("source");
    let alias = temp.path().join("alias");
    std::fs::write(&source, b"source").unwrap();
    std::fs::hard_link(&source, &alias).unwrap();
    assert!(copy_path(&source, &alias, true).await.is_err());
    assert_eq!(std::fs::read(&source).unwrap(), b"source");
    let directory = temp.path().join("directory");
    std::fs::create_dir(&directory).unwrap();
    let link = temp.path().join("link");
    std::os::unix::fs::symlink(&directory, &link).unwrap();
    assert!(
        copy_path(&directory, &link.join("nested"), false)
            .await
            .is_err()
    );
    assert!(!directory.join("nested").exists());
    let copied = copy_path(&directory, &temp.path().join("new/empty"), false)
        .await
        .unwrap();
    assert!(copied.is_dir());
}
#[cfg(unix)]
#[tokio::test]
async fn atomic_no_replace_does_not_clobber_an_existing_file_or_directory() {
    let temp = crate::temporary::tempdir().unwrap();
    for directory in [false, true] {
        let source = temp.path().join(if directory {
            "source-dir"
        } else {
            "source-file"
        });
        let destination = temp
            .path()
            .join(if directory { "dest-dir" } else { "dest-file" });
        if directory {
            std::fs::create_dir(&source).unwrap();
            std::fs::create_dir(&destination).unwrap();
        } else {
            std::fs::write(&source, b"source").unwrap();
            std::fs::write(&destination, b"existing").unwrap();
        }
        assert_eq!(
            rename::no_replace(&source, &destination)
                .unwrap_err()
                .kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert!(source.exists());
        if !directory {
            assert_eq!(std::fs::read(&destination).unwrap(), b"existing");
        }
    }
}

#[cfg(unix)]
#[test]
fn unique_names_preserve_dangling_links_and_surface_non_directory_ancestors() {
    let temp = crate::temporary::tempdir().unwrap();
    let target = temp.path().join("dangling");
    std::os::unix::fs::symlink(temp.path().join("absent"), &target).unwrap();
    assert_eq!(
        crate::utils::unique_path::unique_sibling(&target).unwrap(),
        temp.path().join("dangling (1)")
    );
    let blocking = temp.path().join("blocking");
    std::fs::write(&blocking, b"synthetic").unwrap();
    assert!(crate::utils::unique_path::unique_sibling(&blocking.join("child")).is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn copying_a_dangling_symlink_preserves_the_link_itself() {
    let temp = crate::temporary::tempdir().unwrap();
    let source = temp.path().join("source-link");
    let missing = temp.path().join("missing-target");
    std::os::unix::fs::symlink(&missing, &source).unwrap();
    let destination = copy_path(&source, &temp.path().join("destination-link"), false)
        .await
        .unwrap();
    assert_eq!(std::fs::read_link(destination).unwrap(), missing);
    assert!(
        std::fs::symlink_metadata(source)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[tokio::test]
async fn rename_preserves_existing_targets_and_only_changes_a_leaf_name() {
    let temp = crate::temporary::tempdir().unwrap();
    let source = temp.path().join("source");
    let destination = temp.path().join("destination");
    std::fs::write(&source, b"source").unwrap();
    std::fs::write(&destination, b"existing").unwrap();
    assert!(rename(&source, &destination).await.is_err());
    assert_eq!(std::fs::read(&source).unwrap(), b"source");
    assert_eq!(std::fs::read(&destination).unwrap(), b"existing");
    let renamed = temp.path().join("renamed");
    rename(&source, &renamed).await.unwrap();
    assert!(!source.exists());
    assert_eq!(std::fs::read(renamed).unwrap(), b"source");
}

#[test]
fn directory_counts_work_on_host_platform() {
    let dir = crate::temporary::tempdir().unwrap();
    std::fs::write(dir.path().join("visible.txt"), b"a").unwrap();
    std::fs::write(dir.path().join(".hidden.txt"), b"b").unwrap();
    assert_eq!(count_dir_entries(dir.path(), false).unwrap(), 1);
    assert_eq!(count_dir_entries(dir.path(), true).unwrap(), 2);
    assert_eq!(count_dir_entries_fast(dir.path(), 10).unwrap(), 2);
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn macos_hidden_entries_follow_system_flags_in_lists_counts_and_search() {
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn lchflags(path: *const libc::c_char, flags: u32) -> libc::c_int;
    }
    let directory = crate::temporary::tempdir().unwrap();
    let root = directory.path();
    for name in ["visible-dir", "hidden-dir"] {
        std::fs::create_dir(root.join(name)).unwrap();
        std::fs::write(root.join(name).join("needle.txt"), b"fixture").unwrap();
    }
    for name in ["visible.txt", "hidden.txt", ".dot"] {
        std::fs::write(root.join(name), b"fixture").unwrap();
    }
    std::os::unix::fs::symlink("hidden.txt", root.join("visible-link")).unwrap();
    std::os::unix::fs::symlink("visible.txt", root.join("hidden-link")).unwrap();
    for name in ["hidden-dir", "hidden.txt", "hidden-link"] {
        let path = std::ffi::CString::new(root.join(name).as_os_str().as_bytes()).unwrap();
        assert_eq!(unsafe { lchflags(path.as_ptr(), libc::UF_HIDDEN) }, 0);
    }
    assert_eq!(list_dir(root, false).await.unwrap().len(), 3);
    assert_eq!(
        list_dir_paged(root, false, 0, 100, SortBy::NameAsc)
            .await
            .unwrap()
            .len(),
        3
    );
    assert_eq!(count_dir_entries(root, false).unwrap(), 3);
    assert_eq!(list_dir(root, true).await.unwrap().len(), 7);
    assert_eq!(count_dir_entries(root, true).unwrap(), 7);
    let search = |path: &Path, query: &str| {
        browse::Request {
            root: path.to_string_lossy().into_owned(),
            query: query.into(),
            sort_by: SortBy::NameAsc,
            offset: 0,
            limit: None,
            count_only: false,
            count_children: true,
        }
        .plan()
        .unwrap()
        .execute()
        .unwrap()
    };
    assert_eq!(search(root, "needle").count, 1);
    assert_eq!(search(root, "needle show_hidden:true").count, 2);
    assert_eq!(search(&root.join("hidden-dir"), "").count, 1);
}

#[cfg(target_os = "linux")]
#[test]
fn directory_open_preserves_directory_only_and_not_found_errors() {
    let tmp = crate::temporary::tempdir().unwrap();
    let file = tmp.path().join("entry");
    assert_eq!(
        open_dir(&file).unwrap_err().raw_os_error(),
        Some(libc::ENOENT)
    );
    std::fs::write(&file, b"data").unwrap();
    assert_eq!(
        open_dir(&file).unwrap_err().raw_os_error(),
        Some(libc::ENOTDIR)
    );
    assert!(
        std::fs::File::from(open_dir(tmp.path()).unwrap())
            .metadata()
            .unwrap()
            .is_dir()
    );
}
