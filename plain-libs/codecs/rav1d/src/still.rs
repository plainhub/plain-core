use crate::include::common::bitdepth::{BitDepth16, BitDepth8};
use crate::include::dav1d::headers::Rav1dPixelLayout;
use crate::src::error::{Rav1dError, Rav1dResult};
use crate::src::lib::decode_picture;
use crate::src::packet::Packet;

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub bit_depth: u8,
    pub chroma: u8,
    pub matrix: u16,
    pub primaries: u16,
    pub transfer: u16,
    pub full_range: bool,
    pub planes: [Vec<u16>; 3],
}

pub fn decode(bytes: Vec<u8>, max_pixels: u32) -> Rav1dResult<Picture> {
    let frame = decode_picture(Packet::new(bytes), max_pixels)?;
    #[cfg(all(test, feature = "bitdepth_16"))]
    tests::check_storage(&frame);
    let width = frame.p.w as u32;
    let height = frame.p.h as u32;
    let data = frame.data.as_ref().ok_or(Rav1dError::EINVAL)?;
    let sequence = frame.seq_hdr.as_ref().ok_or(Rav1dError::EINVAL)?;
    let layout = frame.p.layout;
    let mut planes: [Vec<u16>; 3] = Default::default();
    for (plane, output) in planes.iter_mut().enumerate() {
        if plane != 0 && layout == Rav1dPixelLayout::I400 {
            continue;
        }
        let xs = usize::from(
            plane != 0 && matches!(layout, Rav1dPixelLayout::I420 | Rav1dPixelLayout::I422),
        );
        let ys = usize::from(plane != 0 && layout == Rav1dPixelLayout::I420);
        let w = (width as usize).div_ceil(1 << xs);
        let h = (height as usize).div_ceil(1 << ys);
        output.reserve_exact(w * h);
        let component = &data.data[plane];
        if frame.p.bpc == 8 {
            let stride = frame.stride[usize::from(plane != 0)] as usize;
            let pixels = component.slice::<BitDepth8, _>(..h * stride);
            for row in pixels.chunks_exact(stride) {
                output.extend(row[..w].iter().copied().map(u16::from));
            }
        } else {
            let stride = frame.stride[usize::from(plane != 0)] as usize / 2;
            let pixels = component.slice::<BitDepth16, _>(..h * stride);
            for row in pixels.chunks_exact(stride) {
                output.extend_from_slice(&row[..w]);
            }
        }
    }
    Ok(Picture {
        width,
        height,
        bit_depth: frame.p.bpc,
        chroma: layout as u8,
        matrix: u16::from(sequence.mtrx.0),
        primaries: u16::from(sequence.pri.0),
        transfer: u16::from(sequence.trc.0),
        full_range: sequence.color_range != 0,
        planes,
    })
}

#[cfg(all(test, feature = "bitdepth_16"))]
#[path = "../tests/unit/src/still.rs"]
mod tests;
