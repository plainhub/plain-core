use super::{Mount, Result, containing_mount_ref};
use std::path::{Path, PathBuf};

/// Project only the filesystem trees already exposed by the Flatpak package.
/// Runtime mounts (/, /usr, /app, /dev, etc.) are not storage choices.
pub struct Storage {
    roots: Vec<PathBuf>,
}

impl Storage {
    pub(super) fn detect() -> Option<&'static Self> {
        static STORAGE: std::sync::OnceLock<Option<Storage>> = std::sync::OnceLock::new();
        STORAGE
            .get_or_init(|| {
                if !cfg!(target_os = "linux") || !Path::new("/.flatpak-info").is_file() {
                    return None;
                }
                let home = PathBuf::from(std::env::var_os("HOME")?);
                if !home.is_absolute() {
                    return None;
                }
                let home = home.canonicalize().ok()?;
                (home != Path::new("/")).then(|| Self::new(home))
            })
            .as_ref()
    }

    pub(super) fn new(home: PathBuf) -> Self {
        Self {
            roots: vec![home, "/media".into(), "/run/media".into(), "/mnt".into()],
        }
    }

    fn grant(&self, path: &Path) -> Option<&Path> {
        self.roots
            .iter()
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.components().count())
            .map(PathBuf::as_path)
    }

    /// The sandbox can expose a subdirectory of a mount as a new root.
    /// Keep the real filesystem-relative root in the identity, not the alias.
    pub(super) fn project(&self, mount: &Mount, path: &Path) -> Option<Mount> {
        let grant = self.grant(path)?;
        let mut item = mount.clone();
        if !item.path.starts_with(grant) {
            let relative = grant.strip_prefix(&item.path).ok()?;
            item.root = Path::new(&item.root).join(relative).to_str()?.to_owned();
            item.path = grant.into();
        }
        Some(item)
    }

    pub(super) fn select(
        &self,
        mounts: &[Mount],
        is_directory: impl Fn(&Path) -> bool,
        has_entries: impl Fn(&Path, &[Mount]) -> bool,
    ) -> Vec<Mount> {
        let mut paths = self.roots.clone();
        paths.extend(mounts.iter().filter_map(|mount| {
            let grant = self.grant(&mount.path)?;
            let relative = mount.path.strip_prefix(grant).ok()?;
            // Do not present Flatpak private app-data/config overrides as drives.
            relative
                .iter()
                .all(|part| !part.to_string_lossy().starts_with('.'))
                .then(|| mount.path.clone())
        }));
        let mut seen = std::collections::HashSet::new();
        paths
            .into_iter()
            .filter(|path| seen.insert(path.clone()) && is_directory(path))
            .filter_map(|path| {
                let mount = containing_mount_ref(&path, mounts).ok()?;
                // Avoid empty placeholder directories on the sandbox root tmpfs.
                if path != self.roots[0]
                    && !mount.path.starts_with(&path)
                    && !has_entries(&path, mounts)
                {
                    return None;
                }
                self.project(mount, &path)
            })
            .collect()
    }
}

pub(super) fn registry_hidden(directory: &Path) -> bool {
    std::fs::read_dir(directory).is_err_and(|error| {
        matches!(
            error.kind(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::PermissionDenied
        )
    })
}

/// Only accept filesystem IDs backed by a persistent on-disk identifier.
/// Linux XFS, FAT and exFAT statfs expose a device number instead; that can
/// be reused by a different disk and must never become a substitute UUID.
pub(super) fn intrinsic_fsid(
    mount: &Mount,
    read: impl FnOnce(&Path) -> Result<Option<[u32; 2]>>,
) -> Result<Option<String>> {
    if !matches!(
        mount.fs_type.as_str(),
        "ext2" | "ext3" | "ext4" | "btrfs" | "ntfs3"
    ) {
        return Ok(None);
    }
    Ok(read(&mount.path)?
        .filter(|id| *id != [0, 0])
        .map(|[high, low]| format!("FLATPAK:FSID:{}:{high:08x}{low:08x}", mount.fs_type)))
}

#[cfg(target_os = "linux")]
pub(super) fn filesystem_id(path: &Path) -> Result<Option<[u32; 2]>> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes())?;
    let mut info = std::mem::MaybeUninit::<libc::statfs>::uninit();
    if unsafe { libc::statfs(path.as_ptr(), info.as_mut_ptr()) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    let info = unsafe { info.assume_init() };
    // Linux fsid_t has two C int members. libc keeps those members private.
    Ok(Some(unsafe {
        std::mem::transmute::<libc::fsid_t, [u32; 2]>(info.f_fsid)
    }))
}

#[cfg(not(target_os = "linux"))]
pub(super) fn filesystem_id(_: &Path) -> Result<Option<[u32; 2]>> {
    Ok(None)
}
