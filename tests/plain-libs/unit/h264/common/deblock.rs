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
