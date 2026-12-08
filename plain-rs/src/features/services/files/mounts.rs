mod aliases;
mod sizes;
pub use sizes::SizeRequest;
pub(crate) use sizes::Sizes;
pub use aliases::{apply_aliases, mount_id, set_alias};

pub(super) fn mounted_path(mount: &plain_libs::serde_json::Value) -> Option<&std::path::Path> {
    mount
        .get("mountPoint")
        .unwrap_or(&mount["path"])
        .as_str()
        .map(std::path::Path::new)
        .filter(|path| path.is_absolute())
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MountFacts {
    pub id: String,
    pub name: String,
    pub path: String,
    pub mount_point: String,
    pub fs_type: String,
    pub total_bytes: i64,
    pub used_bytes: i64,
    pub remote: bool,
    pub drive_type: String,
    pub disk_id: String,
}

pub fn list() -> Vec<MountFacts> {
    let disks = plain_libs::system_metrics::disks();
    disks
        .iter()
        .filter(|disk| should_include_mount(disk.mount_point.to_string_lossy().as_ref()))
        .map(|disk| disk_mount(disk, std::path::MAIN_SEPARATOR))
        .collect()
}

fn disk_mount(disk: &plain_libs::system_metrics::Disk, separator: char) -> MountFacts {
    let native_path = disk.mount_point.to_string_lossy();
    let mount_point = if separator == '\\' {
        plain_libs::utils::file_path::normalize_windows(&native_path)
    } else {
        native_path.to_string()
    };
    let total_bytes = disk.total_bytes.min(i64::MAX as u64) as i64;
    let available_bytes = disk.available_bytes.min(i64::MAX as u64) as i64;
    let fs_type = disk.file_system.to_string_lossy().into_owned();
    let remote = is_remote_filesystem(&fs_type);
    MountFacts {
        id: native_path.to_string(),
        name: disk.name.to_string_lossy().into_owned(),
        path: mount_point.clone(),
        mount_point,
        fs_type,
        total_bytes,
        used_bytes: total_bytes.saturating_sub(available_bytes),
        remote,
        drive_type: if native_path.starts_with("/Volumes/") {
            "USB_STORAGE"
        } else {
            "INTERNAL_STORAGE"
        }
        .into(),
        disk_id: native_path.into_owned(),
    }
}

pub fn native_facts() -> Result<plain_libs::serde_json::Value, String> {
    #[cfg(target_os = "linux")]
    {
        use crate::infrastructure::platform::linux::mounts::list::{MountUsage, list_mounts};
        Ok(plain_libs::serde_json::Value::Array(
            list_mounts(MountUsage::Browse)
                .into_iter()
                .map(linux_facts)
                .collect(),
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        plain_libs::serde_json::to_value(list()).map_err(|error| error.to_string())
    }
}

#[cfg(all(feature = "runtime", target_os = "linux"))]
fn linux_facts(
    mount: crate::infrastructure::platform::linux::mounts::list::Mount,
) -> plain_libs::serde_json::Value {
    plain_libs::serde_json::json!({
        "id":mount.id,"name":mount.name,"path":mount.path,"mountPoint":mount.mount_point,
        "fsType":mount.fs_type,"totalBytes":mount.total_bytes,"usedBytes":mount.used_bytes,
        "remote":mount.remote,"driveType":mount.drive_type,
        "diskId":mount.disk_id,"partitionNum":mount.partition_num,"label":mount.label,"uuid":mount.uuid,
    })
}

pub fn should_include_mount(mount_point: &str) -> bool {
    #[cfg(target_os = "macos")]
    if mount_point == "/System/Volumes/Data" {
        return false;
    }
    let _ = mount_point;
    true
}

pub fn is_remote_filesystem(fs_type: &str) -> bool {
    let fs_type = fs_type.to_ascii_lowercase();
    ["nfs", "smb", "cifs", "sshfs", "webdav"]
        .iter()
        .any(|kind| fs_type.contains(kind))
}

#[cfg(test)]
#[path = "../../../../../tests/plain-rs/unit/features/services/files/mounts.rs"]
mod tests;
