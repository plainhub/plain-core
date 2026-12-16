// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::block::BlockPredictors;
use crate::media::video_coding::mpeg4::predictor::default_neighbour_dc;
use crate::media::video_coding::mpeg4::texture::DcComponent;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockNeighbour {
    pub dc: i32,
    pub qp: u32,
    pub first_row: [i32; 7],
    pub first_column: [i32; 7],
    pub is_intra: bool,
}
impl BlockNeighbour {
    pub fn from_qf(qf: &[[i32; 8]; 8], dc: i32, qp: u32) -> Self {
        let mut first_row = [0i32; 7];
        let mut first_column = [0i32; 7];
        for k in 0..7 {
            first_row[k] = qf[0][k + 1];
            first_column[k] = qf[k + 1][0];
        }
        Self {
            dc,
            qp,
            first_row,
            first_column,
            is_intra: true,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockGridPosition {
    pub component: DcComponent,
    pub chroma_plane: Option<ChromaPlane>,
    pub row: usize,
    pub col: usize,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromaPlane {
    Cb,
    Cr,
}
pub fn block_grid_position(mb_row: usize, mb_col: usize, i: usize) -> BlockGridPosition {
    match i {
        0 => BlockGridPosition {
            component: DcComponent::Luminance,
            chroma_plane: None,
            row: 2 * mb_row,
            col: 2 * mb_col,
        },
        1 => BlockGridPosition {
            component: DcComponent::Luminance,
            chroma_plane: None,
            row: 2 * mb_row,
            col: 2 * mb_col + 1,
        },
        2 => BlockGridPosition {
            component: DcComponent::Luminance,
            chroma_plane: None,
            row: 2 * mb_row + 1,
            col: 2 * mb_col,
        },
        3 => BlockGridPosition {
            component: DcComponent::Luminance,
            chroma_plane: None,
            row: 2 * mb_row + 1,
            col: 2 * mb_col + 1,
        },
        4 => BlockGridPosition {
            component: DcComponent::Chrominance,
            chroma_plane: Some(ChromaPlane::Cb),
            row: mb_row,
            col: mb_col,
        },
        5 => BlockGridPosition {
            component: DcComponent::Chrominance,
            chroma_plane: Some(ChromaPlane::Cr),
            row: mb_row,
            col: mb_col,
        },
        _ => panic!("block_grid_position: i = {i} is not a 4:2:0 block index (0..6)"),
    }
}
#[derive(Debug, Clone)]
pub struct IntraBlockGrid {
    mb_rows: usize,
    mb_cols: usize,
    luma: Vec<Option<BlockNeighbour>>,
    cb: Vec<Option<BlockNeighbour>>,
    cr: Vec<Option<BlockNeighbour>>,
}
impl IntraBlockGrid {
    pub fn new(mb_rows: usize, mb_cols: usize) -> Self {
        let luma_len = 2 * mb_rows * 2 * mb_cols;
        let chroma_len = mb_rows * mb_cols;
        Self {
            mb_rows,
            mb_cols,
            luma: vec![None; luma_len],
            cb: vec![None; chroma_len],
            cr: vec![None; chroma_len],
        }
    }
    fn luma_index(&self, row: usize, col: usize) -> usize {
        row * (2 * self.mb_cols) + col
    }
    fn chroma_index(&self, row: usize, col: usize) -> usize {
        row * self.mb_cols + col
    }
    fn get(&self, pos: BlockGridPosition) -> Option<BlockNeighbour> {
        match pos.component {
            DcComponent::Luminance => {
                if pos.row >= 2 * self.mb_rows || pos.col >= 2 * self.mb_cols {
                    return None;
                }
                self.luma[self.luma_index(pos.row, pos.col)]
            }
            DcComponent::Chrominance => {
                if pos.row >= self.mb_rows || pos.col >= self.mb_cols {
                    return None;
                }
                match pos.chroma_plane.expect("chroma block needs a plane") {
                    ChromaPlane::Cb => self.cb[self.chroma_index(pos.row, pos.col)],
                    ChromaPlane::Cr => self.cr[self.chroma_index(pos.row, pos.col)],
                }
            }
        }
    }
    pub fn record(
        &mut self,
        mb_row: usize,
        mb_col: usize,
        i: usize,
        neighbour: Option<BlockNeighbour>,
    ) {
        let pos = block_grid_position(mb_row, mb_col, i);
        match pos.component {
            DcComponent::Luminance => {
                assert!(pos.row < 2 * self.mb_rows && pos.col < 2 * self.mb_cols);
                let idx = self.luma_index(pos.row, pos.col);
                self.luma[idx] = neighbour;
            }
            DcComponent::Chrominance => {
                assert!(pos.row < self.mb_rows && pos.col < self.mb_cols);
                let idx = self.chroma_index(pos.row, pos.col);
                match pos.chroma_plane.expect("chroma block needs a plane") {
                    ChromaPlane::Cb => self.cb[idx] = neighbour,
                    ChromaPlane::Cr => self.cr[idx] = neighbour,
                }
            }
        }
    }
    fn neighbour_at(
        &self,
        here: BlockGridPosition,
        row: isize,
        col: isize,
    ) -> Option<BlockNeighbour> {
        if row < 0 || col < 0 {
            return None;
        }
        let pos = BlockGridPosition {
            component: here.component,
            chroma_plane: here.chroma_plane,
            row: row as usize,
            col: col as usize,
        };
        match self.get(pos) {
            Some(nb) if nb.is_intra => Some(nb),
            _ => None,
        }
    }
    pub fn predictors_for(
        &self,
        mb_row: usize,
        mb_col: usize,
        i: usize,
        bits_per_pixel: u32,
        quantiser_scale: u32,
    ) -> BlockPredictors {
        let here = block_grid_position(mb_row, mb_col, i);
        let row = here.row as isize;
        let col = here.col as isize;
        let a = self.neighbour_at(here, row, col - 1);
        let b = self.neighbour_at(here, row - 1, col - 1);
        let c = self.neighbour_at(here, row - 1, col);
        let default_dc = default_neighbour_dc(bits_per_pixel);
        BlockPredictors {
            fa_dc: a.map(|n| n.dc).unwrap_or(default_dc),
            fb_dc: b.map(|n| n.dc).unwrap_or(default_dc),
            fc_dc: c.map(|n| n.dc).unwrap_or(default_dc),
            qp_a: a.map(|n| n.qp).unwrap_or(quantiser_scale),
            qp_c: c.map(|n| n.qp).unwrap_or(quantiser_scale),
            a_first_column: a.map(|n| n.first_column),
            c_first_row: c.map(|n| n.first_row),
        }
    }
}
