use crate::features::audit_events::EventDisk;
use crate::infrastructure::types::Long;
use plain_libs::anyhow::{Context, Result, anyhow};
use plain_libs::platform::linux::disks::blockdev::{
    LsblkDevice, disk_id_from_name, is_user_visible_disk_name, run_lsblk,
};
use std::io::Write;
use std::num::NonZeroU64;
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

fn run_cmd(prog: &str, args: &[&str]) -> Result<String> {
    let out = Command::new(prog)
        .args(args)
        .output()
        .map_err(|e| anyhow!("{prog} spawn: {e}"))?;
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

fn one_line(s: &str) -> String {
    s.replace(['\n', '\r'], " ").trim().to_string()
}

#[derive(Debug, PartialEq, Eq)]
struct DiskIdentity {
    path: PathBuf,
    sequence: NonZeroU64,
}

impl DiskIdentity {
    fn read(link: &Path) -> Result<Self> {
        let path = block_target(link)?;
        let name = path.file_name().ok_or_else(|| anyhow!("Cannot verify disk identity"))?;
        let sequence = std::fs::read_to_string(Path::new("/sys/class/block").join(name).join("diskseq"))
            .context("Cannot verify disk identity")?
            .trim()
            .parse::<NonZeroU64>()
            .context("Cannot verify disk identity")?;
        Ok(Self { path, sequence })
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

fn block_target(link: &Path) -> Result<PathBuf> {
    if !link.symlink_metadata().context("Cannot verify disk identity")?.is_symlink() {
        return Err(anyhow!("Cannot verify disk identity"));
    }
    let target = link.canonicalize().context("Cannot verify disk identity")?;
    if target.parent() != Some(Path::new("/dev"))
        || !target.metadata().context("Cannot verify disk identity")?.file_type().is_block_device()
    {
        return Err(anyhow!("Cannot verify disk identity"));
    }
    Ok(target)
}

fn has_registered_disk_link(links: &str, name: &str) -> bool {
    links
        .split_ascii_whitespace()
        .any(|link| link.strip_prefix("disk/by-id/") == Some(name))
}

fn verified_partition(disk: &LsblkDevice, path: &Path) -> Result<()> {
    if disk.children.iter().any(|child| {
        child.kind == "part" && child.partn == Some(1) && Path::new(&child.path) == path
    }) {
        return Ok(());
    }
    Err(anyhow!("Cannot verify disk partition identity"))
}

fn has_mountpoint(d: &LsblkDevice, m: &str) -> bool {
    if d.mountpoints.iter().flatten().flatten().any(|path| path == m) {
        return true;
    }
    d.children.iter().any(|c| has_mountpoint(c, m))
}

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

fn lsblk() -> Result<Vec<LsblkDevice>> {
    run_lsblk(&["NAME", "PATH", "TYPE", "MOUNTPOINTS", "SIZE", "PARTN"])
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

fn wait_for_path(path: &Path, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if path.exists() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    Err(anyhow!("timeout waiting for {}", path.display()))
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
    let links = run_cmd("udevadm", &["info", "--query=symlink", "--name", device_path])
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
    let has_partprobe = which("partprobe");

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
                run_cmd("umount", &[path]).map(|_| ())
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
    verify_identity()?;
    run_cmd("wipefs", &["-a", device_path])?;
    verify_identity()?;

    let script = "label: gpt\nsize=+, type=linux\n";
    let sfdisk = Command::new("sfdisk")
        .args([
            "--wipe",
            "always",
            "--wipe-partitions",
            "always",
            "--force",
            device_path,
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| anyhow!("sfdisk spawn: {e}"))?;
    {
        let mut stdin = sfdisk
            .stdin
            .as_ref()
            .ok_or_else(|| anyhow!("sfdisk stdin"))?;
        stdin.write_all(script.as_bytes())?;
    }
    let out = sfdisk.wait_with_output()?;
    if !out.status.success() {
        return Err(anyhow!(
            "sfdisk failed: {}",
            one_line(&format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ))
        ));
    }

    verify_identity()?;
    if has_partprobe {
        let _ = Command::new("partprobe").arg(device_path).output();
    }
    let _ = Command::new("udevadm").arg("settle").output();

    let part_link = disk_link.with_file_name(format!("{name}-part1"));
    wait_for_path(&part_link, Duration::from_secs(3))?;
    let parsed = lsblk()?;
    let partition = block_target(&part_link)?;
    verified_partition(identity.disk(&parsed)?, &partition)?;
    let partition_path = partition.to_str().context("Cannot verify disk partition identity")?;
    verify_identity()?;
    run_cmd("mkfs.ext4", &["-F", "-L", "plainapp", partition_path])?;

    drop(release_auto_mount);
    crate::infrastructure::platform::linux::mounts::automount::ensure_mounted_usb_volumes(
        store, events,
    )?;

    Ok(formatted)
}

#[cfg(test)]
#[path = "../../../../../../tests/plain-rs/unit/infrastructure/platform/linux/disks/format.rs"]
mod tests;
