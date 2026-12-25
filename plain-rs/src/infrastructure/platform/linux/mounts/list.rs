use plain_libs::platform::linux::disks::blockdev::LsblkDevice;
use plain_libs::platform::linux::disks::blockdev::base_block_device_name;
use plain_libs::platform::linux::disks::blockdev::disk_id_from_name;
use plain_libs::platform::linux::disks::blockdev::is_user_visible_disk_name;
use plain_libs::platform::linux::disks::blockdev::resolve_underlying_single_base_disk;
use plain_libs::platform::linux::disks::blockdev::run_lsblk;
use serde::Serialize;

const VOLUME_ID_REMOTE_PREFIX: &str = "remote:";
const VOLUME_ID_FSUUID_PREFIX: &str = "fsuuid:";
const VOLUME_ID_DEV_PREFIX: &str = "dev:";
const MOUNT_ID_PARTITION_PREFIX: &str = "part:";

#[derive(Debug, Serialize, Default)]
pub struct Mount {
    pub id: String,
    pub name: String,
    pub path: Option<String>,
    pub partition_num: Option<i32>,
    pub label: Option<String>,
    pub uuid: Option<String>,
    pub mount_point: Option<String>,
    pub fs_type: Option<String>,
    pub total_bytes: i64,
    pub used_bytes: Option<i64>,
    pub remote: bool,
    pub drive_type: Option<String>,
    pub disk_id: Option<String>,
}

pub(crate) enum MountUsage {
    Browse,
    DiskAudit,
}

pub(crate) fn list_mounts(usage: MountUsage) -> Vec<Mount> {
    #[cfg(target_os = "linux")]
    match plain_libs::platform::volumes::linux::flatpak_mounts() {
        Ok(Some(mounts)) => return flatpak_mounted_volumes(mounts, statfs_usage),
        Ok(None) => {}
        Err(error) => {
            log::warn!("Reading Flatpak storage mounts: {error}");
            return Vec::new();
        }
    }
    mounts_for(usage, list_mounted_volumes(), list_disk_partitions)
}

/// A Flatpak exposes multiple bind roots from the same filesystem. The roots
/// are independently indexable, but available storage is not additive.
#[cfg(any(target_os = "linux", test))]
fn flatpak_mounted_volumes(
    mounts: Vec<plain_libs::platform::volumes::linux::Mount>,
    capacity: impl Fn(&str) -> Option<(i64, i64)>,
) -> Vec<Mount> {
    let mut capacity_devices = std::collections::HashSet::new();
    mounts
        .into_iter()
        .filter_map(|mount| {
            if SKIP_FS_TYPES.contains(&mount.fs_type.as_str())
                && !matches!(mount.fs_type.as_str(), "tmpfs" | "overlay")
            {
                return None;
            }
            let target = mount.path.to_str()?.to_owned();
            let (total, used) = capacity(&target)?;
            let count_capacity = capacity_devices.insert(mount.device);
            let remote = mount.source.contains(':')
                || mount.fs_type.starts_with("nfs")
                || mount.fs_type.contains("cifs")
                || mount.fs_type.contains("smb")
                || mount.fs_type.contains("sshfs");
            Some(Mount {
                id: format!("flatpak:{target}"),
                name: mount.path.file_name()?.to_str()?.to_owned(),
                mount_point: Some(target),
                fs_type: Some(mount.fs_type),
                total_bytes: if count_capacity { total } else { 0 },
                used_bytes: count_capacity.then_some(used),
                remote,
                drive_type: Some("INTERNAL_STORAGE".into()),
                ..Default::default()
            })
        })
        .collect()
}

fn mounts_for(
    usage: MountUsage,
    mut mounted: Vec<Mount>,
    partitions: impl FnOnce() -> Vec<Mount>,
) -> Vec<Mount> {
    if let MountUsage::DiskAudit = usage {
        mounted.extend(partitions());
    }
    mounted
}

#[derive(Default, Clone)]
struct VolumeDevMeta {
    pkname: String,
    label: String,
    uuid: String,
    drive_type: String,
}

fn build_volume_dev_meta_map() -> std::collections::HashMap<String, VolumeDevMeta> {
    let Ok(devs) = run_lsblk(&[
        "NAME", "PATH", "TYPE", "PKNAME", "LABEL", "UUID", "TRAN",
    ]) else {
        return std::collections::HashMap::new();
    };
    volume_device_metadata(&devs)
}

fn volume_device_metadata(
    devs: &[LsblkDevice],
) -> std::collections::HashMap<String, VolumeDevMeta> {
    let mut m = std::collections::HashMap::new();
    fn walk(
        d: &LsblkDevice,
        parent_transport: &str,
        m: &mut std::collections::HashMap<String, VolumeDevMeta>,
    ) {
        let transport = if d.tran.is_empty() {
            parent_transport
        } else {
            &d.tran
        };
        let path = d.path.trim();
        if !path.is_empty() {
            let meta = VolumeDevMeta {
                pkname: d.pkname.trim().to_string(),
                label: d.label.trim().to_string(),
                uuid: d.uuid.trim().to_string(),
                drive_type: drive_type_from_transport(transport).to_string(),
            };
            m.insert(path.to_string(), meta.clone());
            if let Ok(resolved) = std::fs::canonicalize(path) {
                let resolved = resolved.to_string_lossy().trim().to_string();
                if !resolved.is_empty() {
                    m.insert(resolved, meta);
                }
            }
        }
        for c in &d.children {
            walk(c, transport, m);
        }
    }
    for d in devs {
        walk(d, "", &mut m);
    }
    m
}

fn drive_type_from_transport(transport: &str) -> &'static str {
    match transport {
        "usb" => "USB_STORAGE",
        "mmc" => "SDCARD",
        _ => "INTERNAL_STORAGE",
    }
}

const SKIP_FS_TYPES: &[&str] = &[
    "proc",
    "sysfs",
    "devpts",
    "tmpfs",
    "devtmpfs",
    "securityfs",
    "cgroup",
    "cgroup2",
    "pstore",
    "bpf",
    "overlay",
    "squashfs",
    "autofs",
    "mqueue",
    "hugetlbfs",
    "ramfs",
    "fusectl",
    "debugfs",
    "tracefs",
    "configfs",
    "efivarfs",
    "nsfs",
    "fuse.gvfsd-fuse",
    "binfmt_misc",
];

const SKIP_MOUNT_POINTS: &[&str] = &["/boot", "/boot/efi", "/efi", "/boot/firmware"];

#[derive(Debug, Clone, PartialEq)]
pub struct MountLine {
    pub src: String,
    pub target: String,
    pub fstype: String,
    pub is_block: bool,
    pub is_remote: bool,
}

pub fn classify_mount_line(line: &str) -> Option<MountLine> {
    let cols: Vec<&str> = line.split_whitespace().collect();
    if cols.len() < 3 {
        return None;
    }
    let src = cols[0];
    let target = cols[1];
    let fstype = cols[2];
    let opts = cols.get(3).copied().unwrap_or("");

    let is_block = src.starts_with("/dev/");
    let is_remote = src.contains(':')
        || fstype.starts_with("nfs")
        || fstype.contains("cifs")
        || fstype.contains("smb")
        || fstype.contains("sshfs");
    if target != "/"
        && (SKIP_FS_TYPES.contains(&fstype)
            || SKIP_MOUNT_POINTS.contains(&target)
            || opts.contains("bind")
            || (!is_block && !is_remote)
            || src.starts_with("/dev/zram")
            || src.starts_with("/dev/loop"))
    {
        return None;
    }
    Some(MountLine {
        src: src.to_string(),
        target: target.to_string(),
        fstype: fstype.to_string(),
        is_block,
        is_remote,
    })
}

fn list_mounted_volumes() -> Vec<Mount> {
    let mut volumes = Vec::new();
    let Ok(content) = std::fs::read_to_string("/proc/mounts") else {
        return volumes;
    };

    let dev_meta = build_volume_dev_meta_map();

    let mut seen_src = std::collections::HashSet::new();
    let mut by_target: std::collections::HashMap<String, Mount> = std::collections::HashMap::new();
    let mut target_order: Vec<String> = Vec::new();

    for line in content.lines() {
        let Some(ml) = classify_mount_line(line) else {
            continue;
        };
        let (src, target, fstype, is_block, is_remote) = (
            ml.src.as_str(),
            ml.target.as_str(),
            ml.fstype.as_str(),
            ml.is_block,
            ml.is_remote,
        );

        if is_block && !seen_src.insert(src.to_string()) {
            continue;
        }

        let Some((total, used)) = statfs_usage(target) else {
            continue;
        };

        let mut fs_uuid = String::new();
        let id;
        if is_remote {
            id = format!("{VOLUME_ID_REMOTE_PREFIX}{src}");
        } else if is_block {
            let dev_resolved = std::fs::canonicalize(src)
                .map(|p| p.to_string_lossy().to_string())
                .ok()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| src.to_string());
            if let Some(meta) = dev_meta.get(&dev_resolved) {
                fs_uuid = meta.uuid.trim().to_string();
            }
            if !fs_uuid.is_empty() {
                id = filesystem_id(&fs_uuid);
            } else {
                id = format!("{VOLUME_ID_DEV_PREFIX}{dev_resolved}");
            }
        } else {
            id = src.to_string();
        }

        let mut v = Mount {
            id,
            name: target.rsplit('/').next().unwrap_or("").to_string(),
            mount_point: Some(target.to_string()),
            fs_type: Some(fstype.to_string()),
            total_bytes: total,
            used_bytes: Some(used),
            remote: is_remote,
            uuid: if fs_uuid.is_empty() {
                None
            } else {
                Some(fs_uuid)
            },
            ..Default::default()
        };

        if is_block {
            apply_volume_block_meta(&mut v, src, &dev_meta);
        }

        if !by_target.contains_key(target) {
            target_order.push(target.to_string());
        }
        by_target.insert(target.to_string(), v);
    }

    for target in target_order {
        if let Some(v) = by_target.remove(&target) {
            volumes.push(v);
        }
    }
    volumes
}

fn apply_volume_block_meta(
    v: &mut Mount,
    src: &str,
    meta: &std::collections::HashMap<String, VolumeDevMeta>,
) {
    let resolved = std::fs::canonicalize(src)
        .map(|p| p.to_string_lossy().to_string())
        .ok()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| src.to_string());
    if !resolved.starts_with("/dev/") {
        return;
    }
    let dev_name = resolved.trim_start_matches("/dev/").to_string();

    if let Some(metadata) = meta.get(&resolved) {
        v.drive_type = Some(metadata.drive_type.clone());
    }

    if v.label.is_none()
        && let Some(m) = meta.get(&resolved)
    {
        let lbl = m.label.trim();
        if !lbl.is_empty() {
            v.label = Some(lbl.to_string());
        }
    }

    let mut disk_name = String::new();
    if dev_name.starts_with("dm-") || dev_name.starts_with("md") {
        if let Some(pd) = resolve_underlying_single_base_disk(&dev_name) {
            disk_name = pd;
        }
    } else if let Some(m) = meta.get(&resolved) {
        let pk = m.pkname.trim();
        if !pk.is_empty() {
            disk_name = base_block_device_name(pk).trim().to_string();
        }
    }
    if disk_name.is_empty() {
        disk_name = base_block_device_name(&dev_name).trim().to_string();
    }

    let id = disk_id_from_name(&disk_name);
    if !id.is_empty() {
        v.disk_id = Some(id);
    }
}

fn list_disk_partitions() -> Vec<Mount> {
    let Ok(devs) = run_lsblk(&[
        "NAME",
        "PATH",
        "TYPE",
        "SIZE",
        "FSTYPE",
        "UUID",
        "LABEL",
        "MOUNTPOINT",
        "PKNAME",
        "PARTN",
        "TRAN",
    ]) else {
        return vec![];
    };

    partition_mounts(&devs)
}

fn partition_mounts(devs: &[LsblkDevice]) -> Vec<Mount> {
    let mut parts = Vec::new();
    for d in devs {
        if d.kind.trim() != "disk" || !is_user_visible_disk_name(&d.name) {
            continue;
        }
        let disk_id = disk_id_from_name(d.name.trim());
        for c in &d.children {
            if c.kind.trim() != "part" {
                continue;
            }
            if c.fstype.trim().eq_ignore_ascii_case("LVM2_member") {
                continue;
            }
            let mp = c.mountpoint.as_deref().unwrap_or("").trim();
            if SKIP_MOUNT_POINTS.contains(&mp) {
                continue;
            }
            let name = c.name.trim().to_string();
            let mut path = c.path.trim().to_string();
            if path.is_empty() && !name.is_empty() {
                path = format!("/dev/{name}");
            }
            if path.is_empty() {
                continue;
            }

            let size = c.size.unwrap_or(0);
            if c.fstype.trim().is_empty() && size > 0 && size < 32 * 1024 * 1024 {
                continue;
            }

            let uuid = c.uuid.trim();
            let id_suffix = if uuid.is_empty() { path.as_str() } else { uuid };
            let partn = c.partn.filter(|n| *n > 0).map(|n| n as i32);

            parts.push(Mount {
                id: format!("{MOUNT_ID_PARTITION_PREFIX}{id_suffix}"),
                name,
                path: Some(path),
                partition_num: partn,
                label: non_empty(c.label.trim()),
                uuid: non_empty(uuid),
                mount_point: non_empty(mp),
                fs_type: non_empty(c.fstype.trim()),
                total_bytes: size,
                remote: false,
                disk_id: non_empty(&disk_id),
                drive_type: Some(drive_type_from_transport(&d.tran).to_string()),
                ..Default::default()
            });
        }
    }
    parts
}

fn non_empty(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn statfs_usage(path: &str) -> Option<(i64, i64)> {
    #[cfg(target_os = "linux")]
    {
        let path = std::ffi::CString::new(path).ok()?;
        let mut stats = std::mem::MaybeUninit::<libc::statfs>::uninit();
        if unsafe { libc::statfs(path.as_ptr(), stats.as_mut_ptr()) } != 0 {
            return None;
        }
        let stats = unsafe { stats.assume_init() };
        block_usage(
            stats.f_blocks as u64,
            stats.f_bavail as u64,
            stats.f_bsize as i64,
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        let (total, free) = df_usage(path);
        Some((total, total - free))
    }
}

#[cfg(any(target_os = "linux", test))]
fn block_usage(blocks: u64, available: u64, block_size: i64) -> Option<(i64, i64)> {
    let total = i64::try_from(blocks).ok()?.checked_mul(block_size)?;
    let free = i64::try_from(available).ok()?.checked_mul(block_size)?;
    Some((total, total.checked_sub(free)?))
}

pub fn df_usage(path: &str) -> (i64, i64) {
    let Ok(out) = std::process::Command::new("df")
        .args(["-B1", "--output=size,avail", path])
        .output()
    else {
        return (0, 0);
    };
    let Ok(text) = String::from_utf8(out.stdout) else {
        return (0, 0);
    };
    let mut lines = text.lines();
    let _ = lines.next();
    if let Some(line) = lines.next() {
        let cols: Vec<&str> = line.split_whitespace().collect();
        if cols.len() >= 2 {
            let total = cols[0].parse().unwrap_or(0);
            let free = cols[1].parse().unwrap_or(0);
            return (total, free);
        }
    }
    (0, 0)
}

#[cfg(test)]
#[path = "../../../../../../tests/plain-rs/unit/infrastructure/platform/linux/mounts/list.rs"]
mod tests;

pub fn filesystem_id(uuid: &str) -> String {
    format!("{VOLUME_ID_FSUUID_PREFIX}{uuid}")
}
