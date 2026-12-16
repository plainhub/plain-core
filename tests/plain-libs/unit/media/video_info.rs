use super::*;

fn box_of(kind: &str, payload: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(8 + payload.len());
    b.extend_from_slice(&(8u32 + payload.len() as u32).to_be_bytes());
    b.extend_from_slice(kind.as_bytes());
    b.extend_from_slice(payload);
    b
}

fn mdat_largesize(payload: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(16 + payload.len());
    b.extend_from_slice(&1u32.to_be_bytes());
    b.extend_from_slice(b"mdat");
    b.extend_from_slice(&(16u64 + payload.len() as u64).to_be_bytes());
    b.extend_from_slice(payload);
    b
}

fn trak_with(handler: &[u8; 4], entry_fourcc: &str) -> Vec<u8> {
    let mut entry = vec![0; if handler == b"vide" { 78 } else { 28 }];
    entry[6..8].copy_from_slice(&1u16.to_be_bytes());
    let mut stsd_payload = vec![0; 4];
    stsd_payload.extend_from_slice(&1u32.to_be_bytes());
    stsd_payload.extend(box_of(entry_fourcc, &entry));
    let stbl = box_of("stbl", &box_of("stsd", &stsd_payload));
    let mut hdlr = vec![0u8; 24]; // version/flags + pre_defined + handler + reserved[3]
    hdlr[8..12].copy_from_slice(handler);
    let mdia = box_of(
        "mdia",
        &[box_of("hdlr", &hdlr), box_of("minf", &stbl)].concat(),
    );
    box_of("trak", &mdia)
}

fn write_temp(flat: &[u8]) -> (crate::temporary::TempDir, std::path::PathBuf) {
    let dir = crate::temporary::tempdir().unwrap();
    let path = dir.path().join("probe.mp4");
    std::fs::write(&path, flat).unwrap();
    (dir, path)
}

#[test]
fn probe_walks_synthetic_moov() {
    let (_d, file) = write_temp(
        &[
            box_of("ftyp", b"isom"),
            box_of("moov", &trak_with(b"vide", "hvc1")),
        ]
        .concat(),
    );
    assert_eq!(first_video_codec(&file).as_deref(), Some("hvc1"));
}

#[test]
fn probe_picks_video_trak_after_audio_trak() {
    let (_d, file) = write_temp(
        &[box_of(
            "moov",
            &[trak_with(b"soun", "mp4a"), trak_with(b"vide", "avc1")].concat(),
        )]
        .concat(),
    );
    assert_eq!(first_video_codec(&file).as_deref(), Some("avc1"));
}

#[test]
fn probe_audio_only_and_largesize_mdat_at_end() {
    let (_d, audio_only) = write_temp(&[box_of("moov", &trak_with(b"soun", "mp4a"))].concat());
    assert_eq!(first_video_codec(&audio_only), None);

    let (_d, moov_at_end) = write_temp(
        &[
            mdat_largesize(&[0xAA; 64]),
            box_of("moov", &trak_with(b"vide", "hev1")),
        ]
        .concat(),
    );
    assert_eq!(first_video_codec(&moov_at_end).as_deref(), Some("hev1"));
}

#[test]
fn probe_garbage_and_truncation_is_none() {
    let (_d, garbage) = write_temp(&[vec![0x13; 300]].concat());
    assert_eq!(first_video_codec(&garbage), None);

    let (_d, empty) = write_temp(b"");
    assert_eq!(first_video_codec(&empty), None);

    let mut lying = Vec::new();
    lying.extend_from_slice(&0xFFFF_FFFFu32.to_be_bytes());
    lying.extend_from_slice(b"moov");
    let (_d, lying_path) = write_temp(&lying);
    assert_eq!(first_video_codec(&lying_path), None);
}

fn testdata(name: &str) -> String {
    format!(
        "{}/testdata/{}",
        concat!(env!("CARGO_MANIFEST_DIR"), "/../plain-rs"),
        name
    )
}

#[test]
fn probe_reads_fourcc_from_real_fixtures() {
    let p = std::path::Path::new;
    assert_eq!(
        first_video_codec(p(&testdata("video-h264-high.mp4"))).as_deref(),
        Some("avc1")
    );
    assert_eq!(
        first_video_codec(p(&testdata("video-h265.mp4"))).as_deref(),
        Some("hev1")
    );
    assert_eq!(
        first_video_codec(p(&testdata("video-h265-hvc1.mp4"))).as_deref(),
        Some("hvc1")
    );
}

#[test]
fn codec_probe_rejects_a_sample_entry_with_a_truncated_declared_length() {
    let mut track = trak_with(b"vide", "hvc1");
    let offset = track.windows(4).position(|bytes| bytes == b"hvc1").unwrap();
    track[offset - 4..offset].copy_from_slice(&u32::MAX.to_be_bytes());
    let (_directory, file) = write_temp(&box_of("moov", &track));
    assert_eq!(first_video_codec(&file), None);
}
