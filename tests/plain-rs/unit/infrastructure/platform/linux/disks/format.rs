use super::*;

#[test]
fn stale_disk_link_must_match_the_udev_registration_for_the_resolved_device() {
    let links = "disk/by-diskseq/12 disk/by-id/virtio-generated-neighbor disk/by-path/virtio-generated";
    assert!(has_registered_disk_link(links, "virtio-generated-neighbor"));
    assert!(!has_registered_disk_link(links, "virtio-generated"));
    assert!(!has_registered_disk_link("", "virtio-generated"));
}

#[test]
fn reused_device_node_cannot_pass_identity_check() {
    let original = DiskIdentity {
        path: "/dev/generated".into(),
        sequence: NonZeroU64::new(11).unwrap(),
    };
    assert!(original.require_same(DiskIdentity {
        path: original.path.clone(),
        sequence: original.sequence,
    }).is_ok());
    assert!(original.require_same(DiskIdentity {
        path: original.path.clone(),
        sequence: NonZeroU64::new(12).unwrap(),
    }).is_err());
    assert!(original.require_same(DiskIdentity {
        path: "/dev/other".into(),
        sequence: original.sequence,
    }).is_err());
}

#[test]
fn selected_disk_must_be_unique_and_have_no_system_mount() {
    let identity = DiskIdentity {
        path: "/dev/generated".into(),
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
fn partition_must_belong_to_the_selected_disk() {
    let disk = LsblkDevice {
        children: vec![
            LsblkDevice { kind: "part".into(), partn: Some(1), path: "/dev/generated1".into(), ..Default::default() },
            LsblkDevice { kind: "part".into(), partn: Some(2), path: "/dev/generated2".into(), ..Default::default() },
        ],
        ..Default::default()
    };
    assert!(verified_partition(&disk, Path::new("/dev/generated1")).is_ok());
    assert!(verified_partition(&disk, Path::new("/dev/generated2")).is_err());
    assert!(verified_partition(&disk, Path::new("/dev/other1")).is_err());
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
