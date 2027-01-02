use super::*;
use std::io::Cursor;

const MOV: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../plain-rs/testdata/tail-index.mov"
));

#[test]
fn moved_index_points_at_the_same_media_and_already_indexed_files_are_skipped() {
    let mut output = Vec::new();
    assert!(apply(&mut Cursor::new(MOV), &mut output, &false.into()).unwrap());
    let before = atoms(MOV).unwrap();
    let after = atoms(&output).unwrap();
    assert_eq!(
        before.iter().find(|a| &a.kind == b"mdat").unwrap().data,
        after.iter().find(|a| &a.kind == b"mdat").unwrap().data
    );
    let tables = |movie| {
        atoms(movie)
            .unwrap()
            .into_iter()
            .filter(|a| &a.kind == b"trak")
            .map(|t| {
                let mdia = child(t.data, b"mdia").unwrap();
                let table = child(child(mdia, b"minf").unwrap(), b"stbl").unwrap();
                child(table, b"stco").unwrap()[8..]
                    .chunks_exact(4)
                    .map(|v| u32_at(v, 0).unwrap() as usize)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    let original = tables(child(MOV, b"moov").unwrap());
    let moved = tables(child(&output, b"moov").unwrap());
    assert_eq!(original.len(), 2);
    let delta = child(MOV, b"moov").unwrap().len() + 8;
    for (a, b) in original.iter().zip(moved) {
        assert!(!a.is_empty());
        assert_eq!(b, a.iter().map(|offset| offset + delta).collect::<Vec<_>>());
    }
    let mut unchanged = Vec::new();
    assert!(!apply(&mut Cursor::new(output), &mut unchanged, &false.into()).unwrap());
    assert!(unchanged.is_empty());
}

#[test]
fn external_data_or_invalid_chunk_offsets_do_not_publish_a_partial_movie() {
    for kind in [b"stco", b"dref"] {
        let mut input = MOV.to_vec();
        let tag = input.windows(4).position(|b| b == kind).unwrap();
        if kind == b"stco" {
            input[tag + 12..tag + 16].fill(0xff);
        } else {
            input[tag + 23] = 0;
        }
        let mut output = Vec::new();
        assert!(!apply(&mut Cursor::new(input), &mut output, &false.into()).unwrap());
        assert!(output.is_empty());
    }
}

#[test]
fn seekable_preview_matches_remux_across_every_boundary() {
    let dir = crate::temporary::tempdir().unwrap();
    let path = dir.path().join("clip.mov");
    std::fs::write(&path, MOV).unwrap();
    let mut expected = Vec::new();
    assert!(apply(&mut Cursor::new(MOV), &mut expected, &false.into()).unwrap());
    let mut reader = VideoPreview::open(&path).unwrap();
    assert_eq!(reader.length(), MOV.len() as u64);
    let mut buffer = [0; 127];
    for start in (0..MOV.len()).step_by(53).rev() {
        reader.seek(SeekFrom::Start(start as u64)).unwrap();
        let count = reader.read(&mut buffer).unwrap();
        assert_eq!(
            &buffer[..count],
            &expected[start..(start + buffer.len()).min(MOV.len())]
        );
    }
    assert_eq!(
        reader.seek(SeekFrom::End(-1)).unwrap(),
        MOV.len() as u64 - 1
    );
    assert_eq!(reader.read(&mut buffer).unwrap(), 1);
    assert_eq!(reader.read(&mut buffer).unwrap(), 0);
    assert!(
        reader
            .seek(SeekFrom::Current(-(MOV.len() as i64) - 1))
            .is_err()
    );
    assert_eq!(std::fs::read(&path).unwrap(), MOV);

    std::fs::write(&path, &expected).unwrap();
    let mut front = VideoPreview::open(&path).unwrap();
    let mut bytes = Vec::new();
    front.read_to_end(&mut bytes).unwrap();
    assert_eq!(bytes, expected);
}

#[test]
fn preview_from_brand_probe_reuses_open_file_and_handles_discontinuous_ranges() {
    let dir = crate::temporary::tempdir().unwrap();
    let path = dir.path().join("probe.mov");
    std::fs::write(&path, MOV).unwrap();
    let mut file = std::fs::File::open(&path).unwrap();
    file.read_exact(&mut [0; 12]).unwrap();
    let mut preview = VideoPreview::from_file(file).unwrap();
    let mut expected = Vec::new();
    assert!(apply(&mut Cursor::new(MOV), &mut expected, &false.into()).unwrap());
    for start in [MOV.len() - 32, 0, 7, MOV.len() / 2, 0] {
        preview.seek(SeekFrom::Start(start as u64)).unwrap();
        let mut block = [0; 32];
        preview.read_exact(&mut block).unwrap();
        assert_eq!(block, expected[start..start + 32]);
    }
}

fn atom(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [
        ((data.len() + 8) as u32).to_be_bytes().as_slice(),
        kind,
        data,
    ]
    .concat()
}

#[test]
fn android_timed_metadata_moves_with_its_local_media_only() {
    let media = atom(b"mdat", b"unchanged");
    let entry = atom(b"mett", b"application/meta\0application/meta\0");
    let count = 1u64.to_be_bytes().to_vec();
    let stsd = atom(b"stsd", &[count.clone(), entry].concat());
    let co64 = atom(
        b"co64",
        &[count.clone(), 8u64.to_be_bytes().to_vec()].concat(),
    );
    let table = atom(b"stbl", &[stsd, co64].concat());
    let dref = atom(b"dref", &[count, atom(b"url ", &[0, 0, 0, 1])].concat());
    let minf = atom(b"minf", &[atom(b"dinf", &dref), table].concat());
    let handler = atom(b"hdlr", &[&[0; 8][..], b"meta"].concat());
    let mdia = atom(b"mdia", &[handler, minf].concat());
    let mut tkhd = [0; 16];
    tkhd[15] = 1;
    let track = atom(b"trak", &[atom(b"tkhd", &tkhd), mdia].concat());
    let movie = atom(b"moov", &track);
    let input = [media.clone(), movie.clone()].concat();
    let dir = crate::temporary::tempdir().unwrap();
    let path = dir.path().join("metadata.mp4");
    std::fs::write(&path, &input).unwrap();
    let mut preview = VideoPreview::open(&path).unwrap();
    let mut output = Vec::new();
    preview.read_to_end(&mut output).unwrap();
    let mut expected = movie;
    let offset = expected.windows(4).position(|b| b == b"co64").unwrap() + 12;
    let shifted = (expected.len() as u64 + 8).to_be_bytes();
    expected[offset..offset + 8].copy_from_slice(&shifted);
    expected.extend(media);
    assert_eq!(output, expected);
    assert_eq!(std::fs::read(&path).unwrap(), input);
    for (tag, delta) in [(b"meta", 0), (b"mett", 4), (b"url ", 7), (b"co64", 12)] {
        let mut invalid = input.clone();
        let pos = invalid.windows(4).position(|b| b == tag).unwrap() + delta;
        invalid[pos] ^= 1;
        std::fs::write(&path, invalid).unwrap();
        assert!(VideoPreview::open(&path).is_none(), "{tag:?}");
    }
}

#[test]
fn preview_moves_late_audio_before_video_and_preserves_every_seek_boundary() {
    fn words(values: &[u32]) -> Vec<u8> {
        values.iter().flat_map(|v| v.to_be_bytes()).collect()
    }
    fn track(id: u32, handler: &[u8; 4], codec: &[u8; 4], offset: u32, size: u32) -> Vec<u8> {
        let mut entry = [0; 8];
        entry[7] = 1;
        let stbl = atom(
            b"stbl",
            &[
                atom(b"stsd", &[words(&[0, 1]), atom(codec, &entry)].concat()),
                atom(b"stsc", &words(&[0, 1, 1, 1, 1])),
                atom(b"stts", &words(&[0, 1, 1, 1])),
                atom(b"stsz", &words(&[0, size, 1])),
                atom(b"stco", &words(&[0, 1, offset])),
            ]
            .concat(),
        );
        let dref = atom(
            b"dref",
            &[words(&[0, 1]), atom(b"url ", &words(&[1]))].concat(),
        );
        let minf = atom(b"minf", &[atom(b"dinf", &dref), stbl].concat());
        let hdlr = atom(b"hdlr", &[&[0; 8][..], handler].concat());
        atom(
            b"trak",
            &[
                atom(b"tkhd", &words(&[0, 0, 0, id])),
                atom(b"mdia", &[hdlr, minf].concat()),
            ]
            .concat(),
        )
    }
    let video: Vec<u8> = (0..300_000).map(|n| (n % 251) as u8).collect();
    let audio = b"audio";
    let data = atom(b"mdat", &[video.as_slice(), audio, b"tail"].concat());
    let dir = crate::temporary::tempdir().unwrap();
    let path = dir.path().join("audio.mp4");
    for overlap in [false, true] {
        let index = |v, a| {
            atom(
                b"moov",
                &[
                    track(
                        1,
                        b"vide",
                        b"hvc1",
                        v,
                        video.len() as u32 + u32::from(overlap),
                    ),
                    track(2, b"soun", b"mp4a", a, audio.len() as u32),
                ]
                .concat(),
            )
        };
        let movie = index(8, 300008);
        let input = [data.clone(), movie.clone()].concat();
        std::fs::write(&path, &input).unwrap();
        let mut preview = VideoPreview::open(&path).unwrap();
        let base = movie.len() as u32 + 8;
        let expected = if overlap {
            [index(base, base + 300000), data.clone()].concat()
        } else {
            [
                index(base + 5, base),
                atom(b"mdat", &[audio.as_slice(), &video, b"tail"].concat()),
            ]
            .concat()
        };
        for pos in [base + 300004, base - 2, base + 4, 0, base, base + 300005] {
            preview.seek(SeekFrom::Start(pos as u64)).unwrap();
            let mut bytes = [0; 16];
            let count = preview.read(&mut bytes).unwrap();
            assert_eq!(&bytes[..count], &expected[pos as usize..][..count]);
        }
        preview.rewind().unwrap();
        let mut bytes = Vec::new();
        preview.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.len(), input.len());
        assert!(bytes == expected);
        assert_eq!(std::fs::read(&path).unwrap(), input);
    }
}
