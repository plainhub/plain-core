// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::block::{InterMacroblock, IntraMacroblock};
pub const MACROBLOCK_LUMA_SIDE: usize = 16;
pub const MACROBLOCK_CHROMA_SIDE: usize = 8;
#[inline]
pub fn reconstruct_inter_macroblock(
    prediction: &InterPredictionMacroblock,
    residual: &InterMacroblock,
    bits_per_pixel: u32,
) -> ReconstructedMacroblock {
    let mut out = ReconstructedMacroblock {
        luma: [[0i32; MACROBLOCK_LUMA_SIDE]; MACROBLOCK_LUMA_SIDE],
        cb: [[0i32; MACROBLOCK_CHROMA_SIDE]; MACROBLOCK_CHROMA_SIDE],
        cr: [[0i32; MACROBLOCK_CHROMA_SIDE]; MACROBLOCK_CHROMA_SIDE],
    };
    reconstruct_inter_macroblock_into(prediction, residual, bits_per_pixel, &mut out);
    out
}
pub fn reconstruct_inter_macroblock_into(
    prediction: &InterPredictionMacroblock,
    residual: &InterMacroblock,
    bits_per_pixel: u32,
    out: &mut ReconstructedMacroblock,
) {
    let hi = (1i32 << bits_per_pixel) - 1;
    for y in 0..MACROBLOCK_LUMA_SIDE {
        for x in 0..MACROBLOCK_LUMA_SIDE {
            let d = prediction.luma[y][x] + residual.luma[y][x];
            out.luma[y][x] = d.clamp(0, hi);
        }
    }
    for y in 0..MACROBLOCK_CHROMA_SIDE {
        for x in 0..MACROBLOCK_CHROMA_SIDE {
            let d_cb = prediction.cb[y][x] + residual.cb[y][x];
            out.cb[y][x] = d_cb.clamp(0, hi);
            let d_cr = prediction.cr[y][x] + residual.cr[y][x];
            out.cr[y][x] = d_cr.clamp(0, hi);
        }
    }
}
pub fn inverse_field_dct_luma(luma: &[[i32; 16]; 16]) -> [[i32; 16]; 16] {
    let mut out = [[0i32; 16]; 16];
    for k in 0..8 {
        out[2 * k] = luma[k];
        out[2 * k + 1] = luma[8 + k];
    }
    out
}
#[inline]
pub fn reconstruct_intra_macroblock(
    sample: &IntraMacroblock,
    bits_per_pixel: u32,
) -> ReconstructedMacroblock {
    let hi = (1i32 << bits_per_pixel) - 1;
    let mut out = ReconstructedMacroblock {
        luma: [[0i32; MACROBLOCK_LUMA_SIDE]; MACROBLOCK_LUMA_SIDE],
        cb: [[0i32; MACROBLOCK_CHROMA_SIDE]; MACROBLOCK_CHROMA_SIDE],
        cr: [[0i32; MACROBLOCK_CHROMA_SIDE]; MACROBLOCK_CHROMA_SIDE],
    };
    for y in 0..MACROBLOCK_LUMA_SIDE {
        for x in 0..MACROBLOCK_LUMA_SIDE {
            out.luma[y][x] = sample.luma[y][x].clamp(0, hi);
        }
    }
    for y in 0..MACROBLOCK_CHROMA_SIDE {
        for x in 0..MACROBLOCK_CHROMA_SIDE {
            out.cb[y][x] = sample.cb[y][x].clamp(0, hi);
            out.cr[y][x] = sample.cr[y][x].clamp(0, hi);
        }
    }
    out
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InterPredictionMacroblock {
    pub luma: [[i32; MACROBLOCK_LUMA_SIDE]; MACROBLOCK_LUMA_SIDE],
    pub cb: [[i32; MACROBLOCK_CHROMA_SIDE]; MACROBLOCK_CHROMA_SIDE],
    pub cr: [[i32; MACROBLOCK_CHROMA_SIDE]; MACROBLOCK_CHROMA_SIDE],
}
impl InterPredictionMacroblock {
    pub fn zero() -> Self {
        Self {
            luma: [[0i32; MACROBLOCK_LUMA_SIDE]; MACROBLOCK_LUMA_SIDE],
            cb: [[0i32; MACROBLOCK_CHROMA_SIDE]; MACROBLOCK_CHROMA_SIDE],
            cr: [[0i32; MACROBLOCK_CHROMA_SIDE]; MACROBLOCK_CHROMA_SIDE],
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconstructedMacroblock {
    pub luma: [[i32; MACROBLOCK_LUMA_SIDE]; MACROBLOCK_LUMA_SIDE],
    pub cb: [[i32; MACROBLOCK_CHROMA_SIDE]; MACROBLOCK_CHROMA_SIDE],
    pub cr: [[i32; MACROBLOCK_CHROMA_SIDE]; MACROBLOCK_CHROMA_SIDE],
}
