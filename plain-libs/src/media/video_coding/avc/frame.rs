// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::error::{Error, Result};
#[derive(Debug, Clone, Copy)]
pub struct FrameView<'a> {
    pub width: u32,
    pub height: u32,
    pub y: &'a [u8],
    pub u: &'a [u8],
    pub v: &'a [u8],
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameBuf {
    pub coded_width: usize,
    pub coded_height: usize,
    pub y: Vec<u8>,
    pub u: Vec<u8>,
    pub v: Vec<u8>,
}
impl FrameBuf {
    pub fn new(width: u32, height: u32) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(Error::InvalidFrame {
                field: if width == 0 { "width" } else { "height" },
                value: 0,
                reason: "dimensions must be positive",
            });
        }
        let coded_width = (width as usize).div_ceil(16) * 16;
        let coded_height = (height as usize).div_ceil(16) * 16;
        let y_len = coded_width
            .checked_mul(coded_height)
            .ok_or(Error::InvalidFrame {
                field: "y",
                value: coded_width,
                reason: "luma plane size overflow",
            })?;
        let cw = coded_width / 2;
        let ch = coded_height / 2;
        let c_len = cw.checked_mul(ch).ok_or(Error::InvalidFrame {
            field: "chroma",
            value: cw,
            reason: "chroma plane size overflow",
        })?;
        Ok(Self {
            coded_width,
            coded_height,
            y: vec![0u8; y_len],
            u: vec![128u8; c_len],
            v: vec![128u8; c_len],
        })
    }
    pub fn from_view(view: FrameView<'_>) -> Result<Self> {
        let mut buf = Self::new(view.width, view.height)?;
        for (name, src, dst, scale) in [
            ("y", view.y, &mut buf.y, 1),
            ("u", view.u, &mut buf.u, 2),
            ("v", view.v, &mut buf.v, 2),
        ] {
            let w = view.width as usize / scale;
            let h = view.height as usize / scale;
            if src.len() < w * h {
                return Err(Error::InvalidFrame {
                    field: name,
                    value: src.len(),
                    reason: "plane buffer shorter than required stride * height",
                });
            }
            let stride = buf.coded_width / scale;
            for (row, target) in src
                .chunks_exact(w)
                .zip(dst.chunks_exact_mut(stride))
                .take(h)
            {
                target[..w].copy_from_slice(row);
                target[w..].fill(row[w - 1]);
            }
            for row in h..buf.coded_height / scale {
                dst.copy_within((h - 1) * stride..h * stride, row * stride);
            }
        }
        Ok(buf)
    }
    #[must_use]
    pub const fn y_stride(&self) -> usize {
        self.coded_width
    }
    #[must_use]
    pub const fn c_stride(&self) -> usize {
        self.coded_width / 2
    }
}
