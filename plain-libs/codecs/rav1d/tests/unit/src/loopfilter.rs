use super::*;
use crate::include::common::bitdepth::BitDepth8;
use crate::include::dav1d::picture::Rav1dPictureDataComponent;
use crate::src::align::Align64;

thread_local! {
    pub(super) static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn wide_filter_stops_at_the_first_rejected_ring() {
    for (tap, delta, reads) in [(0, 21, 4), (2, 21, 6), (3, 21, 8), (2, 20, 8), (3, 1, 14)] {
        for (across, along) in [(1isize, 16isize), (16, 1)] {
            let mut buf = Align64([100u8; 256]);
            for line in 0..4 {
                buf.0[(line * along + (8 + tap) * across) as usize] += delta;
            }
            let expected = buf.0;
            let component = Rav1dPictureDataComponent::wrap_buf::<BitDepth8>(&mut buf.0, 16);
            let dst = component.with_offset::<BitDepth8>() + 8 * across;
            READS.set(0);
            loop_filter(dst, 40, 20, 1, along, across, 16, BitDepth8::new(()));
            assert_eq!(READS.get(), 4 * reads, "tap {tap}, delta {delta}");
            if delta == 1 {
                assert_eq!(buf.0, [100; 256]);
            } else {
                assert_eq!(buf.0, expected);
            }
        }
    }
}
