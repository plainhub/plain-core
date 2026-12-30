use super::*;

thread_local! {
    pub(super) static REFERENCES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn thumbnail_does_not_build_a_reference_frame() {
    use crate::media::thumbnails::video::generate_video_thumbnail;

    for profile in ["baseline", "high"] {
        let path = format!(
            "{}/../plain-rs/testdata/video-h264-{profile}.mp4",
            env!("CARGO_MANIFEST_DIR")
        );
        REFERENCES.set(0);
        generate_video_thumbnail(&path, 256, 256, 85).unwrap();
        assert_eq!(REFERENCES.get(), 0, "{profile}");
    }
}

#[test]
fn cropped_planes_reuse_the_decoded_buffers() {
    for (right, bottom) in [(0, 4), (1, 2)] {
        let mut decoder = FrameDecoder::with_pool(
            2,
            2,
            26,
            0,
            Vec::new(),
            1,
            false,
            false,
            false,
            GridPool::default(),
        );
        let mut expected = Vec::new();
        for (plane, stride) in [
            (&mut decoder.rec_y, 32),
            (&mut decoder.rec_u, 16),
            (&mut decoder.rec_v, 16),
        ] {
            for (i, byte) in plane.iter_mut().enumerate() {
                *byte = i as u8;
            }
            let step = stride / 16;
            let pixels: Vec<_> = plane
                .chunks_exact(stride)
                .take(stride - bottom * step)
                .flat_map(|row| &row[..stride - right * step])
                .copied()
                .collect();
            expected.push((plane.as_ptr(), pixels));
        }
        let frame = decoder.into_frame(right, bottom);
        for (plane, (ptr, pixels)) in [frame.y, frame.u, frame.v].into_iter().zip(expected) {
            assert_eq!(plane, pixels);
            assert_eq!(plane.as_ptr(), ptr);
        }
    }
}

fn single_macroblock() -> FrameDecoder {
    FrameDecoder::with_pool(
        1,
        1,
        26,
        0,
        Vec::new(),
        1,
        false,
        false,
        false,
        GridPool::default(),
    )
}

#[test]
fn cavlc_i16_places_sparse_ac_in_the_correct_luma_and_chroma_blocks() {
    let mut decoder = single_macroblock();
    // DC prediction, zero DC coefficients, opposite AC signs in two luma blocks and across U and V.
    let mut r = BitReader::new(&[0xfa, 0xff, 0xef, 0xad, 0x7d, 0xe0]);
    decoder.decode_i16(&mut r, 0, 0, 22).unwrap();
    assert_eq!(r.bit_pos(), 43);
    let positive = [132, 130, 126, 124];
    let negative = [124, 126, 130, 132];
    let mut y = [128; 256];
    let mut u = [128; 64];
    let mut v = [128; 64];
    for row in 0..4 {
        y[(row + 4) * 16..][..4].copy_from_slice(&positive);
        y[(row + 8) * 16 + 12..][..4].copy_from_slice(&negative);
        u[row * 8 + 4..][..4].copy_from_slice(&positive);
        v[(row + 4) * 8..][..4].copy_from_slice(&negative);
    }
    assert_eq!(decoder.rec_y, y);
    assert_eq!(decoder.rec_u, u);
    assert_eq!(decoder.rec_v, v);
}

#[test]
fn cavlc_i8_places_interleaved_coefficients_before_inverting_the_block() {
    let mut decoder = single_macroblock();
    // Four DC predictions, only the first 8x8 block coded, scan positions 4, 1, 2 and 3.
    let mut r = BitReader::new(&[0xf8, 0x7a, 0x9b, 0xab, 0x80]);
    decoder.decode_i8x8(&mut r, 0, 0).unwrap();
    assert_eq!(r.bit_pos(), 33);
    let block = [
        [129, 129, 129, 128, 128, 128, 127, 127],
        [129, 129, 129, 129, 129, 129, 128, 128],
        [130, 130, 130, 130, 130, 130, 131, 131],
        [129, 129, 130, 130, 131, 131, 132, 132],
        [126, 127, 128, 129, 130, 131, 132, 133],
        [124, 125, 126, 127, 129, 130, 131, 132],
        [120, 121, 123, 124, 126, 128, 129, 130],
        [118, 119, 121, 122, 125, 126, 128, 129],
    ];
    for (y, row) in decoder.rec_y.chunks_exact(16).enumerate() {
        assert_eq!(&row[..8], block.get(y).unwrap_or(&[124; 8]));
        assert_eq!(&row[8..], &[if y < 8 { 130 } else { 127 }; 8]);
    }
}
