use super::*;

fn mount(source: &str) -> Mount {
    Mount {
        id: "42".into(),
        device: device_number(&std::fs::metadata("/dev/null").unwrap()),
        root: "/".into(),
        path: "/media/test-drive".into(),
        fs_type: "ext4".into(),
        source: source.into(),
    }
}

#[test]
fn disconnected_block_mount_never_becomes_a_new_session_volume() {
    let root = crate::temporary::tempdir().unwrap();
    let uuids = root.path().join("by-uuid");
    let boot = root.path().join("boot_id");
    std::fs::create_dir(&uuids).unwrap();
    std::fs::write(&boot, "generated-boot").unwrap();
    let uuid = uuids.join("generated-filesystem-uuid");
    std::os::unix::fs::symlink("/dev/null", &uuid).unwrap();
    let before = volume(mount("/dev/test-drive"), &uuids, &boot).unwrap();
    assert_eq!(before.identity, "UUID:GENERATED-FILESYSTEM-UUID");
    std::fs::remove_file(&uuid).unwrap();
    let error = volume(mount("/dev/test-drive"), &uuids, &boot).unwrap_err();
    assert!(error.is::<Unavailable>());
    std::os::unix::fs::symlink("/dev/null", &uuid).unwrap();
    assert_eq!(
        volume(mount("/dev/test-drive"), &uuids, &boot).unwrap(),
        before
    );
}

#[test]
fn block_mount_without_a_uuid_directory_is_unavailable_without_reading_boot_id() {
    let root = crate::temporary::tempdir().unwrap();
    let error = volume(
        mount("/dev/test-drive"),
        &root.path().join("missing-by-uuid"),
        &root.path().join("missing-boot-id"),
    )
    .unwrap_err();
    assert!(error.is::<Unavailable>());
}

#[test]
fn uuid_lookup_errors_are_not_downgraded_to_unavailability() {
    let root = crate::temporary::tempdir().unwrap();
    let file = root.path().join("not-a-directory");
    std::fs::write(&file, []).unwrap();
    let error = volume(mount("/dev/test-drive"), &file, &file).unwrap_err();
    assert!(!error.is::<Unavailable>());
    assert_eq!(
        error.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::NotADirectory
    );
}

#[test]
fn replacing_a_disk_at_the_same_mount_does_not_reuse_its_identity() {
    let root = crate::temporary::tempdir().unwrap();
    let uuids = root.path().join("by-uuid");
    std::fs::create_dir(&uuids).unwrap();
    let old_uuid = uuids.join("first-generated-uuid");
    std::os::unix::fs::symlink("/dev/null", &old_uuid).unwrap();
    let first = volume(mount("/dev/test-drive"), &uuids, root.path()).unwrap();
    std::fs::remove_file(old_uuid).unwrap();
    std::os::unix::fs::symlink("/dev/null", uuids.join("replacement-generated-uuid")).unwrap();
    let replacement = volume(mount("/dev/test-drive"), &uuids, root.path()).unwrap();
    assert_eq!(first.path, replacement.path);
    assert_ne!(first.identity, replacement.identity);
}

#[test]
fn anonymous_mount_device_uses_the_source_device_uuid_and_keeps_subvolume_root() {
    let root = crate::temporary::tempdir().unwrap();
    let uuids = root.path().join("by-uuid");
    std::fs::create_dir(&uuids).unwrap();
    std::os::unix::fs::symlink("/dev/null", uuids.join("generated-btrfs-uuid")).unwrap();
    let mut entry = mount("/dev/null");
    entry.device = "0:42".into();
    entry.fs_type = "btrfs".into();
    entry.root = "/generated-subvolume".into();
    let result = volume(entry, &uuids, &root.path().join("missing-boot-id")).unwrap();
    assert_eq!(
        result.identity,
        "UUID:GENERATED-BTRFS-UUID:ROOT:/generated-subvolume"
    );
}

#[test]
fn non_block_mounts_keep_session_identity_without_udev() {
    let root = crate::temporary::tempdir().unwrap();
    let boot = root.path().join("boot_id");
    std::fs::write(&boot, "generated-boot\n").unwrap();
    let mut entry = mount("tmpfs");
    entry.fs_type = "tmpfs".into();
    let result = volume(entry, &root.path().join("absent-by-uuid"), &boot).unwrap();
    assert_eq!(result.identity, "SESSION:generated-boot:42");
}

#[test]
fn android_shared_storage_keeps_distinct_identities_across_remounts() {
    for (mount_point, root, expected) in [
        (
            "/storage/emulated",
            "/storage/emulated/0",
            "ANDROID:EMULATED:0",
        ),
        (
            "/storage/emulated",
            "/storage/emulated/10",
            "ANDROID:EMULATED:10",
        ),
        ("/storage/abcd-5642", "/storage/abcd-5642", "UUID:ABCD-5642"),
    ] {
        for id in ["12", "60"] {
            let mut entry = mount("/dev/fuse");
            entry.id = id.into();
            entry.path = mount_point.into();
            let path = Path::new(root).join("Music/generated.wav");
            assert_eq!(
                android_storage_volume(entry, &path).unwrap(),
                Volume {
                    identity: expected.into(),
                    path: root.into(),
                }
            );
        }
    }
    let mut entry = mount("/dev/fuse");
    entry.path = "/storage/self".into();
    assert!(
        android_storage_volume(entry, Path::new("/storage/self"))
            .unwrap_err()
            .is::<Unavailable>()
    );
}

#[test]
fn synthesized_android_permissions_require_a_shared_storage_mount() {
    for (path, filesystem, expected) in [
        ("/storage/emulated", "fuse", true),
        ("/storage/ABCD-1234", "sdcardfs", true),
        ("/storage/ABCD-1234", "esdfs", true),
        ("/storage/emulated", "ext4", false),
        ("/mnt/private", "fuse", false),
    ] {
        let mut entry = mount("/dev/test-drive");
        entry.path = path.into();
        entry.fs_type = filesystem.into();
        assert_eq!(android_shared_mount(&entry), expected);
    }
}

const SANDBOX_MOUNTS: &str = "1 0 0:1 / / rw - tmpfs tmpfs rw\n8 1 8:1 /runtime /usr ro - ext4 /dev/sda1 ro\n9 1 8:1 /home/fixture /home/fixture rw - ext4 /dev/sda1 rw\n10 9 8:1 /private /home/fixture/.var/app rw - ext4 /dev/sda1 rw\n11 1 8:1 /mnt /mnt rw - ext4 /dev/sda1 rw\n12 1 0:42 / /mnt/Temporary rw - tmpfs tmpfs rw\n13 1 8:2 / /run/media/fixture/External\\040Disk rw - ext4 /dev/sdb1 rw\n";

#[test]
fn flatpak_storage_keeps_user_bind_roots_and_temporary_storage_not_runtime_mounts() {
    let storage = flatpak::Storage::new("/home/fixture".into());
    let rows = parse(SANDBOX_MOUNTS).unwrap();
    let selected = storage.select(&rows, |_| true, |_, _| false);
    assert_eq!(
        selected
            .iter()
            .map(|mount| mount.path.to_str().unwrap())
            .collect::<Vec<_>>(),
        [
            "/home/fixture",
            "/mnt",
            "/mnt/Temporary",
            "/run/media/fixture/External Disk"
        ]
    );
    assert_eq!(selected[0].source, selected[1].source);
    assert_ne!(selected[0].root, selected[1].root);
    assert_eq!(selected[2].fs_type, "tmpfs");
    assert!(storage.project(&rows[1], Path::new("/usr/bin")).is_none());
}

#[test]
fn flatpak_locator_reuses_uuid_derived_fsid_across_namespace_restart_and_distinguishes_bind_roots()
{
    let root = crate::temporary::tempdir().unwrap();
    let missing = root.path().join("missing-by-uuid");
    let boot = root.path().join("boot-id");
    std::fs::write(&boot, "boot-fixture").unwrap();
    let storage = flatpak::Storage::new("/home/fixture".into());
    let mut rows = parse(SANDBOX_MOUNTS).unwrap();
    let locate = |path: &str, rows: &[Mount], id| {
        containing_in_namespace(
            Path::new(path),
            rows,
            &missing,
            &boot,
            Some(&storage),
            |_| Ok(Some(id)),
        )
    };
    let home = locate("/home/fixture/Weekend Archive/Photos/a.jpg", &rows, [1, 2]).unwrap();
    assert_eq!(home.path, Path::new("/home/fixture"));
    assert_eq!(
        home.identity,
        "FLATPAK:FSID:ext4:0000000100000002:ROOT:/home/fixture"
    );
    let other = locate("/mnt/Weekend Archive/a.jpg", &rows, [1, 2]).unwrap();
    assert_eq!(other.path, Path::new("/mnt"));
    assert_ne!(other.identity, home.identity);
    rows[2].id = "999".into();
    rows[2].device = "8:99".into();
    rows[2].source = "/dev/another-name".into();
    assert_eq!(
        locate("/home/fixture/Weekend Archive/a.jpg", &rows, [1, 2]).unwrap(),
        home
    );
    assert_ne!(
        locate("/home/fixture/Weekend Archive/a.jpg", &rows, [1, 3])
            .unwrap()
            .identity,
        home.identity
    );
    let tmp = locate("/mnt/Temporary/a.jpg", &rows, [1, 2]).unwrap();
    assert_eq!(tmp.identity, "SESSION:boot-fixture:12");
    assert!(
        locate("/usr/bin/a", &rows, [1, 2])
            .unwrap_err()
            .is::<Unavailable>()
    );
}

#[test]
fn flatpak_projection_keeps_actual_root_when_home_is_inside_a_bind_mount() {
    let root = crate::temporary::tempdir().unwrap();
    let storage = flatpak::Storage::new("/home/fixture".into());
    let rows = parse("1 0 8:1 /real/homes /home rw - ext4 /dev/sda1 rw\n").unwrap();
    let location = containing_in_namespace(
        Path::new("/home/fixture/Pictures/a.jpg"),
        &rows,
        &root.path().join("no-uuids"),
        &root.path().join("no-boot"),
        Some(&storage),
        |path| {
            assert_eq!(path, Path::new("/home/fixture"));
            Ok(Some([0x12, 0x34]))
        },
    )
    .unwrap();
    assert_eq!(location.path, Path::new("/home/fixture"));
    assert!(location.identity.ends_with(":ROOT:/real/homes/fixture"));
    let selected = storage.select(
        &rows,
        |path| path == Path::new("/home/fixture"),
        |_, _| false,
    );
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].path, location.path);
    assert_eq!(selected[0].root, "/real/homes/fixture");
}

#[test]
fn flatpak_fallback_requires_hidden_registry_and_intrinsic_nonzero_filesystem_identity() {
    let root = crate::temporary::tempdir().unwrap();
    let storage = flatpak::Storage::new("/home/fixture".into());
    let uuids = root.path().join("by-uuid");
    std::fs::create_dir(&uuids).unwrap();
    let mut rows = parse(SANDBOX_MOUNTS).unwrap();
    let boot = root.path().join("missing-boot");
    let path = Path::new("/home/fixture/a.jpg");
    let located = containing_in_namespace(path, &rows, &uuids, &boot, Some(&storage), |_| {
        panic!("registry is accessible")
    });
    assert!(located.unwrap_err().is::<Unavailable>());
    std::fs::remove_dir(&uuids).unwrap();
    assert!(
        containing_in_namespace(path, &rows, &uuids, &boot, None, |_| panic!("not Flatpak"))
            .unwrap_err()
            .is::<Unavailable>()
    );
    assert!(
        containing_in_namespace(path, &rows, &uuids, &boot, Some(&storage), |_| Ok(Some([
            0, 0
        ])))
        .unwrap_err()
        .is::<Unavailable>()
    );
    for fs in ["xfs", "vfat", "exfat"] {
        rows[2].fs_type = fs.into();
        assert!(
            containing_in_namespace(path, &rows, &uuids, &boot, Some(&storage), |_| panic!(
                "device-derived FSID"
            ))
            .unwrap_err()
            .is::<Unavailable>()
        );
    }
}

#[test]
fn flatpak_still_prefers_real_uuid_when_registry_is_visible() {
    let root = crate::temporary::tempdir().unwrap();
    let uuids = root.path().join("by-uuid");
    std::fs::create_dir(&uuids).unwrap();
    std::os::unix::fs::symlink("/dev/null", uuids.join("real-uuid")).unwrap();
    let mut rows = parse(SANDBOX_MOUNTS).unwrap();
    rows[2].device = device_number(&std::fs::metadata("/dev/null").unwrap());
    let storage = flatpak::Storage::new("/home/fixture".into());
    let location = containing_in_namespace(
        Path::new("/home/fixture/a.jpg"),
        &rows,
        &uuids,
        &root.path().join("missing-boot"),
        Some(&storage),
        |_| panic!("UUID must take precedence"),
    )
    .unwrap();
    assert_eq!(location.identity, "UUID:REAL-UUID:ROOT:/home/fixture");
}
