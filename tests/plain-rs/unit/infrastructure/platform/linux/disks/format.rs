use super::*;

#[test]
fn stale_disk_link_must_match_the_udev_registration_for_the_resolved_device() {
    let links = "disk/by-diskseq/12 disk/by-id/virtio-generated-neighbor disk/by-path/virtio-generated";
    assert!(has_registered_disk_link(links, "virtio-generated-neighbor"));
    assert!(!has_registered_disk_link(links, "virtio-generated"));
    assert!(!has_registered_disk_link("", "virtio-generated"));
}

#[test]
fn substituted_device_node_must_match_the_kernel_device_number() {
    let selected = libc::makedev(252, 16) as u64;
    let neighbor = libc::makedev(252, 32) as u64;
    assert!(matches_device_number(selected, "252:16\n"));
    assert!(!matches_device_number(neighbor, "252:16\n"));
    assert!(!matches_device_number(selected, "252:invalid"));
}

#[test]
fn reused_device_node_cannot_pass_identity_check() {
    let original = DiskIdentity {
        path: "/dev/generated".into(),
        device_number: 8,
        sequence: NonZeroU64::new(11).unwrap(),
    };
    assert!(original.require_same(DiskIdentity {
        path: original.path.clone(),
        device_number: original.device_number,
        sequence: original.sequence,
    }).is_ok());
    assert!(original.require_same(DiskIdentity {
        path: original.path.clone(),
        device_number: original.device_number,
        sequence: NonZeroU64::new(12).unwrap(),
    }).is_err());
    assert!(original.require_same(DiskIdentity {
        path: "/dev/other".into(),
        device_number: original.device_number,
        sequence: original.sequence,
    }).is_err());
    assert!(original.require_same(DiskIdentity {
        path: original.path.clone(),
        device_number: 9,
        sequence: original.sequence,
    }).is_err());
}

#[test]
fn selected_disk_must_be_unique_and_have_no_system_mount() {
    let identity = DiskIdentity {
        path: "/dev/generated".into(),
        device_number: 8,
        sequence: NonZeroU64::new(11).unwrap(),
    };
    let mut disk = LsblkDevice {
        name: "generated".into(), path: "/dev/generated".into(), kind: "disk".into(), ..Default::default()
    };
    assert!(identity.disk(std::slice::from_ref(&disk)).is_ok());
    assert!(identity.disk(&[disk.clone(), disk.clone()]).is_err());
    assert!(identity.disk(&[]).is_err());
    disk.children.push(LsblkDevice {
        kind: "part".into(),
        mountpoints: Some(vec![Some("/mnt/other".into()), Some("/".into())]),
        ..Default::default()
    });
    assert!(identity.disk(&[disk]).unwrap_err().to_string().contains("system disk"));
}

#[test]
fn formatting_keeps_writing_to_the_opened_devices_after_both_names_are_reused() {
    use std::fs::{self, OpenOptions};
    let directory = plain_libs::temporary::tempdir().unwrap();
    let disk_path = directory.path().join("disk");
    let partition_path = directory.path().join("partition");
    let original_disk = directory.path().join("original-disk");
    let original_partition = directory.path().join("original-partition");
    let open = |path: &Path| {
        OpenOptions::new().create_new(true).append(true).read(true).open(path).unwrap()
    };
    let disk = open(&disk_path);
    let partition = open(&partition_path);
    let disk_descriptor = format!("/proc/{}/fd/{}", std::process::id(), disk.as_raw_fd());
    let partition_descriptor = format!("/proc/{}/fd/{}", std::process::id(), partition.as_raw_fd());
    let mut calls = Vec::new();

    format_selected_device(
        &disk,
        || Ok(()),
        || Ok(partition),
        |tool, args, input| {
            if calls.is_empty() {
                fs::rename(&disk_path, &original_disk)?;
                fs::rename(&partition_path, &original_partition)?;
                fs::write(&disk_path, b"neighbor disk")?;
                fs::write(&partition_path, b"neighbor partition")?;
            }
            let target = args.last().unwrap();
            let fd = target.strip_prefix(&format!("/proc/{}/fd/", std::process::id())).unwrap();
            let mut writer = OpenOptions::new().append(true).open(format!("/dev/fd/{fd}"))?;
            writer.write_all(tool.as_bytes())?;
            calls.push((
                tool.to_owned(),
                args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>(),
                input.map(str::to_owned),
            ));
            Ok(String::new())
        },
    )
    .unwrap();

    assert_eq!(calls.len(), 3);
    assert_eq!(calls[0].0, "wipefs");
    assert_eq!(calls[0].1, ["-a", &disk_descriptor]);
    assert_eq!(calls[0].2, None);
    assert_eq!(calls[1].0, "sfdisk");
    assert_eq!(
        calls[1].1,
        [
            "--wipe", "always", "--wipe-partitions", "always", "--force",
            "--no-reread", "--no-tell-kernel", &disk_descriptor,
        ]
    );
    assert_eq!(calls[1].2.as_deref(), Some("label: gpt\nsize=+, type=linux\n"));
    assert_eq!(calls[2].0, "mkfs.ext4");
    assert_eq!(calls[2].1, ["-F", "-L", "plainapp", &partition_descriptor]);
    assert_eq!(calls[2].2, None);
    assert_eq!(fs::read(original_disk).unwrap(), b"wipefssfdisk");
    assert_eq!(fs::read(original_partition).unwrap(), b"mkfs.ext4");
    assert_eq!(fs::read(disk_path).unwrap(), b"neighbor disk");
    assert_eq!(fs::read(partition_path).unwrap(), b"neighbor partition");
}

#[test]
fn disk_identity_change_stops_writes_at_each_boundary() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let disk = File::create(directory.path().join("disk")).unwrap();
    let partition = File::create(directory.path().join("partition")).unwrap();
    let identity = DiskIdentity {
        path: "/dev/selected".into(),
        device_number: 8,
        sequence: NonZeroU64::new(11).unwrap(),
    };
    for (changed_at, expected_writes) in [(1, 0), (2, 1), (3, 2), (4, 2)] {
        let mut checks = 0;
        let mut calls = Vec::new();
        let result = format_selected_device(
            &disk,
            || {
                checks += 1;
                identity.require_same(DiskIdentity {
                    path: identity.path.clone(),
                    device_number: identity.device_number,
                    sequence: NonZeroU64::new(if checks == changed_at { 12 } else { 11 }).unwrap(),
                })
            },
            || Ok(partition.try_clone()?),
            |tool, _, _| {
                calls.push(tool.to_owned());
                Ok(String::new())
            },
        );
        assert_eq!(result.unwrap_err().to_string(), "Cannot verify disk identity");
        assert_eq!(checks, changed_at);
        assert_eq!(calls, ["wipefs", "sfdisk"][..expected_writes]);
    }
}

#[test]
fn an_unverified_partition_never_reaches_the_filesystem_writer() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let disk = File::create(directory.path().join("disk")).unwrap();
    let mut calls = Vec::new();
    let result = format_selected_device(
        &disk,
        || Ok(()),
        || Err(anyhow!("Cannot verify disk partition identity")),
        |tool, _, _| {
            calls.push(tool.to_owned());
            Ok(String::new())
        },
    );
    assert_eq!(
        result.unwrap_err().to_string(),
        "Cannot verify disk partition identity"
    );
    assert_eq!(calls, ["wipefs", "sfdisk"]);
}

#[test]
fn require_tool_missing_returns_err() {
    assert!(require_tool("__definitely_not_a_real_tool_xyz__").is_err());
}

#[tokio::test]
async fn unmount_records_only_successful_effects_with_saved_volume_and_actor_facts() {
    use crate::features::audit_events::{EventData, EventType, EventVolume};
    use crate::features::services::audit_events::AuditEvents;
    use crate::infrastructure::db::{AuditEventClient, Db};
    use crate::infrastructure::platform::linux::mounts::automount::{EventSink, MountEvent};
    use std::sync::Arc;
    let db = Arc::new(Db::open(Path::new(":memory:")).unwrap());
    let writer = AuditEvents::start(db.clone()).unwrap();
    let sink_writer = writer.clone();
    let events: EventSink = Arc::new(move |event| match event {
        MountEvent::Audit(event) => sink_writer
            .record(
                event,
                Some(AuditEventClient {
                    client_id: "706c6169-8833-840e-a693-365203ce72a0".into(),
                    client_name: "Operator".into(),
                    ..Default::default()
                }),
            )
            .map_err(plain_libs::anyhow::Error::msg),
        MountEvent::Changed => panic!("unmount does not refresh by itself"),
    });
    let parent = EventVolume {
        id: Some("parent".into()),
        name: Some("Parent".into()),
        device_path: Some("/dev/generated1".into()),
        mount_path: "/mnt/generated".into(),
        file_system: Some("ext4".into()),
    };
    let child = EventVolume {
        id: Some("child".into()),
        name: Some("Child".into()),
        mount_path: "/mnt/generated/nested".into(),
        ..parent.clone()
    };
    let mut calls = Vec::new();
    let result = unmount_volumes(
        vec![parent.clone(), child.clone(), child.clone()],
        |path| {
            calls.push(path.to_owned());
            if path == parent.mount_path {
                Err(anyhow!("generated unmount failure"))
            } else {
                Ok(())
            }
        },
        &events,
    );
    assert!(result.is_err());
    assert_eq!(calls, [child.mount_path.clone(), parent.mount_path.clone()]);
    writer.flush().await.unwrap();
    let rows = db.audit_events(0, 10, None).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].r#type, EventType::Unmount);
    assert_eq!(rows[0].client_id.as_deref(), Some("706c6169-8833-840e-a693-365203ce72a0"));
    assert!(matches!(&rows[0].data, EventData::Volume(data) if data.volume == child));
    writer.shutdown().await.unwrap();
}
