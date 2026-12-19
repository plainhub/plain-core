use std::{io, path::Path};

#[cfg(unix)]
pub fn no_replace(src: &Path, dst: &Path) -> io::Result<()> {
    let src = std::ffi::CString::new(src.as_os_str().as_encoded_bytes())?;
    let dst = std::ffi::CString::new(dst.as_os_str().as_encoded_bytes())?;
    #[cfg(target_vendor = "apple")]
    let result = unsafe {
        libc::renameatx_np(
            libc::AT_FDCWD,
            src.as_ptr(),
            libc::AT_FDCWD,
            dst.as_ptr(),
            libc::RENAME_EXCL,
        ) as i64
    };
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let result = unsafe {
        libc::syscall(
            libc::SYS_renameat2,
            libc::AT_FDCWD,
            src.as_ptr(),
            libc::AT_FDCWD,
            dst.as_ptr(),
            libc::RENAME_NOREPLACE,
        ) as i64
    };
    #[cfg(not(any(target_vendor = "apple", target_os = "linux", target_os = "android")))]
    let result = {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "atomic no-replace rename unavailable",
        ));
    };
    if result == 0 {
        return Ok(())
    }
    let error = io::Error::last_os_error();
    // Android shared storage (FUSE) rejects renameat2 with RENAME_NOREPLACE
    // with EINVAL, and the copy fallback cannot publish there either because
    // hard links are denied. Fall back to a plain rename after checking that
    // the destination is free, like trash and restore already do.
    #[cfg(target_os = "android")]
    if error
        .raw_os_error()
        .is_some_and(|code| matches!(code, libc::ENOSYS | libc::EINVAL | libc::EOPNOTSUPP))
    {
        use std::os::unix::ffi::OsStrExt;
        return rename_if_destination_free(
            Path::new(std::ffi::OsStr::from_bytes(src.as_bytes())),
            Path::new(std::ffi::OsStr::from_bytes(dst.as_bytes())),
        );
    }
    Err(error)
}

/// `std::fs::rename` that refuses to replace an existing destination.
#[cfg(target_os = "android")]
fn rename_if_destination_free(src: &Path, dst: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(dst) {
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "rename destination exists",
            ));
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    std::fs::rename(src, dst)
}
#[cfg(windows)]
pub fn no_replace(src: &Path, dst: &Path) -> io::Result<()> {
    move_file_wide(&wide_path(src)?, &wide_path(dst)?, false)
}

#[cfg(windows)]
pub(crate) fn move_file_wide(src: &WidePath, dst: &WidePath, overwrite: bool) -> io::Result<()> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(src: *const u16, dst: *const u16, flags: u32) -> i32;
    }
    // SAFETY: both paths come from wide_path and are NUL-terminated.
    if unsafe { MoveFileExW(src.as_ptr(), dst.as_ptr(), u32::from(overwrite)) } != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(windows)]
pub(crate) struct WidePath(Vec<u16>);

#[cfg(windows)]
impl WidePath {
    pub(crate) fn as_ptr(&self) -> *const u16 {
        self.0.as_ptr()
    }
}

#[cfg(windows)]
pub(crate) fn wide_path(path: &Path) -> io::Result<WidePath> {
    use std::os::windows::ffi::OsStrExt;
    let mut encoded = path.as_os_str().encode_wide().collect::<Vec<_>>();
    if encoded.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path contains NUL",
        ));
    }
    encoded.push(0);
    Ok(WidePath(encoded))
}

#[cfg(all(test, target_os = "android"))]
mod tests {
    use super::no_replace;
    use std::path::PathBuf;

    /// Uses shared storage (FUSE) when `PLAIN_SHARED_STORAGE_TEST_DIR` is set,
    /// otherwise the process temp directory.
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
        for path in [&source, &destination, &existing] {
            let _ = std::fs::remove_file(path);
        }
        std::fs::write(&source, b"source").unwrap();
        no_replace(&source, &destination).expect("rename to a free destination");
        assert!(!source.exists());
        assert_eq!(std::fs::read(&destination).unwrap(), b"source");

        std::fs::write(&existing, b"existing").unwrap();
        let error = no_replace(&destination, &existing).unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::AlreadyExists, "{error}");
        assert_eq!(std::fs::read(&destination).unwrap(), b"source");
        assert_eq!(std::fs::read(&existing).unwrap(), b"existing");
        for path in [&source, &destination, &existing] {
            let _ = std::fs::remove_file(path);
        }
    }
}
