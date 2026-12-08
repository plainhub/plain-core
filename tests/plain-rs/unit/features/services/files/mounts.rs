use super::*;

#[test]
fn mount_facts_preserve_existing_wire_fields() {
    let facts = MountFacts {
        id: "/volume".into(),
        name: "Volume".into(),
        path: "/volume".into(),
        mount_point: "/volume".into(),
        fs_type: "apfs".into(),
        total_bytes: 100,
        used_bytes: 40,
        remote: false,
        drive_type: "USB_STORAGE".into(),
        disk_id: "/volume".into(),
    };
    let value = plain_libs::serde_json::to_value(facts).unwrap();
    assert_eq!(value["mountPoint"], "/volume");
    assert_eq!(value["totalBytes"], 100);
    assert_eq!(value["usedBytes"], 40);
    assert!(value.get("freeBytes").is_none());
    assert_eq!(value["driveType"], "USB_STORAGE");
    assert_eq!(value["diskId"], "/volume");
    assert!(is_remote_filesystem("SMBFS"));
    assert!(!is_remote_filesystem("apfs"));
}

#[test]
fn macos_data_volume_is_not_listed_as_a_second_internal_drive() {
    assert!(should_include_mount("/"));
    assert!(should_include_mount("/Volumes/External"));
    assert_eq!(
        should_include_mount("/System/Volumes/Data"),
        !cfg!(target_os = "macos")
    );
}

#[test]
fn remote_filesystems_are_case_insensitive() {
    for name in ["nfs4", "SMBFS", "cifs", "sshfs", "webdav"] {
        assert!(is_remote_filesystem(name), "{name}");
    }
    assert!(!is_remote_filesystem("apfs"));
    assert!(!is_remote_filesystem("ext4"));
}

#[cfg(all(feature = "runtime", target_os = "linux"))]
#[test]
fn linux_mount_conversion_retains_partition_identity_and_nullable_metadata() {
    let facts = linux_facts(
        crate::infrastructure::platform::linux::mounts::list::Mount {
            id: "part:disk:2".into(),
            name: "Partition".into(),
            partition_num: Some(2),
            label: Some("Data".into()),
            uuid: Some("volume-uuid".into()),
            disk_id: Some("disk".into()),
            total_bytes: 100,
            ..Default::default()
        },
    );
    assert_eq!(facts["id"], "part:disk:2");
    assert_eq!(facts["partitionNum"], 2);
    assert_eq!(facts["label"], "Data");
    assert_eq!(facts["uuid"], "volume-uuid");
    assert_eq!(facts["diskId"], "disk");
    assert!(facts["path"].is_null());
    assert!(facts["mountPoint"].is_null());
    assert!(facts["usedBytes"].is_null());
}

#[test]
fn windows_mounts_expose_the_index_root_and_round_trip_in_directory_queries() {
    for (native, root) in [
        (r"C:\", "C:/"),
        (r"D:\Mounted Volumes\Data\", "D:/Mounted Volumes/Data/"),
        (r"\\?\E:\", "E:/"),
        (r"\\?\UNC\nas\data\", "//nas/data/"),
    ] {
        let disk = plain_libs::system_metrics::Disk {
            mount_point: native.into(),
            name: "Fixture".into(),
            file_system: "NTFS".into(),
            total_bytes: 100,
            available_bytes: 40,
            removable: false,
        };
        let mount = disk_mount(&disk, '\\');
        assert_eq!(mount.mount_point, root);
        assert_eq!(mount.path, root);
        assert_eq!(mount.id, native);
        assert_eq!(mount.disk_id, native);
        let query = format!(r#"parent:"{}" type:INTERNAL_STORAGE"#, mount.mount_point);
        assert_eq!(
            plain_libs::utils::search_dsl::field_value(&query, "parent").as_deref(),
            Some(root)
        );
    }
}
