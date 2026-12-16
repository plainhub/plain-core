// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::gmc::{gmc_chroma_prediction, gmc_luma_prediction};
use crate::media::video_coding::mpeg4::half_sample::ReferenceVop;
use crate::media::video_coding::mpeg4::reconstruct::{
    InterPredictionMacroblock, MACROBLOCK_CHROMA_SIDE, MACROBLOCK_LUMA_SIDE,
};
use crate::media::video_coding::mpeg4::sample::Sample;
use crate::media::video_coding::mpeg4::warp::WarpGeometry;
#[derive(Debug)]
pub struct GmcReferencePlanes<'a, S: Sample = u8> {
    pub luma: ReferenceVop<'a, S>,
    pub cb: ReferenceVop<'a, S>,
    pub cr: ReferenceVop<'a, S>,
}
pub fn gmc_prediction_macroblock<S: Sample>(
    geometry: &WarpGeometry,
    reference: &GmcReferencePlanes<'_, S>,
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
            out.luma[y][x] = luma_pred[y * MACROBLOCK_LUMA_SIDE + x].working();
        }
    }
    for y in 0..MACROBLOCK_CHROMA_SIDE {
        for x in 0..MACROBLOCK_CHROMA_SIDE {
            out.cb[y][x] = cb_pred[y * MACROBLOCK_CHROMA_SIDE + x].working();
            out.cr[y][x] = cr_pred[y * MACROBLOCK_CHROMA_SIDE + x].working();
        }
    }
    out
}
