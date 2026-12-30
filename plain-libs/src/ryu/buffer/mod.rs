use crate::ryu::raw;
use core::mem::MaybeUninit;
use core::{slice, str};
pub struct Buffer {
    bytes: [MaybeUninit<u8>; 24],
}
impl Buffer {
    #[inline]
    pub fn new() -> Self {
        let bytes = [MaybeUninit::<u8>::uninit(); 24];
        Buffer { bytes }
    }
    pub fn format<F: Float>(&mut self, f: F) -> &str {
        if let Some(text) = crate::serde_support::nonfinite_float(f.into()) {
            text
        } else {
            self.format_finite(f)
        }
    }
    #[inline]
    pub fn format_finite<F: Float>(&mut self, f: F) -> &str {
        unsafe {
            let n = f.write_to_ryu_buffer(self.bytes.as_mut_ptr().cast::<u8>());
            debug_assert!(n <= self.bytes.len());
            let slice = slice::from_raw_parts(self.bytes.as_ptr().cast::<u8>(), n);
            str::from_utf8_unchecked(slice)
        }
    }
}
impl Copy for Buffer {}
impl Clone for Buffer {
    #[inline]
    fn clone(&self) -> Self {
        Buffer::new()
    }
}
impl Default for Buffer {
    #[inline]
    fn default() -> Self {
        Buffer::new()
    }
}
pub trait Float: Into<f64> + Sealed {}
impl Float for f32 {}
impl Float for f64 {}
pub trait Sealed: Copy {
    unsafe fn write_to_ryu_buffer(self, result: *mut u8) -> usize;
}
impl Sealed for f32 {
    #[inline]
    unsafe fn write_to_ryu_buffer(self, result: *mut u8) -> usize {
        unsafe { raw::format32(self, result) }
    }
}
impl Sealed for f64 {
    #[inline]
    unsafe fn write_to_ryu_buffer(self, result: *mut u8) -> usize {
        unsafe { raw::format64(self, result) }
    }
}
