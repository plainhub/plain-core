// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::motion::{FieldPredCandidate, MotionVector};
const fn div2_round(x: i32) -> i32 {
    (x >> 1) | (x & 1)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub enum MbMv {
    Absent,
    OneMv(MotionVector),
    FourMv([MotionVector; 4]),
    Field {
        top: MotionVector,
        bottom: MotionVector,
    },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]

pub struct MbMvRecord {
    pub content: MbMv,
    pub transparent: [bool; 4],
}
impl MbMvRecord {
    pub fn one_mv(mv: MotionVector) -> Self {
        Self {
            content: MbMv::OneMv(mv),
            transparent: [false; 4],
        }
    }
    pub fn four_mv(mvs: [MotionVector; 4]) -> Self {
        Self {
            content: MbMv::FourMv(mvs),
            transparent: [false; 4],
        }
    }
    pub fn field(top: MotionVector, bottom: MotionVector) -> Self {
        Self {
            content: MbMv::Field { top, bottom },
            transparent: [false; 4],
        }
    }
    pub fn absent() -> Self {
        Self {
            content: MbMv::Absent,
            transparent: [true; 4],
        }
    }
}
#[derive(Debug, Clone)]

pub struct MvGrid {
    mb_rows: usize,
    mb_cols: usize,
    cells: Vec<MbMvRecord>,
}

pub const LUMA_BLOCKS_PER_MB: usize = 4;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MvGridError {
    RowOutOfBounds { mb_row: usize, mb_rows: usize },
    ColOutOfBounds { mb_col: usize, mb_cols: usize },
    InvalidBlockIndex(usize),
}
impl core::fmt::Display for MvGridError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::RowOutOfBounds { mb_row, mb_rows } => write!(
                f,
                "mv-grid row {mb_row} is out of bounds (grid has {mb_rows} rows)"
            ),
            Self::ColOutOfBounds { mb_col, mb_cols } => write!(
                f,
                "mv-grid col {mb_col} is out of bounds (grid has {mb_cols} cols)"
            ),
            Self::InvalidBlockIndex(i) => write!(
                f,
                "block_index {i} is not a Figure 6-8 luminance sub-block (0..=3)"
            ),
        }
    }
}
impl std::error::Error for MvGridError {}
impl MvGrid {
    pub fn new(mb_rows: usize, mb_cols: usize) -> Self {
        Self {
            mb_rows,
            mb_cols,
            cells: vec![MbMvRecord::absent(); mb_rows.saturating_mul(mb_cols)],
        }
    }
    #[inline]
    fn cell_index(&self, mb_row: usize, mb_col: usize) -> usize {
        mb_row * self.mb_cols + mb_col
    }
    pub fn record(
        &mut self,
        mb_row: usize,
        mb_col: usize,
        record: MbMvRecord,
    ) -> Result<(), MvGridError> {
        if mb_row >= self.mb_rows {
            return Err(MvGridError::RowOutOfBounds {
                mb_row,
                mb_rows: self.mb_rows,
            });
        }
        if mb_col >= self.mb_cols {
            return Err(MvGridError::ColOutOfBounds {
                mb_col,
                mb_cols: self.mb_cols,
            });
        }
        let idx = self.cell_index(mb_row, mb_col);
        self.cells[idx] = record;
        Ok(())
    }
    pub fn record_one_mv(
        &mut self,
        mb_row: usize,
        mb_col: usize,
        mv: MotionVector,
    ) -> Result<(), MvGridError> {
        self.record(mb_row, mb_col, MbMvRecord::one_mv(mv))
    }
    pub fn record_four_mv(
        &mut self,
        mb_row: usize,
        mb_col: usize,
        mvs: [MotionVector; LUMA_BLOCKS_PER_MB],
    ) -> Result<(), MvGridError> {
        self.record(mb_row, mb_col, MbMvRecord::four_mv(mvs))
    }
    pub fn record_field(
        &mut self,
        mb_row: usize,
        mb_col: usize,
        top: MotionVector,
        bottom: MotionVector,
    ) -> Result<(), MvGridError> {
        self.record(mb_row, mb_col, MbMvRecord::field(top, bottom))
    }
    pub fn record_absent(&mut self, mb_row: usize, mb_col: usize) -> Result<(), MvGridError> {
        self.record(mb_row, mb_col, MbMvRecord::absent())
    }
    fn sub_block_mv(&self, sub_row: isize, sub_col: isize) -> Option<MotionVector> {
        if sub_row < 0 || sub_col < 0 {
            return None;
        }
        let sub_row = sub_row as usize;
        let sub_col = sub_col as usize;
        if sub_row >= 2 * self.mb_rows || sub_col >= 2 * self.mb_cols {
            return None;
        }
        let mb_row = sub_row / 2;
        let mb_col = sub_col / 2;
        let row_bit = sub_row & 1;
        let col_bit = sub_col & 1;
        let block_idx = 2 * row_bit + col_bit;
        let cell = &self.cells[self.cell_index(mb_row, mb_col)];
        if cell.transparent[block_idx] {
            return None;
        }
        match cell.content {
            MbMv::Absent => None,
            MbMv::OneMv(mv) => Some(mv),
            MbMv::FourMv(mvs) => Some(mvs[block_idx]),
            MbMv::Field { top, bottom } => Some(MotionVector {
                x: div2_round(top.x + bottom.x),
                y: div2_round(top.y + bottom.y),
            }),
        }
    }
    fn field_candidate_at(&self, sub_row: isize, sub_col: isize) -> FieldPredCandidate {
        if sub_row < 0 || sub_col < 0 {
            return FieldPredCandidate::Invalid;
        }
        let sub_row = sub_row as usize;
        let sub_col = sub_col as usize;
        if sub_row >= 2 * self.mb_rows || sub_col >= 2 * self.mb_cols {
            return FieldPredCandidate::Invalid;
        }
        let mb_row = sub_row / 2;
        let mb_col = sub_col / 2;
        let row_bit = sub_row & 1;
        let col_bit = sub_col & 1;
        let block_idx = 2 * row_bit + col_bit;
        let cell = &self.cells[self.cell_index(mb_row, mb_col)];
        if cell.transparent[block_idx] {
            return FieldPredCandidate::Invalid;
        }
        match cell.content {
            MbMv::Absent => FieldPredCandidate::Invalid,
            MbMv::OneMv(mv) => FieldPredCandidate::Frame(mv),
            MbMv::FourMv(mvs) => FieldPredCandidate::Frame(mvs[block_idx]),
            MbMv::Field { top, bottom } => FieldPredCandidate::Field { top, bottom },
        }
    }
    pub fn predictor_candidates(
        &self,
        mb_row: usize,
        mb_col: usize,
        block_index: usize,
    ) -> Result<[Option<MotionVector>; 3], MvGridError> {
        if mb_row >= self.mb_rows {
            return Err(MvGridError::RowOutOfBounds {
                mb_row,
                mb_rows: self.mb_rows,
            });
        }
        if mb_col >= self.mb_cols {
            return Err(MvGridError::ColOutOfBounds {
                mb_col,
                mb_cols: self.mb_cols,
            });
        }
        if block_index >= LUMA_BLOCKS_PER_MB {
            return Err(MvGridError::InvalidBlockIndex(block_index));
        }
        let r = mb_row as isize;
        let c = mb_col as isize;
        let (p1, p2, p3) = match block_index {
            0 => (
                (2 * r, 2 * c - 1),
                (2 * r - 1, 2 * c),
                (2 * r - 1, 2 * c + 2),
            ),
            1 => (
                (2 * r, 2 * c),
                (2 * r - 1, 2 * c + 1),
                (2 * r - 1, 2 * c + 2),
            ),
            2 => ((2 * r + 1, 2 * c - 1), (2 * r, 2 * c), (2 * r, 2 * c + 1)),
            3 => ((2 * r + 1, 2 * c), (2 * r, 2 * c), (2 * r, 2 * c + 1)),
            _ => unreachable!(),
        };
        Ok([
            self.sub_block_mv(p1.0, p1.1),
            self.sub_block_mv(p2.0, p2.1),
            self.sub_block_mv(p3.0, p3.1),
        ])
    }
    pub fn field_predictor_candidates(
        &self,
        mb_row: usize,
        mb_col: usize,
    ) -> Result<[FieldPredCandidate; 3], MvGridError> {
        if mb_row >= self.mb_rows {
            return Err(MvGridError::RowOutOfBounds {
                mb_row,
                mb_rows: self.mb_rows,
            });
        }
        if mb_col >= self.mb_cols {
            return Err(MvGridError::ColOutOfBounds {
                mb_col,
                mb_cols: self.mb_cols,
            });
        }
        let r = mb_row as isize;
        let c = mb_col as isize;
        let p1 = (2 * r, 2 * c - 1);
        let p2 = (2 * r - 1, 2 * c);
        let p3 = (2 * r - 1, 2 * c + 2);
        Ok([
            self.field_candidate_at(p1.0, p1.1),
            self.field_candidate_at(p2.0, p2.1),
            self.field_candidate_at(p3.0, p3.1),
        ])
    }
}
