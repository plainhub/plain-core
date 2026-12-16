// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
#[derive(Debug, Clone)]
pub enum PixelData {
    U8(Vec<u8>),
    U16(Vec<u16>),
}

pub trait Pixel: Copy + Clone + Default + Send + Sync + Sized + 'static {
    fn from_i32_clamped(val: i32, bit_depth: u8) -> Self;
    fn to_i32(self) -> i32;
    fn zero() -> Self;
    const BITS: u32;

    fn wrap_vec(v: Vec<Self>) -> PixelData;
    fn picture_planes(p: &crate::media::video_coding::hevc::dpb::PicturePlanes) -> &[Vec<Self>; 3];
}
impl Pixel for u8 {
    const BITS: u32 = 8;
    fn from_i32_clamped(val: i32, _bit_depth: u8) -> Self {
        val.clamp(0, 255) as u8
    }
    fn to_i32(self) -> i32 {
        self as i32
    }
    fn zero() -> Self {
        0
    }

    fn wrap_vec(v: Vec<Self>) -> PixelData {
        PixelData::U8(v)
    }
    fn picture_planes(p: &crate::media::video_coding::hevc::dpb::PicturePlanes) -> &[Vec<Self>; 3] {
        match p {
            crate::media::video_coding::hevc::dpb::PicturePlanes::U8(planes) => planes,
            crate::media::video_coding::hevc::dpb::PicturePlanes::U16(_) => {
                panic!("picture planes accessed as u8")
            }
        }
    }
}
impl Pixel for u16 {
    const BITS: u32 = 16;
    fn from_i32_clamped(val: i32, bit_depth: u8) -> Self {
        let max = (1i32 << bit_depth) - 1;
        val.clamp(0, max) as u16
    }
    fn to_i32(self) -> i32 {
        self as i32
    }
    fn zero() -> Self {
        0
    }

    fn wrap_vec(v: Vec<Self>) -> PixelData {
        PixelData::U16(v)
    }
    fn picture_planes(p: &crate::media::video_coding::hevc::dpb::PicturePlanes) -> &[Vec<Self>; 3] {
        match p {
            crate::media::video_coding::hevc::dpb::PicturePlanes::U16(planes) => planes,
            crate::media::video_coding::hevc::dpb::PicturePlanes::U8(_) => {
                panic!("picture planes accessed as u16")
            }
        }
    }
}
pub fn default_ref_sample(bit_depth: u8) -> i32 {
    1i32 << (bit_depth - 1)
}
pub fn mc_shift(bit_depth: u8) -> u8 {
    14 - bit_depth
}
pub fn mc_offset(bit_depth: u8) -> i32 {
    1i32 << (mc_shift(bit_depth) - 1)
}
pub fn bipred_shift(bit_depth: u8) -> u8 {
    14 - bit_depth + 1
}
pub fn bipred_offset(bit_depth: u8) -> i32 {
    1i32 << (bipred_shift(bit_depth) - 1)
}
