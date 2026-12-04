#[cfg(target_os = "linux")]
mod device;

#[cfg(target_os = "linux")]
use crate::features::audit_events::EventDisk;
#[cfg(target_os = "linux")]
use crate::infrastructure::types::Long;
#[cfg(target_os = "linux")]
use plain_libs::anyhow::Context;
use plain_libs::anyhow::{Result, anyhow};
use plain_libs::platform::linux::disks::blockdev::{LsblkDevice, is_user_visible_disk_name};
#[cfg(target_os = "linux")]
use plain_libs::platform::linux::disks::blockdev::{disk_id_from_name, run_lsblk};
use std::fs::File;
use std::io::Write;
use std::num::NonZeroU64;
use std::os::fd::AsRawFd;
#[cfg(target_os = "linux")]
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "linux")]
fn run_cmd(prog: &str, args: &[&str], input: Option<&str>) -> Result<String> {
    let mut command = Command::new(prog);
    command.args(args);
    let out = if let Some(input) = input {
        let mut child = command
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .with_context(|| format!("{prog} spawn"))?;
        let mut stdin = child.stdin.take().context("tool stdin")?;
        let written = stdin.write_all(input.as_bytes());
        drop(stdin);
        let output = child.wait_with_output()?;
        written?;
        output
    } else {
        command.output().with_context(|| format!("{prog} spawn"))?
    };
    if !out.status.success() {
        let combined = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(anyhow!(
            "{prog} failed: {}",
            one_line(&format!("{combined}{stderr}"))
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

#[cfg(target_os = "linux")]
fn one_line(s: &str) -> String {
    s.replace(['\n', '\r'], " ").trim().to_string()
}

#[derive(Debug, PartialEq, Eq)]
struct DiskIdentity {
    path: PathBuf,
    device_number: u64,
    sequence: NonZeroU64,
}

impl DiskIdentity {
    #[cfg(target_os = "linux")]
    fn read(link: &Path) -> Result<Self> {
        let (path, device_number) = block_target(link)?;
        let name = path.file_name().ok_or_else(|| anyhow!("Cannot verify disk identity"))?;
        let sequence = std::fs::read_to_string(Path::new("/sys/class/block").join(name).join("diskseq"))
            .context("Cannot verify disk identity")?
            .trim()
            .parse::<NonZeroU64>()
            .context("Cannot verify disk identity")?;
        Ok(Self {
            path,
            device_number,
            sequence,
        })
    }

    fn require_same(&self, current: Self) -> Result<()> {
        if current != *self {
            return Err(anyhow!("Cannot verify disk identity"));
        }
        Ok(())
    }

    fn disk<'a>(&self, devices: &'a [LsblkDevice]) -> Result<&'a LsblkDevice> {
        let mut matches = devices.iter().filter(|device| {
            device.kind == "disk"
                && is_user_visible_disk_name(&device.name)
                && Path::new(&device.path) == self.path
        });
        let disk = matches.next().filter(|_| matches.next().is_none())
            .ok_or_else(|| anyhow!("Cannot verify disk identity"))?;
        if has_mountpoint(disk, "/") {
            return Err(anyhow!("refusing to format system disk: {}", self.path.display()));
        }
        Ok(disk)
    }
}

#[cfg(target_os = "linux")]
fn block_target(link: &Path) -> Result<(PathBuf, u64)> {
    if !link.symlink_metadata().context("Cannot verify disk identity")?.is_symlink() {
        return Err(anyhow!("Cannot verify disk identity"));
    }
    let target = link.canonicalize().context("Cannot verify disk identity")?;
    if target.parent() != Some(Path::new("/dev")) {
        return Err(anyhow!("Cannot verify disk identity"));
    }
    let metadata = target.metadata().context("Cannot verify disk identity")?;
    if !metadata.file_type().is_block_device() {
        return Err(anyhow!("Cannot verify disk identity"));
    }
    let name = target.file_name().context("Cannot verify disk identity")?;
    let number = std::fs::read_to_string(Path::new("/sys/class/block").join(name).join("dev"))
        .context("Cannot verify disk identity")?;
    if !matches_device_number(metadata.rdev(), &number) {
        return Err(anyhow!("Cannot verify disk identity"));
    }
    Ok((target, metadata.rdev()))
}

fn matches_device_number(rdev: u64, kernel_number: &str) -> bool {
    let Some((major, minor)) = kernel_number.trim().split_once(':') else {
        return false;
    };
    match (major.parse(), minor.parse()) {
        (Ok(major), Ok(minor)) => libc::makedev(major, minor) as u64 == rdev,
        _ => false,
    }
}

fn has_registered_disk_link(links: &str, name: &str) -> bool {
    links
        .split_ascii_whitespace()
        .any(|link| link.strip_prefix("disk/by-id/") == Some(name))
}

fn has_mountpoint(d: &LsblkDevice, m: &str) -> bool {
    if d.mountpoints.iter().flatten().flatten().any(|path| path == m) {
        return true;
    }
    d.children.iter().any(|c| has_mountpoint(c, m))
}

#[cfg(target_os = "linux")]
fn list_mounted(d: &LsblkDevice) -> Vec<String> {
    fn walk(d: &LsblkDevice, out: &mut Vec<String>) {
        for path in d.mountpoints.iter().flatten().flatten().filter(|path| !path.is_empty()) {
            if !out.contains(path) {
                out.push(path.clone());
            }
        }
        for c in &d.children {
            walk(c, out);
        }
    }
    let mut v = Vec::new();
    walk(d, &mut v);
    v
}

#[cfg(target_os = "linux")]
fn lsblk() -> Result<Vec<LsblkDevice>> {
    run_lsblk(&["NAME", "PATH", "TYPE", "MOUNTPOINTS", "SIZE"])
}

fn which(prog: &str) -> bool {
    Command::new("sh")
        .arg("-c")
        .arg(format!("command -v {prog}"))
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn require_tool(prog: &str) -> Result<()> {
    if which(prog) {
        Ok(())
    } else {
        Err(anyhow!("required tool not found in PATH: {prog}"))
    }
}

fn unmount_volumes(
    mut volumes: Vec<crate::features::audit_events::EventVolume>,
    mut unmount: impl FnMut(&str) -> Result<()>,
    events: &crate::infrastructure::platform::linux::mounts::automount::EventSink,
) -> Result<()> {
    use crate::features::audit_events::{AuditEvent, VolumeEventData};
    use crate::infrastructure::platform::linux::mounts::automount::MountEvent;
    volumes.sort_by(|a, b| {
        b.mount_path
            .len()
            .cmp(&a.mount_path.len())
            .then_with(|| b.mount_path.cmp(&a.mount_path))
    });
    volumes.dedup_by(|a, b| a.mount_path == b.mount_path);
    for volume in volumes {
        unmount(&volume.mount_path)?;
        events(MountEvent::Audit(AuditEvent::Unmount(VolumeEventData {
            volume,
        })))?;
    }
    Ok(())
}

fn format_selected_device(
    device: &File,
    mut verify_identity: impl FnMut() -> Result<()>,
    open_partition: impl FnOnce() -> Result<File>,
    mut run_tool: impl FnMut(&str, &[&str], Option<&str>) -> Result<String>,
) -> Result<()> {
    let device = descriptor_path(device);
    verify_identity()?;
    run_tool("wipefs", &["-a", &device], None)?;
    verify_identity()?;
    run_tool(
        "sfdisk",
        &[
            "--wipe",
            "always",
            "--wipe-partitions",
            "always",
            "--force",
            "--no-reread",
            "--no-tell-kernel",
            &device,
        ],
        Some("label: gpt\nsize=+, type=linux\n"),
    )?;

    verify_identity()?;
    let partition = open_partition()?;
    verify_identity()?;
    run_tool(
        "mkfs.ext4",
        &["-F", "-L", "plainapp", &descriptor_path(&partition)],
        None,
    )?;
    Ok(())
}

fn descriptor_path(file: &File) -> String {
    format!("/proc/{}/fd/{}", std::process::id(), file.as_raw_fd())
}

#[cfg(target_os = "linux")]
pub fn format_disk_single_partition(
    store: &std::sync::Arc<plain_libs::kv::Db>,
    disk_id: &str,
    events: &crate::infrastructure::platform::linux::mounts::automount::EventSink,
) -> Result<EventDisk> {
    let name = plain_libs::platform::stable_disk_name(disk_id)
        .ok_or_else(|| anyhow!("Cannot verify disk identity"))?;
    let disk_link = Path::new("/dev/disk/by-id").join(name);
    let identity = DiskIdentity::read(&disk_link)?;
    let verify_identity = || identity.require_same(DiskIdentity::read(&disk_link)?);
    let parsed = lsblk()?;
    let disk = identity.disk(&parsed)?;
    let device_path = identity.path.to_str().context("Cannot verify disk identity")?;
    let links = run_cmd("udevadm", &["info", "--query=symlink", "--name", device_path], None)
        .context("Cannot verify disk identity")?;
    if !has_registered_disk_link(&links, name) || disk_id_from_name(&disk.name) != disk_id {
        return Err(anyhow!("Cannot verify disk identity"));
    }
    let formatted = EventDisk {
        id: Some(disk_id.into()),
        name: Some(disk.name.clone()),
        path: disk.path.clone(),
        size_bytes: disk.size.map(Long),
    };

    let release_auto_mount = crate::infrastructure::platform::linux::mounts::automount::inhibit();

    for t in ["wipefs", "sfdisk", "mkfs.ext4", "umount"] {
        require_tool(t)?;
    }

    verify_identity()?;
    let mps = list_mounted(disk);
    if !mps.is_empty() {
        use crate::infrastructure::platform::linux::mounts::list::{MountUsage, list_mounts};
        let mounts = list_mounts(MountUsage::DiskAudit);
        let volumes = mps
            .iter()
            .map(|path| {
                let found = mounts
                    .iter()
                    .find(|mount| mount.mount_point.as_deref() == Some(path));
                crate::features::audit_events::EventVolume {
                    id: found.map(|mount| mount.id.clone()),
                    name: found
                        .map(|mount| mount.label.clone().unwrap_or_else(|| mount.name.clone())),
                    device_path: found.and_then(|mount| mount.path.clone()),
                    mount_path: path.to_owned(),
                    file_system: found.and_then(|mount| mount.fs_type.clone()),
                }
            })
            .collect();
        unmount_volumes(
            volumes,
            |path| {
                verify_identity()?;
                run_cmd("umount", &[path], None).map(|_| ())
            },
            events,
        )?;
    }

    let parsed = lsblk()?;
    let remaining = list_mounted(identity.disk(&parsed)?);
    if !remaining.is_empty() {
        return Err(anyhow!(
            "failed to unmount disk {device_path} (still mounted: {})",
            remaining.join(", ")
        ));
    }
    let disk = device::OpenDisk::open(&identity)?;
    let formatting = device::FormattingDevice::attach(&disk)?;
    format_selected_device(
        &formatting.file,
        || disk.verify(),
        || formatting.first_partition(),
        run_cmd,
    )?;
    drop(formatting);
    disk.refresh_partitions()?;
    drop(disk);
    let _ = Command::new("udevadm").arg("settle").output();
    verify_identity()?;

    drop(release_auto_mount);
    crate::infrastructure::platform::linux::mounts::automount::ensure_mounted_usb_volumes(
        store, events,
    )?;

    Ok(formatted)
}

#[cfg(test)]
#[path = "../../../../../../tests/plain-rs/unit/infrastructure/platform/linux/disks/format.rs"]
mod tests;
