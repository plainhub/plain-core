use super::no_replace;
use std::path::PathBuf;

fn test_dir() -> PathBuf {
    std::env::var_os("PLAIN_SHARED_STORAGE_TEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
}

#[test]
fn no_replace_renames_and_keeps_existing_destination() {
    let dir = test_dir();
    let id = std::process::id();
    let source = dir.join(format!(".plain-no-replace-{id}-source"));
    let destination = dir.join(format!(".plain-no-replace-{id}-destination"));
    let existing = dir.join(format!(".plain-no-replace-{id}-existing"));
    std::fs::write(&source, b"source").unwrap();
    no_replace(&source, &destination).expect("rename to a free destination");
    assert!(!source.exists());
    assert_eq!(std::fs::read(&destination).unwrap(), b"source");

    std::fs::write(&existing, b"existing").unwrap();
    let error = no_replace(&destination, &existing).unwrap_err();
    assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists, "{error}");
    assert_eq!(std::fs::read(&destination).unwrap(), b"source");
    assert_eq!(std::fs::read(&existing).unwrap(), b"existing");
    std::fs::remove_file(destination).unwrap();
    std::fs::remove_file(existing).unwrap();
}

#[test]
#[cfg(unix)]
fn fallback_reserves_the_destination_before_publishing() {
    let src = test_dir().join(format!(".plain-fallback-{}-source", std::process::id()));
    let dst = src.with_extension("target");
    std::fs::write(&src, b"source").unwrap();
    super::rename_reserved(&src, &dst, |from, to| {
        let competing = std::fs::File::create_new(to).unwrap_err();
        assert_eq!(competing.kind(), std::io::ErrorKind::AlreadyExists);
        std::fs::rename(from, to)
    }).unwrap();
    assert_eq!(std::fs::read(&dst).unwrap(), b"source");
    std::fs::remove_file(dst).unwrap();
}

#[test]
#[cfg(unix)]
fn failed_publication_releases_only_the_reserved_name() {
    for directory in [false, true] {
        let src = test_dir().join(format!(".plain-release-{}-source", std::process::id()));
        let dst = src.with_extension("target");
        if directory {
            std::fs::create_dir(&src).unwrap();
        } else {
            std::fs::write(&src, b"keep").unwrap();
        }
        let error = super::rename_reserved(&src, &dst, |_, _| Err(std::io::ErrorKind::PermissionDenied.into())).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(!dst.exists());
        super::rename_reserved(&src, &dst, |from, to| std::fs::rename(from, to)).unwrap();
        assert!(!src.exists());
        if directory {
            std::fs::remove_dir(dst).unwrap();
        } else {
            assert_eq!(std::fs::read(&dst).unwrap(), b"keep");
            std::fs::remove_file(dst).unwrap();
        }
    }
}
