// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::error::{Error, Result};
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ChromaLocation {
    #[default]
    Unspecified,
    Left,
}
impl ChromaLocation {
    #[must_use]
    pub const fn to_vui(self) -> Option<u32> {
        match self {
            Self::Unspecified => None,
            Self::Left => Some(0),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorFacts {
    pub primaries: u8,
    pub transfer: u8,
    pub matrix: u8,
    pub full_range: bool,
    pub chroma_location: ChromaLocation,
}
impl ColorFacts {
    pub const UNSPECIFIED: Self = Self {
        primaries: 2,
        transfer: 2,
        matrix: 2,
        full_range: false,
        chroma_location: ChromaLocation::Unspecified,
    };
    pub const BT709: Self = Self {
        primaries: 1,
        transfer: 1,
        matrix: 1,
        full_range: false,
        chroma_location: ChromaLocation::Left,
    };
}
impl Default for ColorFacts {
    fn default() -> Self {
        Self::UNSPECIFIED
    }
}
#[derive(Debug, Clone, Copy)]
pub enum FrameView<'a> {
    I420 {
        width: u32,
        height: u32,
        y: &'a [u8],
        y_stride: usize,
        u: &'a [u8],
        u_stride: usize,
        v: &'a [u8],
        v_stride: usize,
    },
}
impl<'a> FrameView<'a> {
    #[must_use]
    pub const fn width(&self) -> u32 {
        match *self {
            Self::I420 { width, .. } => width,
        }
    }
    #[must_use]
    pub const fn height(&self) -> u32 {
        match *self {
            Self::I420 { height, .. } => height,
        }
    }
    pub fn check(&self) -> Result<()> {
        let w = self.width() as usize;
        let h = self.height() as usize;
        if w == 0 {
            return Err(Error::InvalidFrame {
                field: "width",
                value: w,
                reason: "must be greater than 0",
            });
        }
        if h == 0 {
            return Err(Error::InvalidFrame {
                field: "height",
                value: h,
                reason: "must be greater than 0",
            });
        }
        let cw = w.div_ceil(2);
        let ch = h.div_ceil(2);
        match *self {
            Self::I420 {
                y,
                y_stride,
                u,
                u_stride,
                v,
                v_stride,
                ..
            } => {
                check_plane("y", y, y_stride, w, h)?;
                check_plane("u", u, u_stride, cw, ch)?;
                check_plane("v", v, v_stride, cw, ch)?;
            }
        }
        Ok(())
    }
}
fn check_plane(
    name: &'static str,
    buf: &[u8],
    stride: usize,
    min_row: usize,
    rows: usize,
) -> Result<()> {
    if stride < min_row {
        return Err(Error::InvalidFrame {
            field: name,
            value: stride,
            reason: "stride is smaller than row width",
        });
    }
    let needed = stride
        .checked_mul(rows.saturating_sub(1))
        .and_then(|v| v.checked_add(min_row))
        .ok_or(Error::InvalidFrame {
            field: name,
            value: stride,
            reason: "plane byte size overflow",
        })?;
    if buf.len() < needed {
        return Err(Error::InvalidFrame {
            field: name,
            value: buf.len(),
            reason: "plane buffer shorter than required stride * height",
        });
    }
    Ok(())
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameBuf {
    pub width: u32,
    pub height: u32,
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
            width,
            height,
            coded_width,
            coded_height,
            y: vec![0u8; y_len],
            u: vec![128u8; c_len],
            v: vec![128u8; c_len],
        })
    }
    pub fn from_view(view: FrameView<'_>) -> Result<Self> {
        view.check()?;
        let mut buf = Self::new(view.width(), view.height())?;
        let w = view.width() as usize;
        let h = view.height() as usize;
        let cw = w.div_ceil(2);
        let ch = h.div_ceil(2);
        let c_stride = buf.coded_width / 2;
        match view {
            FrameView::I420 {
                y,
                y_stride,
                u,
                u_stride,
                v,
                v_stride,
                ..
            } => {
                copy_and_pad(
                    y,
                    y_stride,
                    w,
                    h,
                    &mut buf.y,
                    buf.coded_width,
                    buf.coded_height,
                );
                copy_and_pad(
                    u,
                    u_stride,
                    cw,
                    ch,
                    &mut buf.u,
                    c_stride,
                    buf.coded_height / 2,
                );
                copy_and_pad(
                    v,
                    v_stride,
                    cw,
                    ch,
                    &mut buf.v,
                    c_stride,
                    buf.coded_height / 2,
                );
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
fn copy_and_pad(
    src: &[u8],
    src_stride: usize,
    w: usize,
    h: usize,
    dst: &mut [u8],
    dst_stride: usize,
    dst_h: usize,
) {
    for row in 0..h {
        let src_row = &src[row * src_stride..row * src_stride + w];
        let dst_row = &mut dst[row * dst_stride..row * dst_stride + dst_stride];
        dst_row[..w].copy_from_slice(src_row);
        let last = src_row[w - 1];
        for px in &mut dst_row[w..dst_stride] {
            *px = last;
        }
    }
    for row in h..dst_h {
        let prev = (h - 1) * dst_stride;
        let cur = row * dst_stride;
        dst.copy_within(prev..prev + dst_stride, cur);
    }
}
