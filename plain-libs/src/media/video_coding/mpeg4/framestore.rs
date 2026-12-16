// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::half_sample::ReferenceVop;
use crate::media::video_coding::mpeg4::reconstruct::{
    MACROBLOCK_CHROMA_SIDE, MACROBLOCK_LUMA_SIDE, ReconstructedMacroblock,
};
use crate::media::video_coding::mpeg4::vop::VopCodingType;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FrameStoreError {
    InvalidDimensions {
        width: usize,
        height: usize,
    },
    MacroblockOutOfBounds {
        mb_col: usize,
        mb_row: usize,
        mb_width: usize,
        mb_height: usize,
    },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedFrame {
    luma: Vec<u8>,
    cb: Vec<u8>,
    cr: Vec<u8>,
    width: usize,
    height: usize,
    coding_type: VopCodingType,
}
impl DecodedFrame {
    pub fn new(
        width: usize,
        height: usize,
        coding_type: VopCodingType,
    ) -> Result<Self, FrameStoreError> {
        let len = Self::plane_size(width, height)?;
        Ok(Self {
            width,
            height,
            coding_type,
            luma: vec![128; len],
            cb: vec![128; len / 4],
            cr: vec![128; len / 4],
        })
    }
    fn plane_size(width: usize, height: usize) -> Result<usize, FrameStoreError> {
        if width == 0
            || height == 0
            || !width.is_multiple_of(MACROBLOCK_LUMA_SIDE)
            || !height.is_multiple_of(MACROBLOCK_LUMA_SIDE)
        {
            return Err(FrameStoreError::InvalidDimensions { width, height });
        }
        width
            .checked_mul(height)
            .ok_or(FrameStoreError::InvalidDimensions { width, height })
    }
    pub(crate) fn from_planes(
        width: usize,
        height: usize,
        coding_type: VopCodingType,
        luma: Vec<u8>,
        cb: Vec<u8>,
        cr: Vec<u8>,
    ) -> Result<Self, FrameStoreError> {
        let len = Self::plane_size(width, height)?;
        if luma.len() != len || cb.len() != len / 4 || cr.len() != len / 4 {
            return Err(FrameStoreError::InvalidDimensions { width, height });
        }
        Ok(Self {
            width,
            height,
            coding_type,
            luma,
            cb,
            cr,
        })
    }
    #[inline]
    pub const fn width(&self) -> usize {
        self.width
    }
    #[inline]
    pub const fn height(&self) -> usize {
        self.height
    }
    #[inline]
    pub const fn mb_width(&self) -> usize {
        self.width / MACROBLOCK_LUMA_SIDE
    }
    #[inline]
    pub const fn mb_height(&self) -> usize {
        self.height / MACROBLOCK_LUMA_SIDE
    }
    #[inline]
    pub const fn coding_type(&self) -> VopCodingType {
        self.coding_type
    }
    pub fn luma_samples(&self) -> &[u8] {
        &self.luma
    }
    pub fn cb_samples(&self) -> &[u8] {
        &self.cb
    }
    pub fn cr_samples(&self) -> &[u8] {
        &self.cr
    }
    pub fn references(&self) -> Option<[ReferenceVop<'_>; 3]> {
        let (cw, ch) = (self.width / 2, self.height / 2);
        Some([
            ReferenceVop::new(&self.luma, self.width, self.height)?,
            ReferenceVop::new(&self.cb, cw, ch)?,
            ReferenceVop::new(&self.cr, cw, ch)?,
        ])
    }

    pub fn blit_macroblock(
        &mut self,
        mb_col: usize,
        mb_row: usize,
        mb: &ReconstructedMacroblock,
    ) -> Result<(), FrameStoreError> {
        let mb_w = self.mb_width();
        let mb_h = self.mb_height();
        if mb_col >= mb_w || mb_row >= mb_h {
            return Err(FrameStoreError::MacroblockOutOfBounds {
                mb_col,
                mb_row,
                mb_width: mb_w,
                mb_height: mb_h,
            });
        }
        let width = self.width;
        let (luma, cb, cr) = (&mut self.luma, &mut self.cb, &mut self.cr);
        let luma_x0 = mb_col * MACROBLOCK_LUMA_SIDE;
        let luma_y0 = mb_row * MACROBLOCK_LUMA_SIDE;
        for (dy, row) in mb.luma.iter().enumerate() {
            let base = (luma_y0 + dy) * width + luma_x0;
            let dst = &mut luma[base..base + MACROBLOCK_LUMA_SIDE];
            for (d, &sample) in dst.iter_mut().zip(row.iter()) {
                *d = sample.clamp(0, 255) as u8;
            }
        }
        let chroma_w = width / 2;
        let chroma_x0 = mb_col * MACROBLOCK_CHROMA_SIDE;
        let chroma_y0 = mb_row * MACROBLOCK_CHROMA_SIDE;
        for (dy, (cb_row, cr_row)) in mb.cb.iter().zip(mb.cr.iter()).enumerate() {
            let base = (chroma_y0 + dy) * chroma_w + chroma_x0;
            let cb_dst = &mut cb[base..base + MACROBLOCK_CHROMA_SIDE];
            for (d, &sample) in cb_dst.iter_mut().zip(cb_row.iter()) {
                *d = sample.clamp(0, 255) as u8;
            }
            let cr_dst = &mut cr[base..base + MACROBLOCK_CHROMA_SIDE];
            for (d, &sample) in cr_dst.iter_mut().zip(cr_row.iter()) {
                *d = sample.clamp(0, 255) as u8;
            }
        }
        Ok(())
    }
}
#[derive(Debug, Clone, Default)]

pub struct FrameStore {
    forward: Option<DecodedFrame>,
    backward: Option<DecodedFrame>,
}
impl FrameStore {
    pub fn new() -> Self {
        Self::default()
    }
    #[inline]
    pub fn backward(&self) -> Option<&DecodedFrame> {
        self.backward.as_ref()
    }
    pub fn push_anchor(&mut self, frame: DecodedFrame) {
        debug_assert!(
            !matches!(frame.coding_type(), VopCodingType::B),
            "B-VOP must never enter the reference-frame chain (§7.6.1)"
        );
        if matches!(frame.coding_type(), VopCodingType::B) {
            return;
        }
        self.forward = self.backward.take();
        self.backward = Some(frame);
    }
    #[inline]
    pub fn p_vop_reference(&self) -> Option<&DecodedFrame> {
        self.backward.as_ref()
    }
    #[inline]
    pub fn b_vop_references(&self) -> Option<(&DecodedFrame, &DecodedFrame)> {
        match (self.forward.as_ref(), self.backward.as_ref()) {
            (Some(f), Some(b)) => Some((f, b)),
            _ => None,
        }
    }
}
