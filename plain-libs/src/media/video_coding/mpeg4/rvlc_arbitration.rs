// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
pub const RVLC_THRESHOLD: i64 = 90;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RvlcStrategy {
    Strategy1,
    Strategy2,
    Strategy3,
    Strategy4,
}
#[derive(Debug, Clone)]
pub struct RvlcArbitrationInput {
    pub total_mbs: usize,
    pub total_bits: i64,
    pub forward_bits: i64,
    pub backward_bits: i64,
    pub forward_complete_mbs: usize,
    pub backward_complete_mbs: usize,
    pub forward_mb_bits: Vec<i64>,
    pub backward_mb_bits: Vec<i64>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RvlcArbitration {
    pub strategy: RvlcStrategy,
    pub keep_front: usize,
    pub keep_back: usize,
}
fn mb_count_for_bits(cumulative: &[i64], s: i64) -> usize {
    if s <= 0 {
        return 0;
    }
    cumulative.partition_point(|&c| c <= s)
}
impl RvlcArbitrationInput {
    pub fn f_mb(&self, s: i64) -> usize {
        mb_count_for_bits(&self.forward_mb_bits, s)
    }
    pub fn b_mb(&self, s: i64) -> usize {
        mb_count_for_bits(&self.backward_mb_bits, s)
    }
}
impl RvlcArbitration {
    pub fn select(input: &RvlcArbitrationInput) -> Self {
        let n = input.total_mbs;
        let l = input.total_bits;
        let l1 = input.forward_bits;
        let l2 = input.backward_bits;
        let n1 = input.forward_complete_mbs;
        let n2 = input.backward_complete_mbs;
        let bits_overlap = l1 + l2 >= l;
        let mbs_overlap = n1 + n2 >= n;
        let (strategy, raw_front, raw_back) = match (bits_overlap, mbs_overlap) {
            (false, false) => (
                RvlcStrategy::Strategy1,
                input.f_mb(l1 - RVLC_THRESHOLD) as i64,
                input.b_mb(l2 - RVLC_THRESHOLD) as i64,
            ),
            (false, true) => (
                RvlcStrategy::Strategy2,
                n as i64 - n2 as i64 - 1,
                n as i64 - n1 as i64 - 1,
            ),
            (true, false) => (
                RvlcStrategy::Strategy3,
                n as i64 - input.b_mb(l2) as i64,
                n as i64 - input.f_mb(l1) as i64,
            ),
            (true, true) => (
                RvlcStrategy::Strategy4,
                (n as i64 - input.b_mb(l2) as i64).min(n as i64 - n2 as i64 - 1),
                (n as i64 - input.f_mb(l1) as i64).min(n as i64 - n1 as i64 - 1),
            ),
        };
        let n_i = n as i64;
        let mut keep_front = raw_front.clamp(0, n_i);
        let keep_back = raw_back.clamp(0, n_i);
        if keep_front + keep_back > n_i {
            keep_front = n_i - keep_back;
        }
        RvlcArbitration {
            strategy,
            keep_front: keep_front as usize,
            keep_back: keep_back as usize,
        }
    }
}
