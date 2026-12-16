// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::half_sample::ReferenceVop;
use crate::media::video_coding::mpeg4::reconstruct::{
    MACROBLOCK_CHROMA_SIDE, MACROBLOCK_LUMA_SIDE, ReconstructedMacroblock,
};
use crate::media::video_coding::mpeg4::sample::Sample;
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
    InvalidBitDepth {
        bits_per_pixel: u32,
    },
}
#[derive(Debug, Clone, PartialEq, Eq)]
enum Planes {
    Narrow {
        luma: Vec<u8>,
        cb: Vec<u8>,
        cr: Vec<u8>,
    },
    Wide {
        luma: Vec<u16>,
        cb: Vec<u16>,
        cr: Vec<u16>,
    },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedFrame {
    planes: Planes,
    width: usize,
    height: usize,
    bits_per_pixel: u8,
    coding_type: VopCodingType,
}
impl DecodedFrame {
    pub fn new(
        width: usize,
        height: usize,
        coding_type: VopCodingType,
    ) -> Result<Self, FrameStoreError> {
        Self::with_bit_depth(width, height, coding_type, 8)
    }
    pub fn with_bit_depth(
        width: usize,
        height: usize,
        coding_type: VopCodingType,
        bits_per_pixel: u32,
    ) -> Result<Self, FrameStoreError> {
        if width == 0
            || height == 0
            || !width.is_multiple_of(MACROBLOCK_LUMA_SIDE)
            || !height.is_multiple_of(MACROBLOCK_LUMA_SIDE)
        {
            return Err(FrameStoreError::InvalidDimensions { width, height });
        }
        if !(4..=12).contains(&bits_per_pixel) {
            return Err(FrameStoreError::InvalidBitDepth { bits_per_pixel });
        }
        let chroma = (width / 2) * (height / 2);
        let grey = 1u16 << (bits_per_pixel - 1);
        let planes = if bits_per_pixel <= 8 {
            let grey = grey as u8;
            Planes::Narrow {
                luma: vec![grey; width * height],
                cb: vec![grey; chroma],
                cr: vec![grey; chroma],
            }
        } else {
            Planes::Wide {
                luma: vec![grey; width * height],
                cb: vec![grey; chroma],
                cr: vec![grey; chroma],
            }
        };
        Ok(Self {
            planes,
            width,
            height,
            bits_per_pixel: bits_per_pixel as u8,
            coding_type,
        })
    }
    pub(crate) fn from_planes(
        width: usize,
        height: usize,
        coding_type: VopCodingType,
        luma: Vec<u8>,
        cb: Vec<u8>,
        cr: Vec<u8>,
    ) -> Result<Self, FrameStoreError> {
        let mut frame = Self::new(width, height, coding_type)?;
        let chroma = (width / 2) * (height / 2);
        if luma.len() != width * height || cb.len() != chroma || cr.len() != chroma {
            return Err(FrameStoreError::InvalidDimensions { width, height });
        }
        frame.planes = Planes::Narrow { luma, cb, cr };
        Ok(frame)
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
    #[inline]
    pub const fn is_wide(&self) -> bool {
        matches!(self.planes, Planes::Wide { .. })
    }
    #[inline]
    pub fn luma_samples(&self) -> &[u8] {
        match &self.planes {
            Planes::Narrow { luma, .. } => luma,
            Planes::Wide { .. } => &[],
        }
    }
    #[inline]
    pub fn cb_samples(&self) -> &[u8] {
        match &self.planes {
            Planes::Narrow { cb, .. } => cb,
            Planes::Wide { .. } => &[],
        }
    }
    #[inline]
    pub fn cr_samples(&self) -> &[u8] {
        match &self.planes {
            Planes::Narrow { cr, .. } => cr,
            Planes::Wide { .. } => &[],
        }
    }
    fn plane_as<S: Sample>(&self, index: usize) -> Option<&[S]> {
        match &self.planes {
            Planes::Narrow { luma, cb, cr } => S::pick(Some([luma, cb, cr][index]), None),
            Planes::Wide { luma, cb, cr } => S::pick(None, Some([luma, cb, cr][index])),
        }
    }

    pub fn references_as<S: Sample>(&self) -> Option<[ReferenceVop<'_, S>; 3]> {
        let (cw, ch) = (self.width / 2, self.height / 2);
        Some([
            ReferenceVop::new(self.plane_as::<S>(0)?, self.width, self.height)?,
            ReferenceVop::new(self.plane_as::<S>(1)?, cw, ch)?,
            ReferenceVop::new(self.plane_as::<S>(2)?, cw, ch)?,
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
        let max = (1i32 << self.bits_per_pixel) - 1;
        let width = self.width;
        match &mut self.planes {
            Planes::Narrow { luma, cb, cr } => {
                blit_planes(luma, cb, cr, width, mb_col, mb_row, mb, max)
            }
            Planes::Wide { luma, cb, cr } => {
                blit_planes(luma, cb, cr, width, mb_col, mb_row, mb, max)
            }
        }
        Ok(())
    }
}

fn blit_planes<S: Sample>(
    luma: &mut [S],
    cb: &mut [S],
    cr: &mut [S],
    width: usize,
    mb_col: usize,
    mb_row: usize,
    mb: &ReconstructedMacroblock,
    max: i32,
) {
    let luma_x0 = mb_col * MACROBLOCK_LUMA_SIDE;
    let luma_y0 = mb_row * MACROBLOCK_LUMA_SIDE;
    for (dy, row) in mb.luma.iter().enumerate() {
        let base = (luma_y0 + dy) * width + luma_x0;
        let dst = &mut luma[base..base + MACROBLOCK_LUMA_SIDE];
        for (d, &sample) in dst.iter_mut().zip(row.iter()) {
            *d = S::narrow(sample.clamp(0, max));
        }
    }
    let chroma_w = width / 2;
    let chroma_x0 = mb_col * MACROBLOCK_CHROMA_SIDE;
    let chroma_y0 = mb_row * MACROBLOCK_CHROMA_SIDE;
    for (dy, (cb_row, cr_row)) in mb.cb.iter().zip(mb.cr.iter()).enumerate() {
        let base = (chroma_y0 + dy) * chroma_w + chroma_x0;
        let cb_dst = &mut cb[base..base + MACROBLOCK_CHROMA_SIDE];
        for (d, &sample) in cb_dst.iter_mut().zip(cb_row.iter()) {
            *d = S::narrow(sample.clamp(0, max));
        }
        let cr_dst = &mut cr[base..base + MACROBLOCK_CHROMA_SIDE];
        for (d, &sample) in cr_dst.iter_mut().zip(cr_row.iter()) {
            *d = S::narrow(sample.clamp(0, max));
        }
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
