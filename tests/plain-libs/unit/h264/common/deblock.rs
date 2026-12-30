use super::*;

#[test]
fn intra_blocks_skip_motion_and_residual_reads() {
    let info = BlockInfo {
        inter: &[false],
        nnz: &[],
        mv: &[],
        ref_id: &[],
        mv1: &[],
        ref_id1: &[],
        w4: 4,
        poc0: &[],
        poc1: &[],
    };
    assert!(!pack_mb(&info, 0, 0, true).inter);
}

#[test]
fn inter_nonzero_flags_cover_exactly_one_transform() {
    for index in 0..16 {
        let mut nnz = [0; 16];
        nnz[index] = 3;
        let info = BlockInfo {
            inter: &[true],
            nnz: &nnz,
            mv: &[(0, 0); 16],
            ref_id: &[0; 16],
            mv1: &[],
            ref_id1: &[],
            w4: 4,
            poc0: &[],
            poc1: &[],
        };
        assert_eq!(pack_mb(&info, 0, 0, false).nnz_mask, 1 << index);
        let packed = pack_mb(&info, 0, 0, true);
        for block in 0..16 {
            let same = block / 8 == index / 8 && block % 4 / 2 == index % 4 / 2;
            assert_eq!(packed.nnz_mask & (1 << block) != 0, same);
        }
    }
}

#[test]
fn deblock_preserves_luma_and_chroma_samples_in_both_directions() {
    for vertical in [true, false] {
        for (edge, strength, qp, luma, chroma) in [
            (0, 4, [51, 15, 15, 15], [91, 92, 93, 95, 96, 97], [92, 96]),
            (2, 3, [40; 4], [90, 92, 93, 95, 96, 98], [93, 95]),
        ] {
            let mut blocks = [MbBs::default(); 4];
            let edges = if vertical {
                &mut blocks[1].v
            } else {
                &mut blocks[2].h
            };
            edges[edge] = [strength, 0, 0, 0];
            let boundary = 16 + edge * 4;
            let axis = |i: usize, width| if vertical { i % width } else { i / width };
            let mut y: [u8; 1024] =
                std::array::from_fn(|i| if axis(i, 32) < boundary { 90 } else { 98 });
            let mut u: [u8; 256] =
                std::array::from_fn(|i| if axis(i, 16) < boundary / 2 { 90 } else { 98 });
            let mut v = u.map(|p| if p == 90 { 0 } else { 255 });
            let (mut expected_y, mut expected_u, expected_v) = (y, u, v);
            let index = |x, line, width| {
                if vertical {
                    line * width + x
                } else {
                    x * width + line
                }
            };
            for line in 0..4 {
                for (i, value) in luma.into_iter().enumerate() {
                    expected_y[index(boundary - 3 + i, line, 32)] = value;
                }
            }
            for line in 0..2 {
                for (i, value) in chroma.into_iter().enumerate() {
                    expected_u[index(boundary / 2 - 1 + i, line, 16)] = value;
                }
            }
            filter_frame_rows(
                &mut y,
                &mut u,
                &mut v,
                2,
                0..2,
                &qp,
                0,
                0,
                0,
                &blocks,
                &[true; 4],
            );
            assert_eq!(y, expected_y);
            assert_eq!(u, expected_u);
            assert_eq!(v, expected_v);
        }
    }
}
