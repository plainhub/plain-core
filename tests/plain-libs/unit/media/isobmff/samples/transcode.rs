use super::*;

#[test]
#[cfg(feature = "thumbnails")]
fn converts_hevc_to_playable_avc_preserving_frame_count_and_duration() {
    let dir = crate::temporary::tempdir().unwrap();
    let output = dir.path().join("output.mp4");
    for name in ["video-h265.mp4", "video-h265-hvc1.mp4"] {
        let input = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../plain-rs/testdata")
            .join(name);
        File::create(&output).unwrap();
        let original = std::fs::read(&input).unwrap();
        let source = VideoTrack::read_hevc(&mut File::open(&input).unwrap()).unwrap();
        assert!(transcode_browser_video(&input, &output, &AtomicBool::new(false)).unwrap());
        let mut file = File::open(&output).unwrap();
        let track = VideoTrack::read_avc(&mut file).unwrap();
        assert_eq!(
            (track.width, track.height, track.sample_count),
            (320, 240, 36)
        );
        assert_eq!(
            (track.timescale, track.duration_ticks),
            (source.timescale, source.duration_ticks)
        );
        let mut decoder = crate::h264::decoder::Decoder::new();
        decoder
            .decode_nals(track.parameter_sets.iter().map(Vec::as_slice), true)
            .unwrap();
        let mut first = None;
        let mut changed = false;
        for i in 1..=track.sample_count {
            let sample = track
                .read_sample(&mut file, i, 1024 * 1024)
                .unwrap()
                .unwrap();
            let n = u32_at(&sample, 0).unwrap() as usize;
            assert_eq!(n, sample.len() - 4);
            let frame = decoder.decode_nals([&sample[4..]], true).unwrap().unwrap();
            assert_eq!((frame.width, frame.height), (320, 240));
            assert!(frame.y.iter().min() != frame.y.iter().max());
            changed |= first.get_or_insert_with(|| frame.y.clone()) != &frame.y;
        }
        assert!(changed);
        assert_eq!(std::fs::read(&input).unwrap(), original);
    }
}

#[test]
fn mobile_hevc_with_two_byte_nal_lengths_matches_browser_output() {
    let dir = crate::temporary::tempdir().unwrap();
    let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("../plain-rs/testdata/video-h265.mp4");
    let mut bytes = std::fs::read(&input).unwrap();
    let find = |kind| bytes.windows(4).position(|b| b == kind).unwrap();
    let config = find(b"hvcC") + 4;
    let sizes = find(b"stsz") + 16;
    let mut src = find(b"mdat") + 4;
    let mut dst = src;
    bytes[config + 21] = (bytes[config + 21] & !3) | 1;
    for i in 0..36 {
        let offset = sizes + i * 4;
        let size = u32_at(&bytes, offset).unwrap();
        assert_eq!(u32_at(&bytes, src), Some(size - 4));
        assert!(u16::try_from(size - 4).is_ok());
        bytes[offset..offset + 4].copy_from_slice(&(size - 2).to_be_bytes());
        bytes.copy_within(src + 2..src + size as usize, dst);
        src += size as usize;
        dst += size as usize - 2;
    }
    bytes[dst..].fill(0);
    let mobile = dir.path().join("mobile.mp4");
    let browser = dir.path().join("browser.mp4");
    let mut source = crate::temporary::tempfile_in(dir.path()).unwrap();
    source.write_all(&bytes).unwrap();
    assert!(
        convert_3gp(
            source,
            &mut File::create(&mobile).unwrap(),
            dir.path(),
            &false.into()
        )
        .unwrap()
    );
    File::create(&browser).unwrap();
    assert!(transcode_browser_video(&input, &browser, &false.into()).unwrap());
    assert!(std::fs::read(mobile).unwrap() == std::fs::read(browser).unwrap());
}

#[test]
fn browser_preserves_signed_composition_offsets_and_rejects_overflowing_counts() {
    let dir = crate::temporary::tempdir().unwrap();
    let input = dir.path().join("signed.mp4");
    let output = dir.path().join("output.mp4");
    let mut bytes = Vec::new();
    fixture("video-h265.mp4").read_to_end(&mut bytes).unwrap();
    let ctts = bytes.windows(4).position(|b| b == b"ctts").unwrap();
    let count = u32_at(&bytes, ctts + 8).unwrap();
    bytes[ctts + 4] = 1;
    for i in 0..count as usize {
        let offset = ctts + 16 + 8 * i;
        let shifted = u32_at(&bytes, offset).unwrap() as i32 - 3072;
        bytes[offset..offset + 4].copy_from_slice(&shifted.to_be_bytes());
    }
    std::fs::write(&input, &bytes).unwrap();
    File::create(&output).unwrap();
    assert!(transcode_browser_video(&input, &output, &false.into()).unwrap());
    let metadata = movie(&mut File::open(&output).unwrap()).unwrap();
    let mdia = child(child(&metadata, b"trak").unwrap(), b"mdia").unwrap();
    let stbl = child(child(mdia, b"minf").unwrap(), b"stbl").unwrap();
    let offsets = child(stbl, b"ctts").unwrap();
    assert_eq!(u32_at(offsets, 0), Some(1 << 24));
    assert_eq!(u32_at(offsets, 4), Some(1));
    assert_eq!(u32_at(offsets, 8), Some(36));
    assert_eq!(u32_at(offsets, 12), Some((-1024i32) as u32));

    // An extra 2^29 eight-byte entries wrap the byte count on 32-bit targets.
    bytes[ctts + 8..ctts + 12].copy_from_slice(&(count + (1 << 29)).to_be_bytes());
    std::fs::write(&input, &bytes).unwrap();
    File::create(&output).unwrap();
    let err = transcode_browser_video(&input, &output, &false.into()).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert_eq!(output.metadata().unwrap().len(), 0);
}

#[test]
fn cancellation_and_invalid_input_never_write_output() {
    let dir = crate::temporary::tempdir().unwrap();
    let input = dir.path().join("invalid.mp4");
    let output = dir.path().join("output.mp4");
    std::fs::write(&input, b"invalid").unwrap();
    std::fs::write(&output, b"untouched").unwrap();
    for cancel in [true, false] {
        assert!(transcode_browser_video(&input, &output, &AtomicBool::new(cancel)).is_err());
        assert_eq!(std::fs::read(&output).unwrap(), b"untouched");
    }
}

fn audio_track(movie: &[u8]) -> (&[u8], &[u8]) {
    for item in atoms(movie)
        .unwrap()
        .into_iter()
        .filter(|a| &a.kind == b"trak")
    {
        let mdia = child(item.data, b"mdia").unwrap();
        if &child(mdia, b"hdlr").unwrap()[8..12] == b"soun" {
            return (
                item.data,
                child(child(mdia, b"minf").unwrap(), b"stbl").unwrap(),
            );
        }
    }
    panic!("Missing audio track")
}

fn audio_packets(file: &mut File) -> Vec<Vec<u8>> {
    let metadata = movie(file).unwrap();
    let (_, table) = audio_track(&metadata);
    let index = Classic::read(table).unwrap();
    let mut packets = Vec::new();
    index
        .visit_ranges(1, |range| {
            let mut packet = vec![0; (range.end - range.start) as usize];
            file.seek(SeekFrom::Start(range.start))?;
            file.read_exact(&mut packet)?;
            packets.push(packet);
            Ok(())
        })
        .unwrap();
    packets
}

fn fixture(name: &str) -> File {
    File::open(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../plain-rs/testdata")
            .join(name),
    )
    .unwrap()
}

#[test]
#[cfg(feature = "thumbnails")]
fn converts_3gp_video_and_speech_with_matching_start_and_duration() {
    let dir = crate::temporary::tempdir().unwrap();
    for (name, rate, asc, levels) in [
        ("h263-amr-nb.3gp", 8000, [0x15, 0x88], [114, 115, 116, 117]),
        ("mp4v-amr-wb.3gp", 16000, [0x14, 0x08], [128; 4]),
    ] {
        let mut out = crate::temporary::tempfile_in(dir.path()).unwrap();
        assert!(convert_3gp(fixture(name), &mut out, dir.path(), &false.into()).unwrap());
        out.rewind().unwrap();
        let mut header = [0; 8];
        out.read_exact(&mut header).unwrap();
        assert_eq!(&header[4..], b"ftyp");
        out.seek(SeekFrom::Start(u32_at(&header, 0).unwrap().into()))
            .unwrap();
        out.read_exact(&mut header).unwrap();
        assert_eq!(&header[4..], b"moov");
        let video = VideoTrack::read_avc(&mut out).unwrap();
        assert_eq!(
            (
                video.width,
                video.height,
                video.sample_count,
                video.timescale,
                video.duration_ticks
            ),
            (128, 96, 4, 1000, 400)
        );
        let mut decoder = crate::h264::decoder::Decoder::new();
        decoder
            .decode_nals(video.parameter_sets.iter().map(Vec::as_slice), true)
            .unwrap();
        for (index, expected) in levels.into_iter().enumerate() {
            let bytes = video
                .read_sample(&mut out, index as u32 + 1, 1 << 20)
                .unwrap()
                .unwrap();
            let frame = decoder.decode_nals([&bytes[4..]], true).unwrap().unwrap();
            assert_eq!(*frame.y.iter().max().unwrap(), expected);
        }
        let metadata = movie(&mut out).unwrap();
        let (track, table) = audio_track(&metadata);
        let edit = child(child(track, b"edts").unwrap(), b"elst").unwrap();
        assert_eq!((u32_at(edit, 8), u32_at(edit, 12)), (Some(400), Some(1024)));
        let entry = child(&child(table, b"stsd").unwrap()[8..], b"mp4a").unwrap();
        assert_eq!(u32_at(entry, 24), Some(rate << 16));
        let config = child(&entry[28..], b"esds").unwrap();
        assert_eq!(&config[26..28], &asc);
        let packets = audio_packets(&mut out);
        assert_eq!(packets.len() as u32, (rate * 4 / 10).div_ceil(1024) + 1);
        assert!(
            packets
                .iter()
                .all(|p| !p.is_empty() && p.len() <= 768 && p[0] >> 1 == 0)
        );
    }
}

#[test]
fn grouped_amr_samples_preserve_aac_packets() {
    let dir = crate::temporary::tempdir().unwrap();
    for (name, frame_size, ticks) in [
        ("h263-amr-nb.3gp", 13u32, 160u32),
        ("mp4v-amr-wb.3gp", 18, 320),
    ] {
        let mut bytes = Vec::new();
        fixture(name).read_to_end(&mut bytes).unwrap();
        let find = |kind| bytes.windows(4).rposition(|b| b == kind).unwrap();
        let damr = find(b"damr");
        let stts = find(b"stts");
        let stsc = find(b"stsc");
        let stsz = find(b"stsz");
        bytes[damr + 12] = 5;
        // Replace twenty speech frames with four fixed-size samples, leaving the payload intact.
        for (offset, value) in [
            (stts + 12, 4),
            (stts + 16, ticks * 5),
            (stsc + 16, 4),
            (stsz - 4, 20),
            (stsz + 8, frame_size * 5),
            (stsz + 12, 4),
            (stsz + 16, 20 * 4),
        ] {
            bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
        }
        bytes[stsz + 20..stsz + 24].copy_from_slice(b"free");
        let mut grouped = crate::temporary::tempfile_in(dir.path()).unwrap();
        grouped.write_all(&bytes).unwrap();
        let packets = |input| {
            let mut output = crate::temporary::tempfile_in(dir.path()).unwrap();
            assert!(convert_3gp(input, &mut output, dir.path(), &false.into()).unwrap());
            audio_packets(&mut output)
        };
        assert_eq!(packets(grouped), packets(fixture(name)));
    }
}

#[test]
fn preserves_avc_and_aac_packets_in_compatible_tracks() {
    let dir = crate::temporary::tempdir().unwrap();
    let mut input = fixture("video-h264-aac.mp4");
    let mut out = crate::temporary::tempfile_in(dir.path()).unwrap();
    assert!(
        convert_3gp(
            input.try_clone().unwrap(),
            &mut out,
            dir.path(),
            &false.into()
        )
        .unwrap()
    );
    let before = VideoTrack::read_avc(&mut input).unwrap();
    let after = VideoTrack::read_avc(&mut out).unwrap();
    assert_eq!(before.sample_count, after.sample_count);
    assert_eq!(before.parameter_sets, after.parameter_sets);
    for i in 1..=before.sample_count {
        assert_eq!(
            before.read_sample(&mut input, i, 1 << 20).unwrap(),
            after.read_sample(&mut out, i, 1 << 20).unwrap()
        );
    }
    let expected = audio_packets(&mut input);
    assert!(!expected.is_empty());
    assert_eq!(audio_packets(&mut out), expected);
}

#[test]
fn rejects_corrupt_3gp_speech_and_external_media_references_before_output() {
    let dir = crate::temporary::tempdir().unwrap();
    let mut bytes = Vec::new();
    fixture("h263-amr-nb.3gp").read_to_end(&mut bytes).unwrap();
    let (_, table) = audio_track(child(&bytes, b"moov").unwrap());
    let speech = Classic::read(table).unwrap().range(0, 1).unwrap().0 as usize;
    let url = bytes.windows(4).position(|b| b == b"url ").unwrap();
    for (pos, value) in [(speech, 12 << 3), (url + 7, 0)] {
        let mut damaged = bytes.clone();
        damaged[pos] = value;
        let mut input = crate::temporary::tempfile_in(dir.path()).unwrap();
        input.write_all(&damaged).unwrap();
        let mut output = crate::temporary::tempfile_in(dir.path()).unwrap();
        let err = convert_3gp(input, &mut output, dir.path(), &false.into()).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert_eq!(output.metadata().unwrap().len(), 0);
    }
}
#[test]
fn oversized_and_overlong_mobile_inputs_leave_output_empty() {
    let dir = crate::temporary::tempdir().unwrap();
    let mut original = Vec::new();
    fixture("h263-amr-nb.3gp")
        .read_to_end(&mut original)
        .unwrap();
    for oversized in [false, true] {
        let mut input = crate::temporary::tempfile_in(dir.path()).unwrap();
        let mut data = original.clone();
        if oversized {
            data.extend_from_slice(b"\0\0\0\0free");
        } else {
            let mdhd = data.windows(4).position(|s| s == b"mdhd").unwrap();
            data[mdhd + 20..mdhd + 24].copy_from_slice(&600_001u32.to_be_bytes());
        }
        input.write_all(&data).unwrap();
        if oversized {
            input.set_len(512 * 1024 * 1024 + 1).unwrap();
        }
        let mut output = crate::temporary::tempfile_in(dir.path()).unwrap();
        assert!(convert_3gp(input, &mut output, dir.path(), &false.into()).is_err());
        assert_eq!(output.metadata().unwrap().len(), 0);
    }
}

#[test]
fn output_limit_rejects_an_overflowing_write_without_partial_data() {
    let dir = crate::temporary::tempdir().unwrap();
    let file = crate::temporary::tempfile_in(dir.path()).unwrap();
    let mut media = Media {
        file,
        size: MAX_OUTPUT_BYTES - 1,
    };
    assert_eq!(
        media.write_all(&[1, 2]).unwrap_err().kind(),
        io::ErrorKind::FileTooLarge
    );
    media.write_all(&[3]).unwrap();
    assert_eq!(
        media.write_all(&[4]).unwrap_err().kind(),
        io::ErrorKind::FileTooLarge
    );
    assert_eq!(media.size, 1024 * 1024 * 1024);
    assert_eq!(media.file.metadata().unwrap().len(), 1);
}

#[test]
fn mobile_input_accepts_exactly_ten_minutes_and_512_mib() {
    let dir = crate::temporary::tempdir().unwrap();
    let mut bytes = Vec::new();
    fixture("h263-amr-nb.3gp").read_to_end(&mut bytes).unwrap();
    let mvhd = bytes.windows(4).position(|b| b == b"mvhd").unwrap();
    let scale = u32_at(&bytes, mvhd + 16).unwrap();
    bytes[mvhd + 20..mvhd + 24].copy_from_slice(&(600 * scale).to_be_bytes());
    bytes.extend_from_slice(b"\0\0\0\0free");
    let mut input = crate::temporary::tempfile_in(dir.path()).unwrap();
    input.write_all(&bytes).unwrap();
    input.set_len(512 * 1024 * 1024).unwrap();
    let mut output = crate::temporary::tempfile_in(dir.path()).unwrap();
    assert!(convert_3gp(input, &mut output, dir.path(), &false.into()).unwrap());
    assert!(output.metadata().unwrap().len() > 0);
}
