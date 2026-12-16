// Adapted from amr-nb 0.2.4 for decoding (see SOURCE.json).
pub(crate) use crate::media::video_coding::amr_nb::cnst::{CodecMode, L_FRAME, L_SUBFR, M, MP1};
pub(crate) mod agc;
pub(crate) mod filt;
pub(crate) mod post_pro;
pub(crate) mod preemph;
pub(crate) mod pstfilt;
const MU: i16 = 26214;
const AGC_FAC: i16 = 29491;
