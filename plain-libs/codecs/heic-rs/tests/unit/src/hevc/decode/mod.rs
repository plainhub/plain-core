use super::*;
use crate::hevc::synth::picture_fmt;

thread_local! {
    static PLANES: std::cell::Cell<[*const u16; 3]> = const { std::cell::Cell::new([std::ptr::null(); 3]) };
}

pub(super) fn record_planes(pic: &Picture) {
    PLANES.set([&pic.y, &pic.cb, &pic.cr].map(|plane| plane.data.as_ptr()));
}

#[test]
fn uncropped_decode_reuses_reconstructed_planes() {
    for chroma in 0..=3 {
        for depth in [8, 10] {
            let (sets, slice) = picture_fmt(128, 64, chroma, depth);
            let sets = sets.iter().map(Vec::as_slice).collect::<Vec<_>>();
            let frame = crate::hevc::decode_still(&sets, &[&slice]).unwrap();
            let planes = [&frame.y, &frame.cb, &frame.cr];
            assert_eq!(planes.map(|plane| plane.as_ptr()), PLANES.get());
            assert!(planes.into_iter().flatten().all(|&v| v == 1 << (depth - 1)));
        }
    }
}

#[test]
fn conformance_window_keeps_only_visible_samples() {
    for chroma in 0..=3 {
        let (sets, _) = picture_fmt(64, 64, chroma, 10);
        let sets = sets.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let mut sps = ParameterSets::parse(&sets).unwrap().sps.remove(0);
        for window in [[2, 4, 6, 8], [0, 0, 0, 8], [0, 0, 4, 0]] {
            sps.crop = window;
            let [l, r, t, b] = window;
            let mut pic = Picture::new(64, 64, sps.sub_w, sps.sub_h).unwrap();
            for (index, plane) in [&mut pic.y, &mut pic.cb, &mut pic.cr]
                .into_iter()
                .enumerate()
            {
                for (i, v) in plane.data.iter_mut().enumerate() {
                    *v = (index * 4096 + i) as u16;
                }
            }
            let frame = crop(pic, &sps);
            assert_eq!(
                (frame.width, frame.height),
                ((64 - l - r) as u32, (64 - t - b) as u32)
            );
            for (index, data) in [&frame.y, &frame.cb, &frame.cr].into_iter().enumerate() {
                if index != 0 && chroma == 0 {
                    assert!(data.is_empty());
                    continue;
                }
                let (sw, sh) = if index == 0 {
                    (1, 1)
                } else {
                    (sps.sub_w, sps.sub_h)
                };
                let expected = (t / sh..(64 - b) / sh).flat_map(|y| {
                    (l / sw..(64 - r) / sw).map(move |x| (index * 4096 + y * (64 / sw) + x) as u16)
                });
                assert!(data.iter().copied().eq(expected));
            }
        }
    }
}
