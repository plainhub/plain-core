use super::*;
use crate::include::common::bitdepth::BitDepth8;
use crate::include::dav1d::picture::Rav1dPictureDataComponent;
use crate::src::align::Align64;

thread_local! {
    pub(super) static ROW_TRANSFORMS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static COL_TRANSFORMS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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

#[test]
fn sparse_dct_transforms_only_nonconstant_lines() {
    for (index, rows, cols) in [(8, 1, 0), (1, 0, 1), (9, 1, 8)] {
        let mut pixels = Align64([128u8; 64 * 8]);
        let plane = Rav1dPictureDataComponent::wrap_buf::<BitDepth8>(&mut pixels.0, 64);
        let mut coeff = [0i16; 64];
        coeff[0] = 512;
        coeff[index] = -128;
        ROW_TRANSFORMS.set(0);
        COL_TRANSFORMS.set(0);
        inv_txfm_add_rust::<8, 8, DCT_DCT, BitDepth8>(
            plane.with_offset::<BitDepth8>(),
            &mut coeff,
            3,
            BitDepth8::new(()),
        );
        assert_eq!(coeff, [0; 64]);
        assert_eq!(ROW_TRANSFORMS.get(), rows);
        assert_eq!(COL_TRANSFORMS.get(), cols);
        for row in pixels.0.chunks_exact(64) {
            assert_eq!(&row[8..], &[128; 56]);
        }
    }
}

#[test]
fn sparse_dct_matches_full_two_pass_transform() {
    for (index, ac) in [
        (1, -128),
        (8, -128),
        (9, -128),
        (7, 32767),
        (56, -32768),
        (63, 1),
    ] {
        let mut pixels = Align64([0u8; 64 * 8]);
        for (i, pixel) in pixels.0.iter_mut().enumerate() {
            *pixel = i.wrapping_mul(37) as u8;
        }
        let mut expected = pixels.0;
        let mut coeff = [0i16; 64];
        coeff[0] = -513;
        coeff[index] = ac;
        let mut block = [0i32; 64];
        for y in 0..8 {
            for x in 0..8 {
                block[y * 8 + x] = i32::from(coeff[x * 8 + y]);
            }
            rav1d_inv_dct8_1d_c(&mut block[y * 8..], NonZeroUsize::MIN, -32768, 32767);
        }
        for v in &mut block {
            *v = (*v + 1) >> 1;
        }
        for x in 0..8 {
            rav1d_inv_dct8_1d_c(
                &mut block[x..],
                NonZeroUsize::new(8).unwrap(),
                -32768,
                32767,
            );
        }
        for (y, row) in expected.chunks_exact_mut(64).enumerate() {
            for x in 0..8 {
                row[x] = (i32::from(row[x]) + ((block[8 * y + x] + 8) >> 4)).clamp(0, 255) as u8;
            }
        }
        let plane = Rav1dPictureDataComponent::wrap_buf::<BitDepth8>(&mut pixels.0, 64);
        inv_txfm_add_rust::<8, 8, DCT_DCT, BitDepth8>(
            plane.with_offset::<BitDepth8>(),
            &mut coeff,
            63,
            BitDepth8::new(()),
        );
        assert_eq!(pixels.0, expected, "coefficient {index}");
        assert_eq!(coeff, [0; 64]);
    }
}
