#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(feature = "bitdepth_16")]
use crate::include::common::bitdepth::BitDepth16;
#[cfg(feature = "bitdepth_8")]
use crate::include::common::bitdepth::BitDepth8;
use crate::include::common::validate::validate_input;
use crate::include::dav1d::dav1d::Rav1dInloopFilterType;
use crate::include::dav1d::headers::Rav1dFilmGrainData;
use crate::include::dav1d::picture::Rav1dPicture;
use crate::src::cpu::rav1d_init_cpu;
use crate::src::error::Rav1dError::EAGAIN;
use crate::src::error::Rav1dError::EINVAL;
use crate::src::error::Rav1dResult;
use crate::src::fg_apply;
use crate::src::internal::Rav1dBitDepthDSPContext;
use crate::src::internal::Rav1dContext;
use crate::src::internal::Rav1dState;
use crate::src::obu::rav1d_parse_obus;
use crate::src::packet::Packet;
use crate::src::picture::rav1d_picture_alloc_copy;
use std::sync::Once;

pub(crate) fn decode_picture(mut packet: Packet, max_pixels: u32) -> Rav1dResult<Rav1dPicture> {
    static INITTED: Once = Once::new();
    INITTED.call_once(rav1d_init_cpu);
    validate_input!((packet.len() <= usize::MAX / 2, EINVAL))?;
    // Cap frame allocations on 32-bit targets even when no caller limit is set.
    let frame_size_limit = if usize::BITS == 32 && max_pixels.wrapping_sub(1) >= 8192 * 8192 {
        8192 * 8192
    } else {
        max_pixels
    };
    let mut state = Rav1dState::default();
    let c = Rav1dContext {
        frame_size_limit,
        strict_std_compliance: true,
        inloop_filters: Rav1dInloopFilterType::all(),
        ..Default::default()
    };
    while !packet.is_empty() {
        let len = rav1d_parse_obus(&c, &mut state, &packet)?;
        if state.out.p.data.is_some() {
            let picture = state.out.p;
            if !picture.has_grain() {
                return Ok(picture);
            }
            let mut out = Rav1dPicture::default();
            rav1d_picture_alloc_copy(&c.logger, &mut out, picture.p.w, &picture)?;
            let fg = &Rav1dBitDepthDSPContext::get(out.p.bpc).unwrap().fg;
            match out.p.bpc {
                #[cfg(feature = "bitdepth_8")]
                8 => fg_apply::rav1d_apply_grain::<BitDepth8>(fg, &mut out, &picture),
                #[cfg(feature = "bitdepth_16")]
                10 | 12 => fg_apply::rav1d_apply_grain::<BitDepth16>(fg, &mut out, &picture),
                _ => return Err(EINVAL),
            }
            return Ok(out);
        }
        packet.advance(len);
    }
    Err(EAGAIN)
}

impl Rav1dFilmGrainData {
    fn has_grain(&self) -> bool {
        self.num_y_points != 0
            || self.num_uv_points[0] != 0
            || self.num_uv_points[1] != 0
            || self.clip_to_restricted_range && self.chroma_scaling_from_luma
    }
}

impl Rav1dPicture {
    fn has_grain(&self) -> bool {
        self.frame_hdr.as_ref().unwrap().film_grain.data.has_grain()
    }
}
