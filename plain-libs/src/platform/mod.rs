const DISK_BY_ID_PREFIX: &str = "diskbyid:";

pub fn stable_disk_name(disk_id: &str) -> Option<&str> {
    let name = disk_id.strip_prefix(DISK_BY_ID_PREFIX)?;
    (!name.is_empty()
        && !matches!(name, "." | "..")
        && !name.contains(['/', '\0'])
        && !name.contains("-part"))
        .then_some(name)
}

#[cfg(any(
    all(feature = "apple-video", any(target_os = "ios", target_os = "macos")),
    all(feature = "native-watch", target_os = "macos")
))]
pub mod apple;
#[cfg(any(target_os = "ios", target_os = "macos"))]
pub mod apple_device;
pub mod battery;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub mod download_directory;
#[cfg(all(
    any(target_os = "linux", target_os = "android"),
    any(feature = "watch", feature = "native-watch")
))]
pub(crate) mod inotify;
#[cfg(target_os = "android")]
pub mod jni_byte_array;
#[cfg(windows)]
pub mod known_folders;
#[cfg(windows)]
pub mod windows;
#[cfg(target_os = "linux")]
pub use libc;
#[cfg(feature = "linux-platform")]
pub mod linux;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod local_socket;
#[cfg(feature = "storage-platform")]
pub mod mountinfo;
pub mod network;
#[cfg(all(feature = "unix-platform", unix))]
pub mod unix;

#[cfg(feature = "volumes")]
pub mod volumes;

#[cfg(feature = "peg")]
pub(crate) mod stack_space;

pub(crate) mod rename;
