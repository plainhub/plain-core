// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BlockDeblockInfo {
    pub is_intra: bool,
    pub has_nz_coeff: bool,
    pub ref_poc: [Option<i32>; 2],
    pub mv: [[i16; 2]; 2],
}
#[must_use]
pub fn compute_bs(p: &BlockDeblockInfo, q: &BlockDeblockInfo, is_mb_edge: bool) -> u8 {
    if p.is_intra || q.is_intra {
        return if is_mb_edge { 4 } else { 3 };
    }
    if p.has_nz_coeff || q.has_nz_coeff {
        return 2;
    }
    let same_direct = p.ref_poc[0] == q.ref_poc[0]
        && p.ref_poc[1] == q.ref_poc[1]
        && mv_close(p.ref_poc[0], p.mv[0], q.mv[0])
        && mv_close(p.ref_poc[1], p.mv[1], q.mv[1]);
    if same_direct {
        return 0;
    }
    let same_swapped = p.ref_poc[0] == q.ref_poc[1]
        && p.ref_poc[1] == q.ref_poc[0]
        && mv_close(p.ref_poc[0], p.mv[0], q.mv[1])
        && mv_close(p.ref_poc[1], p.mv[1], q.mv[0]);
    if same_swapped {
        return 0;
    }
    1
}
#[inline]
fn mv_close(ref_poc: Option<i32>, a: [i16; 2], b: [i16; 2]) -> bool {
    if ref_poc.is_none() {
        return true;
    }
    (i32::from(a[0]) - i32::from(b[0])).abs() < 4 && (i32::from(a[1]) - i32::from(b[1])).abs() < 4
}
