// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::gmc::{gmc_chroma_prediction, gmc_luma_prediction};
use crate::media::video_coding::mpeg4::half_sample::ReferenceVop;
use crate::media::video_coding::mpeg4::reconstruct::{
    InterPredictionMacroblock, MACROBLOCK_CHROMA_SIDE, MACROBLOCK_LUMA_SIDE,
};
use crate::media::video_coding::mpeg4::warp::WarpGeometry;
#[derive(Debug)]
pub struct GmcReferencePlanes<'a> {
    pub luma: ReferenceVop<'a>,
    pub cb: ReferenceVop<'a>,
    pub cr: ReferenceVop<'a>,
}
pub fn gmc_prediction_macroblock(
    geometry: &WarpGeometry,
    reference: &GmcReferencePlanes<'_>,
    mb_x: i64,
    mb_y: i64,
    rounding_control: u8,
    bits_per_pixel: u32,
) -> InterPredictionMacroblock {
    let luma_pred = gmc_luma_prediction(
        geometry,
        &reference.luma,
        mb_x,
        mb_y,
        rounding_control,
        bits_per_pixel,
    );
    let cb_x = mb_x / 2;
    let cb_y = mb_y / 2;
    let cb_pred = gmc_chroma_prediction(
        geometry,
        &reference.cb,
        cb_x,
        cb_y,
        rounding_control,
        bits_per_pixel,
    );
    let cr_pred = gmc_chroma_prediction(
        geometry,
        &reference.cr,
        cb_x,
        cb_y,
        rounding_control,
        bits_per_pixel,
    );
    let mut out = InterPredictionMacroblock::zero();
    for y in 0..MACROBLOCK_LUMA_SIDE {
        for x in 0..MACROBLOCK_LUMA_SIDE {
            out.luma[y][x] = i32::from(luma_pred[y * MACROBLOCK_LUMA_SIDE + x]);
        }
    }
    for y in 0..MACROBLOCK_CHROMA_SIDE {
        for x in 0..MACROBLOCK_CHROMA_SIDE {
            out.cb[y][x] = i32::from(cb_pred[y * MACROBLOCK_CHROMA_SIDE + x]);
            out.cr[y][x] = i32::from(cr_pred[y * MACROBLOCK_CHROMA_SIDE + x]);
        }
    }
    out
}
