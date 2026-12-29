use super::*;

thread_local! {
    pub(super) static EXPANDED_ROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static EXPANDED_WIDTH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn cropped_chroma_matches_full_rows_and_expands_only_requested_columns() {
    use ChromaFormat::*;
    for chroma in [Yuv420, Yuv422, Yuv444, Monochrome] {
        for width in [1, 16, 17] {
            let height = 19;
            let (cw, ch) = chroma.chroma_size(width, height);
            let samples = |len: u32, offset: u32| {
                (0..len)
                    .map(|i| ((i * 503 + offset) % 1024) as u16)
                    .collect()
            };
            let frame = Frame {
                width,
                height,
                bit_depth: 10,
                chroma,
                y_stride: width + 3,
                c_stride: cw + 2,
                y: samples((width + 3) * height, 11),
                cb: samples((cw + 2) * ch, 27),
                cr: samples((cw + 2) * ch, 743),
                color: None,
            };
            let mut full = Vec::new();
            EXPANDED_ROWS.set(0);
            rgb8_rows(&frame, 0..width, 0..height, 1000, |row| {
                full.extend_from_slice(row)
            })
            .unwrap();
            assert_eq!(EXPANDED_ROWS.get(), ch as usize, "{chroma:?}");
            for left in 0..width {
                for right in left + 1..=width {
                    EXPANDED_WIDTH.set(0);
                    let mut y = 1;
                    rgb8_rows(&frame, left..right, 1..height, 1000, |row| {
                        let start = ((y * width + left) * 3) as usize;
                        assert_eq!(
                            row,
                            &full[start..start + row.len()],
                            "{chroma:?} {left}..{right} y={y}"
                        );
                        y += 1;
                    })
                    .unwrap();
                    assert_eq!(y, height);
                    let expected = if chroma == Monochrome {
                        0
                    } else {
                        (right - left) as usize
                    };
                    assert_eq!(EXPANDED_WIDTH.get(), expected, "{chroma:?} {left}..{right}");
                }
            }
        }
    }
}

#[test]
fn invalid_regions_and_oversized_sources_emit_no_rows() {
    let frame = Frame {
        width: 3,
        height: 2,
        bit_depth: 8,
        chroma: ChromaFormat::Yuv420,
        y_stride: 3,
        c_stride: 2,
        y: vec![128; 6],
        cb: vec![0, 255],
        cr: vec![255, 0],
        color: None,
    };
    for (columns, rows, limit) in [
        (0..0, 0..1, 6),
        (1..4, 0..1, 6),
        (1..2, 1..3, 6),
        (1..2, 0..1, 5),
    ] {
        assert!(rgb8_rows(&frame, columns, rows, limit, |_| panic!("unexpected row")).is_err());
    }
    rgb8_rows(&frame, 0..1, 1..1, 6, |_| panic!("empty region")).unwrap();
}

#[test]
#[ignore]
fn horizontal_chroma_benchmark() {
    use crate::upsample::{horizontal, horizontal_region};
    let samples: Vec<_> = (0..960 * 1080)
        .map(|i| ((i * 73 + i / 31) % 1024) as u16)
        .collect();
    for width in [1080, 607] {
        let left = (1920 - width) / 2;
        let mut full = vec![0; 1920];
        let mut crop = vec![0; width];
        for row in samples.chunks_exact(960) {
            horizontal(&mut full, row, 1);
            horizontal_region(&mut crop, row, 1, left);
            assert_eq!(&full[left..left + width], crop);
        }
        let mut times = [Vec::new(), Vec::new()];
        for round in 0..9 {
            let mut batch = [Vec::new(), Vec::new()];
            for i in 0..16 {
                for j in 0..2 {
                    let variant = (j + round) % 2;
                    let start = std::time::Instant::now();
                    if variant == 0 {
                        for row in samples.chunks_exact(960) {
                            horizontal(&mut full, row, 1);
                            std::hint::black_box(&full[left..left + width]);
                        }
                    } else {
                        for row in samples.chunks_exact(960) {
                            horizontal_region(&mut crop, row, 1, left);
                            std::hint::black_box(&crop);
                        }
                    }
                    if i != 0 {
                        batch[variant].push(start.elapsed().as_nanos());
                    }
                }
            }
            for (values, group) in times.iter_mut().zip(&mut batch) {
                group.sort_unstable();
                values.push(group[7]);
            }
        }
        let [full_ns, crop_ns] = times.map(|mut v| {
            v.sort_unstable();
            v[4]
        });
        println!("width={width} full_ns={full_ns} crop_ns={crop_ns}");
    }
}
