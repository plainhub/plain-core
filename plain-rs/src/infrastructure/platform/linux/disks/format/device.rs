use super::{DiskIdentity, matches_device_number};
use plain_libs::anyhow::{Context, Result, ensure};
use std::fs::{File, OpenOptions};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LOOP_SET_STATUS64: libc::Ioctl = 0x4c04;
const LOOP_GET_STATUS64: libc::Ioctl = 0x4c05;
const LOOP_CONFIGURE: libc::Ioctl = 0x4c0a;
const LOOP_CTL_GET_FREE: libc::Ioctl = 0x4c82;
const LO_FLAGS_AUTOCLEAR: u32 = 4;
const LO_FLAGS_PARTSCAN: u32 = 8;

#[repr(C)]
struct LoopInfo {
    device: u64,
    inode: u64,
    rdevice: u64,
    offset: u64,
    size_limit: u64,
    number: u32,
    encrypt_type: u32,
    encrypt_key_size: u32,
    flags: u32,
    file_name: [u8; 64],
    crypt_name: [u8; 64],
    encrypt_key: [u8; 32],
    init: [u64; 2],
}

impl LoopInfo {
    const fn new(flags: u32) -> Self {
        Self {
            device: 0,
            inode: 0,
            rdevice: 0,
            offset: 0,
            size_limit: 0,
            number: 0,
            encrypt_type: 0,
            encrypt_key_size: 0,
            flags,
            file_name: [0; 64],
            crypt_name: [0; 64],
            encrypt_key: [0; 32],
            init: [0; 2],
        }
    }
}

#[repr(C)]
struct LoopConfig {
    fd: u32,
    block_size: u32,
    info: LoopInfo,
    reserved: [u64; 8],
}

fn io_status(status: libc::c_int) -> std::io::Result<libc::c_int> {
    if status < 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(status)
    }
}

fn open_block(path: &Path, flags: libc::c_int) -> Result<File> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK | flags)
        .open(path)?;
    ensure!(
        file.metadata()?.file_type().is_block_device(),
        "Expected a block device"
    );
    Ok(file)
}

fn disk_sequence(file: &File) -> Result<u64> {
    let mut sequence = 0;
    // BLKGETDISKSEQ writes a u64 for the device held by this descriptor.
    io_status(unsafe {
        libc::ioctl(
            file.as_raw_fd(),
            libc::_IOR::<u64>(0x12, 128),
            &mut sequence,
        )
    })?;
    Ok(sequence)
}

pub(super) struct OpenDisk {
    file: File,
    sequence: u64,
}

impl OpenDisk {
    pub(super) fn open(identity: &DiskIdentity) -> Result<Self> {
        let disk = Self {
            file: open_block(&identity.path, libc::O_EXCL)
                .context("Cannot verify disk identity")?,
            sequence: identity.sequence.get(),
        };
        ensure!(
            disk.file.metadata()?.rdev() == identity.device_number,
            "Cannot verify disk identity"
        );
        disk.verify()?;
        Ok(disk)
    }

    pub(super) fn verify(&self) -> Result<()> {
        ensure!(
            disk_sequence(&self.file).context("Cannot verify disk identity")? == self.sequence,
            "Cannot verify disk identity"
        );
        Ok(())
    }

    pub(super) fn refresh_partitions(&self) -> Result<()> {
        self.verify()?;
        self.file.sync_all()?;
        // Reread the partition table on the held disk without opening a pathname.
        io_status(unsafe { libc::ioctl(self.file.as_raw_fd(), libc::_IO(0x12, 95)) })
            .context("Cannot reread the selected disk partition table")?;
        Ok(())
    }
}

pub(super) struct FormattingDevice {
    pub(super) file: File,
    name: String,
}

impl FormattingDevice {
    pub(super) fn attach(disk: &OpenDisk) -> Result<Self> {
        disk.verify()?;
        let mut block_size: libc::c_int = 0;
        // BLKSSZGET writes the logical sector size as an int.
        io_status(unsafe { libc::ioctl(disk.file.as_raw_fd(), libc::BLKSSZGET, &mut block_size) })?;
        ensure!(block_size > 0, "Cannot read the selected disk sector size");
        let control = OpenOptions::new()
            .read(true)
            .write(true)
            .open("/dev/loop-control")
            .context("Cannot allocate a private formatting device")?;
        // LOOP_CTL_GET_FREE returns an index. LOOP_CONFIGURE rejects a busy device.
        let index = io_status(unsafe { libc::ioctl(control.as_raw_fd(), LOOP_CTL_GET_FREE) })?;
        let name = format!("loop{index}");
        let file = open_block(&Path::new("/dev").join(&name), 0)?;
        let config = LoopConfig {
            fd: disk.file.as_raw_fd().try_into()?,
            block_size: block_size.try_into()?,
            info: LoopInfo::new(LO_FLAGS_AUTOCLEAR),
            reserved: [0; 8],
        };
        // LOOP_CONFIGURE takes a reference to the backing file descriptor, never its path.
        io_status(unsafe { libc::ioctl(file.as_raw_fd(), LOOP_CONFIGURE, &config) })
            .context("Cannot bind the private formatting device to the selected disk")?;
        Ok(Self { file, name })
    }

    pub(super) fn first_partition(&self) -> Result<File> {
        // LOOP_GET_STATUS64 initializes the same integer-only structure.
        let mut info = LoopInfo::new(0);
        io_status(unsafe { libc::ioctl(self.file.as_raw_fd(), LOOP_GET_STATUS64, &mut info) })?;
        info.flags |= LO_FLAGS_PARTSCAN;
        // Enable partition scanning after the new table is written.
        io_status(unsafe { libc::ioctl(self.file.as_raw_fd(), LOOP_SET_STATUS64, &info) })?;

        let name = format!("{}p1", self.name);
        let path = PathBuf::from("/dev").join(&name);
        let sysfs = Path::new("/sys/class/block").join(&self.name).join(&name);
        let deadline = Instant::now() + Duration::from_secs(3);
        while !path.exists() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(80));
        }
        let partition = open_block(&path, 0).context("Cannot verify disk partition identity")?;
        let number = std::fs::read_to_string(sysfs.join("dev"))
            .context("Cannot verify disk partition identity")?;
        ensure!(
            matches_device_number(partition.metadata()?.rdev(), &number)
                && disk_sequence(&partition)? == disk_sequence(&self.file)?,
            "Cannot verify disk partition identity"
        );
        Ok(partition)
    }
}

#[cfg(test)]
#[path = "../../../../../../../tests/plain-rs/unit/infrastructure/platform/linux/disks/format/device.rs"]
mod tests;
