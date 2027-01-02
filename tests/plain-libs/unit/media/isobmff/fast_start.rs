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
