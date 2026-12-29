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
