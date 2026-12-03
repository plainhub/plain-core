//! HEIF container parsing, HEVC decoding and colour conversion for thumbnails.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

#[cfg(not(test))]
extern crate std;

pub mod boxes;
pub mod color;
pub mod context;
pub mod decode;
pub mod error;
pub mod ftyp;
pub mod grid;
pub mod hevc;
pub mod image;
pub mod meta;
pub mod props;
pub mod reader;
pub mod transform;
pub mod upsample;

pub use crate::error::{Error, Result};
pub use crate::image::{DEFAULT_MAX_PIXELS, DecodeOptions, Image, PixelLayout};
