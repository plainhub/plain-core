use super::*;
use crate::include::common::bitdepth::BitDepth8;
use crate::include::dav1d::picture::Rav1dPictureDataComponent;
use crate::src::align::Align64;

thread_local! {
    pub(super) static SCRATCH: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn check<const W: usize, const H: usize>() {
    let mut pixels = Align64([128u8; 64 * 64]);
    let plane = Rav1dPictureDataComponent::wrap_buf::<BitDepth8>(&mut pixels.0, 64);
    let mut coeff = [0i16; 32 * 32];
    coeff[0] = 512;
    coeff[1] = -128;
    SCRATCH.set(0);
    inv_txfm_add_rust::<W, H, DCT_DCT, BitDepth8>(
        plane.with_offset::<BitDepth8>(),
        &mut coeff,
        1,
        BitDepth8::new(()),
    );
    assert_eq!(SCRATCH.get(), W * H);
    assert!(coeff.iter().all(|&v| v == 0));
    assert!(pixels.0.iter().any(|&v| v != 128));
    for (y, row) in pixels.0.chunks_exact(64).enumerate() {
        let end = if y < H { W } else { 0 };
        assert!(row[end..].iter().all(|&v| v == 128));
    }
}

#[test]
fn inverse_transform_scratch_matches_the_block() {
    check::<4, 4>();
    check::<4, 8>();
    check::<4, 16>();
    check::<8, 4>();
    check::<8, 8>();
    check::<8, 16>();
    check::<8, 32>();
    check::<16, 4>();
    check::<16, 8>();
    check::<16, 16>();
    check::<16, 32>();
    check::<16, 64>();
    check::<32, 8>();
    check::<32, 16>();
    check::<32, 32>();
    check::<32, 64>();
    check::<64, 16>();
    check::<64, 32>();
    check::<64, 64>();
}
