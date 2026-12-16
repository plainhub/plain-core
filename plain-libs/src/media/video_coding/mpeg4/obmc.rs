// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
pub const OBMC_H0: [[u8; 8]; 8] = [
    [4, 5, 5, 5, 5, 5, 5, 4],
    [5, 5, 5, 5, 5, 5, 5, 5],
    [5, 5, 6, 6, 6, 6, 5, 5],
    [5, 5, 6, 6, 6, 6, 5, 5],
    [5, 5, 6, 6, 6, 6, 5, 5],
    [5, 5, 6, 6, 6, 6, 5, 5],
    [5, 5, 5, 5, 5, 5, 5, 5],
    [4, 5, 5, 5, 5, 5, 5, 4],
];
pub const OBMC_H1: [[u8; 8]; 8] = [
    [2, 2, 2, 2, 2, 2, 2, 2],
    [1, 1, 2, 2, 2, 2, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 1, 1, 1, 1, 1, 1],
    [1, 1, 2, 2, 2, 2, 1, 1],
    [2, 2, 2, 2, 2, 2, 2, 2],
];
pub const OBMC_H2: [[u8; 8]; 8] = [
    [2, 1, 1, 1, 1, 1, 1, 2],
    [2, 2, 1, 1, 1, 1, 2, 2],
    [2, 2, 1, 1, 1, 1, 2, 2],
    [2, 2, 1, 1, 1, 1, 2, 2],
    [2, 2, 1, 1, 1, 1, 2, 2],
    [2, 2, 1, 1, 1, 1, 2, 2],
    [2, 2, 1, 1, 1, 1, 2, 2],
    [2, 1, 1, 1, 1, 1, 1, 2],
];
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ObmcMv {
    pub x: i32,
    pub y: i32,
}
impl ObmcMv {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
    pub const ZERO: Self = Self { x: 0, y: 0 };
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteBlockKind {
    Inter(ObmcMv),
    NotCoded,
    Intra,
    Absent,
}
impl RemoteBlockKind {
    pub fn resolved(self, current_mv: ObmcMv) -> ObmcMv {
        match self {
            Self::Inter(mv) => mv,
            Self::NotCoded => ObmcMv::ZERO,
            Self::Intra => current_mv,
            Self::Absent => current_mv,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObmcNeighbourhood {
    pub above: RemoteBlockKind,
    pub below: RemoteBlockKind,
    pub left: RemoteBlockKind,
    pub right: RemoteBlockKind,
    pub current_block_at_mb_bottom: bool,
}
impl ObmcNeighbourhood {
    fn mv1_at(&self, row: usize, current_mv: ObmcMv) -> ObmcMv {
        if row < 4 {
            self.above.resolved(current_mv)
        } else if self.current_block_at_mb_bottom {
            current_mv
        } else {
            self.below.resolved(current_mv)
        }
    }
    fn mv2_at(&self, col: usize, current_mv: ObmcMv) -> ObmcMv {
        if col < 4 {
            self.left.resolved(current_mv)
        } else {
            self.right.resolved(current_mv)
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObmcConfig {
    pub enabled: bool,
}
impl ObmcConfig {
    pub const fn enabled() -> Self {
        Self { enabled: true }
    }
}
pub fn obmc_predict_block<P, S>(
    current_mv: ObmcMv,
    neighbours: ObmcNeighbourhood,
    cfg: ObmcConfig,
    mut sample: S,
) -> [[P; 8]; 8]
where
    P: crate::media::video_coding::mpeg4::sample::Sample,
    S: FnMut(ObmcMv, usize, usize) -> P,
{
    let mut block = [[P::ZERO; 8]; 8];
    for j in 0..8 {
        for i in 0..8 {
            let q = sample(current_mv, i, j);
            if !cfg.enabled {
                block[j][i] = q;
                continue;
            }
            let mv1 = neighbours.mv1_at(j, current_mv);
            let mv2 = neighbours.mv2_at(i, current_mv);
            let r = sample(mv1, i, j);
            let s = sample(mv2, i, j);
            let h0 = OBMC_H0[j][i] as u32;
            let h1 = OBMC_H1[j][i] as u32;
            let h2 = OBMC_H2[j][i] as u32;
            let weighted = (q.working() as u32) * h0
                + (r.working() as u32) * h1
                + (s.working() as u32) * h2
                + 4;
            block[j][i] = P::narrow((weighted / 8) as i32);
        }
    }
    block
}
