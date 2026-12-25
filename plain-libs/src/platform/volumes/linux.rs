use super::*;

mod flatpak;
use std::os::unix::fs::MetadataExt;

pub use super::mounts::Mount;
use super::mounts::parse;

pub fn mounts() -> Result<Vec<Mount>> {
    parse(&std::fs::read_to_string("/proc/self/mountinfo")?)
}

/// Only Flatpak uses namespace-specific storage choices. Native Linux retains
/// its normal block device discovery.
pub fn is_flatpak() -> bool {
    flatpak::Storage::detect().is_some()
}

pub fn flatpak_mounts() -> Result<Option<Vec<Mount>>> {
    let Some(storage) = flatpak::Storage::detect() else {
        return Ok(None);
    };
    Ok(Some(storage.select(
        &mounts()?,
        Path::is_dir,
        |path, mounts| {
            std::fs::read_dir(path).is_ok_and(|entries| {
                entries.flatten().any(|entry| {
                    !mounts
                        .iter()
                        .any(|mount| mount.path.starts_with(entry.path()))
                })
            })
        },
    )))
}

fn device_number(metadata: &std::fs::Metadata) -> String {
    let device = metadata.rdev() as libc::dev_t;
    format!("{}:{}", libc::major(device), libc::minor(device))
}

fn filesystem_uuid(mount: &Mount, directory: &Path) -> Result<Option<String>> {
    // Anonymous mount devices, such as Btrfs subvolumes, use the source block device number.
    let device = if mount.device.starts_with("0:") && mount.source.starts_with("/dev/") {
        match std::fs::metadata(&mount.source) {
            Ok(metadata) => device_number(&metadata),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        }
    } else {
        mount.device.clone()
    };
    let entries = match std::fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    for entry in entries {
        let entry = entry?;
        let metadata = match std::fs::metadata(entry.path()) {
            Ok(value) => value,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        if device_number(&metadata) == device {
            return Ok(Some(
                entry
                    .file_name()
                    .into_string()
                    .map_err(|_| crate::anyhow::anyhow!("Volume UUID is not UTF-8"))?,
            ));
        }
    }
    Ok(None)
}

pub(super) fn containing(path: &Path) -> Result<Volume> {
    containing_from_mounts(
        path,
        mounts()?,
        Path::new("/dev/disk/by-uuid"),
        Path::new("/proc/sys/kernel/random/boot_id"),
    )
}

pub(super) fn containing_from_mounts(
    path: &Path,
    mounts: Vec<Mount>,
    uuid_directory: &Path,
    boot_id: &Path,
) -> Result<Volume> {
    let storage = flatpak::Storage::detect();
    containing_in_namespace(
        path,
        &mounts,
        uuid_directory,
        boot_id,
        storage,
        flatpak::filesystem_id,
    )
}

fn containing_in_namespace(
    path: &Path,
    mounts: &[Mount],
    uuid_directory: &Path,
    boot_id: &Path,
    storage: Option<&flatpak::Storage>,
    fsid: impl FnOnce(&Path) -> Result<Option<[u32; 2]>>,
) -> Result<Volume> {
    let mount = containing_mount_ref(path, mounts)?.clone();
    #[cfg(target_os = "android")]
    if android_shared_mount(&mount) {
        return android_storage_volume(mount, path);
    }
    if let Some(projected) = storage.and_then(|storage| storage.project(&mount, path)) {
        return volume_in_namespace(projected, uuid_directory, boot_id, true, fsid);
    }
    volume(mount, uuid_directory, boot_id)
}

#[cfg(any(test, feature = "test-seams"))]
pub(super) fn containing_flatpak_fixture(
    path: &Path,
    mounts: Vec<Mount>,
    uuid_directory: &Path,
    boot_id: &Path,
    home: &Path,
    fsid: [u32; 2],
) -> Result<Volume> {
    let storage = flatpak::Storage::new(home.to_owned());
    containing_in_namespace(
        path,
        &mounts,
        uuid_directory,
        boot_id,
        Some(&storage),
        |_| Ok(Some(fsid)),
    )
}

fn containing_mount_ref<'a>(path: &Path, mounts: &'a [Mount]) -> Result<&'a Mount> {
    mounts
        .iter()
        .filter(|mount| path.starts_with(&mount.path))
        .max_by_key(|mount| mount.path.components().count())
        .context("No containing filesystem mount")
}

#[cfg(any(target_os = "android", test))]
fn android_shared_mount(mount: &Mount) -> bool {
    mount.path.starts_with("/storage") && matches!(mount.fs_type.as_str(), "fuse" | "sdcardfs" | "esdfs")
}

#[cfg(target_os = "android")]
pub fn has_synthesized_permissions(path: &Path) -> Result<bool> {
    let all = mounts()?;
    let mount = containing_mount_ref(path, &all)?.clone();
    if !android_shared_mount(&mount) {
        return Ok(false);
    }
    android_storage_volume(mount, path)?;
    Ok(true)
}

#[cfg(any(target_os = "android", test))]
fn android_storage_volume(mount: Mount, path: &Path) -> Result<Volume> {
    if mount.path.parent() != Some(Path::new("/storage")) || mount.root != "/" {
        return Err(Unavailable.into());
    }
    let name = mount
        .path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(Unavailable)?;
    if name == "emulated" {
        let user = path
            .strip_prefix(&mount.path)?
            .iter()
            .next()
            .and_then(|part| part.to_str())
            .filter(|part| part.bytes().all(|byte| byte.is_ascii_digit()))
            .ok_or(Unavailable)?;
        return Ok(Volume {
            identity: format!("ANDROID:EMULATED:{user}"),
            path: mount.path.join(user),
        });
    }
    let fat_id = name.split_once('-').is_some_and(|(high, low)| {
        [high, low]
            .iter()
            .all(|part| part.len() == 4 && part.bytes().all(|byte| byte.is_ascii_hexdigit()))
    });
    if !fat_id && crate::utils::uuid::Uuid::parse_str(name).is_err() {
        return Err(Unavailable.into());
    }
    Ok(Volume {
        identity: format!("UUID:{}", name.to_ascii_uppercase()),
        path: mount.path,
    })
}

fn volume(mount: Mount, uuid_directory: &Path, boot_id: &Path) -> Result<Volume> {
    volume_in_namespace(mount, uuid_directory, boot_id, false, |_| Ok(None))
}

fn volume_in_namespace(
    mount: Mount,
    uuid_directory: &Path,
    boot_id: &Path,
    flatpak: bool,
    fsid: impl FnOnce(&Path) -> Result<Option<[u32; 2]>>,
) -> Result<Volume> {
    let identity = if matches!(mount.fs_type.as_str(), "cifs" | "smb3") {
        share_identity(&mount.source)?
    } else {
        let block = mount.source.starts_with("/dev/");
        let hidden = flatpak && flatpak::registry_hidden(uuid_directory);
        let uuid = if hidden {
            // The actual UUID registry is inaccessible in this sandbox.
            None
        } else {
            filesystem_uuid(&mount, uuid_directory)?
        };
        if let Some(uuid) = uuid {
            format!("UUID:{}", uuid.to_uppercase())
        } else if block {
            // Detached native block mounts can outlive their device nodes and UUID links.
            // Never derive their identities from a device name, number, or mount point.
            if !hidden {
                return Err(Unavailable.into());
            }
            flatpak::intrinsic_fsid(&mount, fsid)?.ok_or(Unavailable)?
        } else {
            let boot = std::fs::read_to_string(boot_id)?;
            format!("SESSION:{}:{}", boot.trim(), mount.id)
        }
    };
    let identity = if mount.root == "/" {
        identity
    } else {
        format!("{identity}:ROOT:{}", mount.root)
    };
    Ok(Volume {
        identity,
        path: mount.path,
    })
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/platform/volumes/linux.rs"]
mod tests;
