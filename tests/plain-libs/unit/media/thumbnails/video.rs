//! Unit tests for `src/media/thumb_engine/video.rs` — moved out-of-line; compiled
//! as the `tests` child module via `#[cfg(test)] #[path]` there.
use super::*;

fn testdata(name: &str) -> String {
    format!(
        "{}/../plain-rs/testdata/{}",
        env!("CARGO_MANIFEST_DIR"),
        name
    )
}

#[tokio::test]
async fn thumbnail_and_thumb_hash_share_the_frame_before_cropping() {
    let file = testdata("video-h264-high.mp4");
    let size = std::fs::metadata(&file).unwrap().len();
    let thumbnail = || super::super::render(&file, 512, 512, false, Some(256));
    let hash = || super::super::render_thumb_hash(&file, true, size);
    let expected = (thumbnail().await.unwrap(), hash().await.unwrap().unwrap());
    let current = FRAMES.hold(plan_keyframe(&file).unwrap().frame);
    assert_eq!(thumbnail().await.unwrap(), expected.0);
    let frame = current().unwrap();
    assert_eq!(hash().await.unwrap().unwrap(), expected.1);
    assert!(std::sync::Arc::ptr_eq(&frame, &current().unwrap()));
}

#[test]
fn compute_video_timepoint_matrix() {
    assert_eq!(compute_video_timepoint(2), 0.0);
    assert_eq!(compute_video_timepoint(30), 1.0);
    assert_eq!(compute_video_timepoint(120), 12.0);
    assert_eq!(compute_video_timepoint(0), 0.0);
}

#[test]
fn length_prefixed_nals_borrow_the_sample() {
    for (bytes, length_size, expected) in [
        (
            vec![0, 0, 0, 3, 1, 2, 3, 0, 0, 0, 1, 0xaa],
            4,
            vec![4..7, 11..12],
        ),
        (vec![0, 2, 0xbb, 0xcc, 0, 1, 0xdd], 2, vec![2..4, 6..7]),
        (vec![0, 0, 1, 0xee], 3, vec![3..4]),
    ] {
        let ptr = bytes.as_ptr();
        let sample = Sample::new(bytes, length_size).unwrap();
        assert_eq!(sample.bytes.as_ptr(), ptr);
        assert_eq!(sample.units, expected);
        for (nal, offset) in sample.nals().zip(expected) {
            assert_eq!(nal.as_ptr(), ptr.wrapping_add(offset.start));
        }
    }
    for (bytes, length_size) in [
        (vec![0, 0, 0, 9, 1, 2], 4),
        (vec![0, 0, 0, 0, 1], 4),
        (vec![0, 0, 0, 1, 9, 7], 4),
        (vec![1], 5),
    ] {
        assert!(Sample::new(bytes, length_size).is_err());
    }
}

fn full_rgb(frame: &DecodedFrame) -> Bitmap {
    match frame {
        DecodedFrame::Avc(frame) => {
            let mut pixels = vec![0; frame.width * frame.height * 3];
            for (y, row) in pixels.chunks_exact_mut(frame.width * 3).enumerate() {
                avc_rgb_row(frame, y, 0, row);
            }
            Bitmap::new_rgb(pixels, frame.width as u32, frame.height as u32)
        }
        DecodedFrame::Hevc(frame) => {
            let image = heic_rs::color::convert(
                frame,
                None,
                frame.color.unwrap_or_default(),
                heic_rs::PixelLayout::Rgb8,
                MAX_SOURCE_PIXELS,
            )
            .unwrap();
            Bitmap::new_rgb(image.data, image.width, image.height)
        }
    }
}

fn patterned_avc(width: usize, height: usize) -> YuvFrame {
    let mut frame = YuvFrame::black(width, height);
    for (i, sample) in frame
        .y
        .iter_mut()
        .chain(&mut frame.u)
        .chain(&mut frame.v)
        .enumerate()
    {
        *sample = (i * 73 + i / 31) as u8;
    }
    frame
}

thread_local! {
    pub(super) static AVC_PAIRS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static AVC_BLOCKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn avc_row_pairs_preserve_clipping_and_box_rounding_at_crop_boundaries() {
    for full in [false, true] {
        let mut frame = patterned_avc(256, 144);
        frame.full_range = full;
        let frame = DecodedFrame::Avc(frame);
        for (w, h) in [(64, 36), (85, 48), (51, 23), (31, 39), (173, 97)] {
            let expected = scale::resize_to_fill(full_rgb(&frame), w, h);
            AVC_PAIRS.set(0);
            let actual = render_frame(&frame, (w, h), true, None).unwrap();
            assert_eq!(actual.raw(), expected.raw(), "full={full}, {w}x{h}");
            match (w, h) {
                (64, 36) => assert_eq!(AVC_PAIRS.get(), 72),
                (173, 97) => assert_eq!(AVC_PAIRS.get(), 0),
                _ => assert!(AVC_PAIRS.get() > 0),
            }
        }
    }
}

#[test]
fn avc_crops_match_scalar_colors_at_every_chroma_boundary() {
    let mut frame = patterned_avc(130, 8);
    for full in [false, true] {
        frame.full_range = full;
        for y in 0..frame.height {
            for left in 0..frame.width {
                for width in 1..=frame.width - left {
                    let mut actual = vec![0; width * 3];
                    avc_rgb_row(&frame, y, left, &mut actual);
                    assert_eq!(AVC_BLOCKS.get(), (width - left % 2) / 16);
                    for (x, rgb) in (left..left + width).zip(actual.chunks_exact(3)) {
                        let index = y / 2 * frame.chroma_width() + x / 2;
                        let luma = i32::from(frame.y[y * frame.width + x]);
                        let d = i32::from(frame.u[index]) - 128;
                        let e = i32::from(frame.v[index]) - 128;
                        let c = luma - 16;
                        let expected = if full {
                            [
                                256 * luma + 359 * e,
                                256 * luma - 88 * d - 183 * e,
                                256 * luma + 454 * d,
                            ]
                        } else {
                            [
                                298 * c + 409 * e,
                                298 * c - 100 * d - 208 * e,
                                298 * c + 516 * d,
                            ]
                        }
                        .map(|v| ((v + 128) >> 8).clamp(0, 255) as u8);
                        assert_eq!(rgb, expected, "row {y}, crop {left}+{width}, x={x}");
                    }
                }
            }
        }
    }
}

#[test]
fn yuv_to_rgb_known_colors() {
    // Limited-range BT.601 anchors (see yuv420_to_rgb). 4×2 frame: left
    // half red, right half white — luma per pixel, chroma per 2×2 block.
    let mut f = YuvFrame {
        full_range: false,
        width: 4,
        height: 2,
        y: vec![81, 81, 235, 235, 81, 81, 235, 235],
        u: vec![90, 128],
        v: vec![240, 128],
    };
    f.y.shrink_to_fit();
    let bm = full_rgb(&DecodedFrame::Avc(f));
    assert_eq!((bm.width(), bm.height(), bm.channels()), (4, 2, 3));
    let (d, _, _) = bm.raw();
    let px = |i: usize| (d[i * 3], d[i * 3 + 1], d[i * 3 + 2]);
    let red_px = px(0);
    assert!(
        red_px.0 > 240 && red_px.1 < 16 && red_px.2 < 16,
        "anchor red, got {red_px:?}"
    );
    assert!(px(4).0 > 240 && px(4).2 < 16, "row 2 left is red too");
    let white_px = px(2);
    assert!(
        white_px.0 > 230 && white_px.1 > 230 && white_px.2 > 230,
        "anchor white, got {white_px:?}"
    );
    // Black anchor in a separate 2×2 frame.
    let black = YuvFrame {
        full_range: false,
        width: 2,
        height: 2,
        y: vec![16, 16, 16, 16],
        u: vec![128],
        v: vec![128],
    };
    let bm = full_rgb(&DecodedFrame::Avc(black));
    let (d, _, _) = bm.raw();
    assert!(d.iter().all(|&v| v < 16), "anchor black, got {:?}", &d[..6]);
}

#[test]
fn error_paths_do_not_panic() {
    // Garbage bytes with an mp4 extension.
    let tmp = crate::temporary::tempdir().unwrap();
    let garbage = tmp.path().join("garbage.mp4");
    std::fs::write(&garbage, b"definitely not an mp4 file at all....").unwrap();
    assert!(plan_keyframe(garbage.to_str().unwrap()).is_err());
    // Truncated real MP4: moov survives, sample read fails or NAL parse
    // fails — either way an Err, never a panic.
    let full = std::fs::read(testdata("video-h264-baseline.mp4")).unwrap();
    let trunc = tmp.path().join("trunc.mp4");
    std::fs::write(&trunc, &full[..full.len() / 3]).unwrap();
    let _ = plan_keyframe(trunc.to_str().unwrap());
    // Empty file.
    let empty = tmp.path().join("empty.mp4");
    std::fs::write(&empty, b"").unwrap();
    assert!(plan_keyframe(empty.to_str().unwrap()).is_err());
}

#[test]
fn h264_baseline_and_high_preserve_all_decoded_planes() {
    for (name, expected) in [
        ("video-h264-baseline.mp4", 0xa66c_8b19),
        ("video-h264-high.mp4", 0x7051_2b0b),
    ] {
        let mut file = std::fs::File::open(testdata(name)).unwrap();
        let track = VideoTrack::read_avc(&mut file).unwrap();
        let mut decoder = Decoder::new();
        decoder
            .decode_nals(track.parameter_sets.iter().map(Vec::as_slice), true)
            .unwrap();
        let mut checksum = crate::checksum::Adler32::new();
        assert_eq!(track.sample_count, 72);
        for id in 1..=track.sample_count {
            let bytes = track
                .read_sample(&mut file, id, MAX_SAMPLE_BYTES)
                .unwrap()
                .unwrap();
            let sample = Sample::new(bytes, track.nal_length_size).unwrap();
            let frame = decoder.decode_nals(sample.nals(), true).unwrap().unwrap();
            for plane in [&frame.y, &frame.u, &frame.v] {
                checksum.write(plane);
            }
        }
        assert_eq!(checksum.finish(), expected, "{name}");
    }
}

#[test]
fn end_to_end_h264_mp4_frame() {
    for name in ["video-h264-baseline.mp4", "video-h264-high.mp4"] {
        let path = testdata(name);
        let jpg = generate_video_thumbnail(&path, 256, 256, 75).unwrap();
        assert!(jpg.starts_with(&[0xFF, 0xD8]), "{name}: JPEG magic");
        let decoded = crate::image::load_from_memory(&jpg).unwrap();
        assert_eq!(
            (decoded.width(), decoded.height()),
            (256, 192),
            "{name}: 320x240 → 256 box"
        );
        // The frame must carry real content (testsrc2 gradients), not a
        // blank/garbage decode.
        let img = decoded.to_rgb8();
        let n = f64::from(img.width() * img.height());
        let mut mean = 0f64;
        for p in img.pixels() {
            mean += (f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])) / 3.0;
        }
        mean /= n;
        let mut var = 0f64;
        for p in img.pixels() {
            let m = (f64::from(p[0]) + f64::from(p[1]) + f64::from(p[2])) / 3.0;
            var += (m - mean) * (m - mean);
        }
        let std_dev = (var / n).sqrt();
        assert!(
            std_dev > 20.0,
            "{name}: decoded frame looks blank (stddev {std_dev:.1})"
        );
    }
}

#[test]
fn h264_stops_before_an_invalid_unneeded_sample() {
    use std::io::{Cursor, Seek};
    let mut file = Cursor::new(std::fs::read(testdata("video-h264-baseline.mp4")).unwrap());
    let track = VideoTrack::read_avc(&mut file).unwrap();
    let second = track
        .read_sample(&mut file, 2, usize::MAX)
        .unwrap()
        .unwrap();
    let offset = file.stream_position().unwrap() as usize - second.len();
    file.get_mut()[offset..offset + track.nal_length_size].fill(0xff);
    let tmp = crate::temporary::tempdir().unwrap();
    let path = tmp.path().join("video.mp4");
    std::fs::write(&path, file.into_inner()).unwrap();
    let expected =
        generate_video_thumbnail(&testdata("video-h264-baseline.mp4"), 256, 256, 75).unwrap();
    assert_eq!(
        generate_video_thumbnail(path.to_str().unwrap(), 256, 256, 75).unwrap(),
        expected
    );
}

#[test]
fn h264_follows_incomplete_samples_only_up_to_the_limit() {
    use std::io::{Cursor, Seek};
    let path = testdata("video-h264-65s.mp4");
    let expected = generate_video_thumbnail(&path, 256, 256, 75).unwrap();
    let mut file = Cursor::new(std::fs::read(path).unwrap());
    let track = VideoTrack::read_avc(&mut file).unwrap();
    let key = track.keyframe_at(u64::from(track.timescale) * 65 / 10);
    // Replace the preceding pictures with filler NALs and move the sync marker back.
    for id in key - 17..key {
        let bytes = track
            .read_sample(&mut file, id, usize::MAX)
            .unwrap()
            .unwrap();
        let start = file.stream_position().unwrap() as usize - bytes.len();
        let sample = Sample::new(bytes, track.nal_length_size).unwrap();
        for unit in sample.units {
            file.get_mut()[start + unit.start] = 12;
        }
    }
    let mut bytes = file.into_inner();
    let sync = bytes.windows(4).position(|tag| tag == b"stss").unwrap() + 16;
    assert_eq!(&bytes[sync..sync + 4], &key.to_be_bytes());
    let tmp = crate::temporary::tempdir().unwrap();
    let path = tmp.path().join("recovery.mp4");
    let mut render = |distance: u32| {
        bytes[sync..sync + 4].copy_from_slice(&(key - distance).to_be_bytes());
        std::fs::write(&path, &bytes).unwrap();
        generate_video_thumbnail(path.to_str().unwrap(), 256, 256, 75)
    };
    assert_eq!(render(16).unwrap(), expected);
    assert!(render(17).is_err());
}

#[test]
fn long_video_targets_ten_percent_timepoint() {
    // 65 s video → timepoint 6.5 s, well past the first GOP: the plan
    // must start at a mid-stream keyframe, not sample 1.
    let plan = plan_keyframe(&testdata("video-h264-65s.mp4")).unwrap();
    assert!(plan.first_sample_id > 1, "expected a mid-stream keyframe");
    assert!(plan.estimated_bytes() > 0);
    use std::io::Seek;
    let (track, file) = plan.follow.as_ref().unwrap();
    let mut cursor = file.try_clone().unwrap();
    let mut reference = std::fs::File::open(testdata("video-h264-65s.mp4")).unwrap();
    track
        .read_sample(&mut reference, plan.first_sample_id, MAX_SAMPLE_BYTES)
        .unwrap()
        .unwrap();
    let jpg = decode_plan_to_jpeg(plan, 256, 256, 75).unwrap();
    assert_eq!(
        cursor.stream_position().unwrap(),
        reference.stream_position().unwrap()
    );
    assert!(crate::image::load_from_memory(&jpg).is_ok());
}

#[test]
fn fragmented_mp4_preserves_the_existing_frame_access_units_and_decoded_pixels() {
    let classic = plan_keyframe(&testdata("video-h264-baseline.mp4")).unwrap();
    let fragmented = plan_keyframe(&testdata("video/video-h264-fragmented.mp4")).unwrap();
    assert_eq!(fragmented.first_sample_id, classic.first_sample_id);
    assert_eq!(fragmented.estimated_bytes(), classic.estimated_bytes());
    assert_eq!(fragmented.frame, classic.frame);
    let classic = full_rgb(&decode_frame(classic).unwrap());
    let fragmented = full_rgb(&decode_frame(fragmented).unwrap());
    assert_eq!(fragmented.raw(), classic.raw());
}

#[test]
fn end_to_end_hevc_mp4_keyframes() {
    for file in [
        "video-h265.mp4",
        "video-h265-hvc1.mp4",
        "video/video-h265-fragmented.mp4",
    ] {
        let path = testdata(file);
        let frame = generate_video_thumbnail(&path, 256, 256, 75).unwrap();
        let image = crate::image::load_from_memory(&frame).unwrap().to_rgb8();
        assert_eq!(image.width().max(image.height()), 256, "{file}");
        assert!(
            image.pixels().any(|pixel| pixel != image.get_pixel(0, 0)),
            "{file}"
        );
    }
}

#[test]
fn streamed_video_thumbnail_pixels_match_full_rgb_for_fit_and_crop() {
    for file in [
        "video-h265.mp4",
        "video-h265-hvc1.mp4",
        "video-h264-high.mp4",
    ] {
        let plan = plan_keyframe(&testdata(file)).unwrap();
        let frame = decode_frame(plan).unwrap();
        let (source_w, source_h) = frame.dimensions();
        for (w, h) in [(256, 256), (73, 97), (31, 29), (640, 480)] {
            let (fit_w, fit_h) = super::super::compute_target_size(source_w, source_h, w, h);
            let expected = scale::resize_to(full_rgb(&frame), fit_w, fit_h);
            assert_eq!(
                render_frame(&frame, (w, h), false, None).unwrap().raw(),
                expected.raw(),
                "{file}, fit {w}x{h}"
            );
            let expected = scale::resize_to_fill(full_rgb(&frame), w, h);
            assert_eq!(
                render_frame(&frame, (w, h), true, None).unwrap().raw(),
                expected.raw(),
                "{file}, crop {w}x{h}"
            );
        }
    }
}

#[test]
fn hevc_color_conversion_reuses_one_rgb_row_across_the_crop() {
    let plan = plan_keyframe(&testdata("video-h265.mp4")).unwrap();
    let decoded = decode_frame(plan).unwrap();
    let full_rgb = full_rgb(&decoded);
    let (pixels, _, _) = full_rgb.raw();
    let DecodedFrame::Hevc(frame) = decoded.as_ref() else {
        panic!("expected HEVC frame");
    };
    let columns = 3..20;
    let rows = 5..38;
    let mut addresses = std::collections::HashSet::new();
    let mut y = rows.start;
    heic_rs::color::rgb8_rows(
        frame,
        columns.clone(),
        rows.clone(),
        MAX_SOURCE_PIXELS,
        |row| {
            let offset = y * frame.width;
            let range =
                ((offset + columns.start) * 3) as usize..((offset + columns.end) * 3) as usize;
            assert_eq!(row, &pixels[range]);
            addresses.insert(row.as_ptr());
            y += 1;
        },
    )
    .unwrap();
    assert_eq!(y, rows.end);
    assert_eq!(addresses.len(), 1);
}

fn patterned_hevc(width: u32, height: u32) -> DecodedFrame {
    use heic_rs::hevc::{ChromaFormat, Frame};
    let (chroma_w, chroma_h) = (width / 2, height / 2);
    let sample = |i: usize| ((i ^ (i / 1531)) % 876 + 64) as u16;
    DecodedFrame::Hevc(Frame {
        width,
        height,
        bit_depth: 10,
        chroma: ChromaFormat::Yuv420,
        y: (0..(width * height) as usize).map(sample).collect(),
        cb: (0..(chroma_w * chroma_h) as usize).map(sample).collect(),
        cr: (0..(chroma_w * chroma_h) as usize)
            .map(|i| sample(i + 511))
            .collect(),
        y_stride: width,
        c_stride: chroma_w,
        color: None,
    })
}

#[test]
#[ignore]
fn video_thumbnail_post_decode_benchmark() {
    use std::hash::{DefaultHasher, Hash, Hasher};
    for (width, height) in [(1920, 1080), (3840, 2160)] {
        for (codec, frame) in [
            ("AVC", DecodedFrame::Avc(patterned_avc(width, height))),
            ("HEVC", patterned_hevc(width as u32, height as u32)),
        ] {
            for (w, h, crop, edge) in [
                (512, 512, false, Some(256)),
                (256, 256, false, None),
                (256, 256, true, None),
                (144, 256, true, None),
            ] {
                let render = || render_frame(&frame, (w, h), crop, edge).unwrap();
                let expected = render();
                let mut hash = DefaultHasher::new();
                expected.raw().hash(&mut hash);
                let mut times = [0.; 11];
                for time in &mut times {
                    let start = std::time::Instant::now();
                    let bitmap = render();
                    *time = start.elapsed().as_secs_f64() * 1000.;
                    assert_eq!(bitmap.raw(), expected.raw());
                }
                times.sort_by(f64::total_cmp);
                println!(
                    "{codec} {width}x{height} {w}x{h}/{crop} hash={:x} render_ms={:.5}",
                    hash.finish(),
                    times[5]
                );
            }
        }
    }
}

#[test]
#[ignore]
fn hevc_4k_thumbnail_post_decode_benchmark() {
    let frame = patterned_hevc(3840, 2160);
    let original = || scale::resize_to_fill(full_rgb(&frame), 256, 256);
    let streamed = || render_frame(&frame, (256, 256), true, None).unwrap();
    assert_eq!(original().raw(), streamed().raw());
    let mut baseline = Vec::new();
    let mut optimized = Vec::new();
    let measure = |func: &dyn Fn() -> Bitmap| {
        let start = std::time::Instant::now();
        for _ in 0..8 {
            std::hint::black_box(func());
        }
        start.elapsed().as_secs_f64() * 1000.
    };
    for round in 0..7 {
        if round % 2 == 0 {
            baseline.push(measure(&original));
            optimized.push(measure(&streamed));
        } else {
            optimized.push(measure(&streamed));
            baseline.push(measure(&original));
        }
    }
    baseline.sort_by(f64::total_cmp);
    optimized.sort_by(f64::total_cmp);
    println!(
        "4k_frames_per_batch=8 rounds=7 baseline_median_ms={:.3} streamed_median_ms={:.3}",
        baseline[3], optimized[3]
    );
}

#[tokio::test]
#[ignore]
async fn thumbnail_stage_benchmark() {
    use crate::media::thumbnails as thumb;
    use std::time::Instant;
    let dir = crate::temporary::tempdir().unwrap();
    let photo = dir.path().join("large.jpg");
    let small = dir.path().join("medium.jpg");
    let png = dir.path().join("screen.png");
    let uhd = dir.path().join("uhd.png");
    let pattern = |x: u32, y: u32| {
        crate::image::Rgb([
            (x / 5 + y / 7) as u8,
            (y / 3 + x / 8) as u8,
            ((x ^ y) / 4) as u8,
        ])
    };
    crate::image::RgbImage::from_fn(4000, 3000, pattern)
        .save(&photo)
        .unwrap();
    let image = crate::image::RgbImage::from_fn(1920, 1080, pattern);
    image.save(&small).unwrap();
    image.save(&png).unwrap();
    crate::image::RgbaImage::from_fn(3840, 2160, |x, y| {
        let [r, g, b] = pattern(x, y).0;
        crate::image::Rgba([r, g, b, (x / 16 + y / 32) as u8])
    })
    .save(&uhd)
    .unwrap();
    for path in [
        photo,
        small,
        png,
        uhd,
        testdata("v-synthetic-prog.jpg").into(),
        testdata("video-h264-high.mp4").into(),
        testdata("video-h265.mp4").into(),
    ] {
        let name = path.file_name().unwrap().to_str().unwrap();
        let file = path.to_str().unwrap();
        let video = name.ends_with(".mp4");
        for edge in [128, 256] {
            let bound = 2 * edge;
            let render = || thumb::render(file, bound, bound, false, Some(edge));
            let expected = render().await.unwrap();
            let mut samples = [[0.; 11]; 5];
            let mut dims = (0, 0);
            for i in 0..11 {
                let start = Instant::now();
                let (prepared, decoded, bitmap, alpha) = if video {
                    let plan = plan_keyframe(file).unwrap();
                    let prepared = Instant::now();
                    let frame = decode_frame(plan).unwrap();
                    let decoded = Instant::now();
                    dims = frame.dimensions();
                    let bitmap = render_frame(&frame, (bound, bound), false, Some(edge)).unwrap();
                    (prepared, decoded, bitmap, false)
                } else {
                    let (input, source) = thumb::inspect_image(file).await.unwrap();
                    let s = source.unwrap();
                    dims = (s.width, s.height);
                    let (w, h) = thumb::target_size(s.width, s.height, (bound, bound), Some(edge));
                    let prepared = Instant::now();
                    let bitmap = thumb::decode_to_target(file, input, s, w, h, None).unwrap();
                    let decoded = Instant::now();
                    (
                        prepared,
                        decoded,
                        scale::resize_to(bitmap, w, h),
                        s.preserve_alpha,
                    )
                };
                let resized = Instant::now();
                let output = thumb::encode_bitmap(bitmap, 85, alpha).unwrap();
                let encoded = Instant::now();
                assert_eq!(output.as_slice(), expected.as_ref());
                let full = Instant::now();
                let result = render().await.unwrap();
                let elapsed = full.elapsed();
                assert_eq!(result, expected);
                for (stage, time) in samples.iter_mut().zip([
                    prepared - start,
                    decoded - prepared,
                    resized - decoded,
                    encoded - resized,
                    elapsed,
                ]) {
                    stage[i] = time.as_secs_f64() * 1000.;
                }
            }
            let medians = samples.map(|mut times| {
                times.sort_by(f64::total_cmp);
                times[5]
            });
            let stages = if name.ends_with(".png") {
                "reference_decode/reference_resize"
            } else {
                "decode/resize"
            };
            println!(
                "{name} {dims:?} edge={edge} prep/{stages}/encode/full_ms={medians:.4?} bytes={}",
                expected.len()
            );
        }
    }
}
