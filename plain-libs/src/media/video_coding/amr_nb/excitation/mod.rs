// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
mod codebook;
mod lag;
mod ph_disp;
pub(crate) mod pred_lt;
pub(crate) use crate::media::video_coding::amr_nb::cnst::{CodecMode, L_INTERPOL, L_SUBFR};
pub(crate) use codebook::{
    dec_8i40_31bits, dec_10i40_35bits, decode_2i40_9bits, decode_2i40_11bits, decode_3i40_14bits,
    decode_4i40_17bits,
};
pub(crate) use lag::{dec_lag3, dec_lag6};
pub(crate) use ph_disp::{PhDispState, ph_disp, ph_disp_lock, ph_disp_release, total_exc};
pub(crate) use pred_lt::pred_lt_3or6;
