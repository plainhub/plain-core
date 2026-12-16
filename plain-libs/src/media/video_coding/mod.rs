#![forbid(unsafe_code)]

mod aac;
mod amr_nb;
mod amr_wb;
mod avc;
mod encode;
mod hevc;
mod mpeg4;
mod speech;
use avc::frame::FrameView;
use encode::{Encoder, EncoderConfig};
use hevc::{
    decoder::{DecodeLimits, Decoder, Frame},
    nal::parse_nal,
    pixel::PixelData,
};
pub(super) use speech::Speech;
use std::io;

fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

fn bad(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

enum Input {
    Hevc(Box<Decoder>),
    Visual {
        decoder: Box<mpeg4::Mpeg4VideoDecoder>,
        frames: std::collections::VecDeque<mpeg4::DecodedFrame>,
        width: u32,
        height: u32,
    },
}

pub(super) struct Converter {
    decoder: Input,
    encoder: Encoder,
}

impl Converter {
    pub fn new(width: u32, height: u32, rate: u32, delta: u32, visual: bool) -> io::Result<Self> {
        if u64::from(width) * u64::from(height) > 4096 * 2160 {
            return Err(invalid());
        }
        let config = EncoderConfig {
            width,
            height,
            fps_num: rate,
            fps_den: delta,
        };
        Ok(Self {
            decoder: if visual {
                Input::Visual {
                    decoder: Box::new(mpeg4::Mpeg4VideoDecoder::new()),
                    frames: Default::default(),
                    width,
                    height,
                }
            } else {
                Input::Hevc(Box::new(Decoder::with_limits(DecodeLimits {
                    max_picture_pixels: 4096 * 2160,
                    max_picture_memory_bytes: 512 * 1024 * 1024,
                })))
            },
            encoder: Encoder::new(config).map_err(bad)?,
        })
    }
    pub fn config(&self) -> io::Result<Vec<u8>> {
        self.encoder.config_record().map_err(bad)
    }
    pub fn submit(&mut self, data: &[u8]) -> io::Result<()> {
        match &mut self.decoder {
            Input::Hevc(decoder) => decoder
                .decode_nal(&parse_nal(data).ok_or_else(invalid)?)
                .map_err(bad),
            Input::Visual {
                decoder, frames, ..
            } => {
                frames.extend(decoder.decode(data).map_err(bad)?);
                Ok(())
            }
        }
    }
    pub fn finish(&mut self) -> io::Result<()> {
        match &mut self.decoder {
            Input::Hevc(d) => d.flush().map_err(bad),
            Input::Visual {
                decoder, frames, ..
            } => {
                frames.extend(decoder.flush());
                Ok(())
            }
        }
    }
    pub fn receive(&mut self) -> io::Result<Option<(Vec<u8>, bool)>> {
        let frame = match &mut self.decoder {
            Input::Hevc(d) => match d.next_output() {
                Some(f) => f,
                None => return Ok(None),
            },
            Input::Visual {
                frames,
                width,
                height,
                ..
            } => {
                let Some(f) = frames.pop_front() else {
                    return Ok(None);
                };
                if f.is_wide()
                    || f.width() != width.next_multiple_of(16) as usize
                    || f.height() != height.next_multiple_of(16) as usize
                {
                    return Err(invalid());
                }
                return self
                    .encoder
                    .encode(FrameView::I420 {
                        width: *width,
                        height: *height,
                        y: f.luma_samples(),
                        y_stride: f.width(),
                        u: f.cb_samples(),
                        v: f.cr_samples(),
                        u_stride: f.width() / 2,
                        v_stride: f.width() / 2,
                    })
                    .map(Some)
                    .map_err(bad);
            }
        };
        let Frame {
            width,
            height,
            y,
            u,
            v,
            bit_depth,
            chroma_format_idc,
            ..
        } = frame;
        let plane = |data| -> io::Result<Vec<u8>> {
            match data {
                PixelData::U8(bytes) => Ok(bytes),
                PixelData::U16(samples) if (8..=12).contains(&bit_depth) => Ok(samples
                    .into_iter()
                    .map(|s| (s >> (bit_depth - 8)) as u8)
                    .collect()),
                _ => Err(invalid()),
            }
        };
        let chroma = |data| -> io::Result<Vec<u8>> {
            let bytes = plane(data)?;
            match chroma_format_idc {
                1 => Ok(bytes),
                3 if bytes.len() == width as usize * height as usize => Ok(bytes
                    .chunks_exact(width as usize * 2)
                    .flat_map(|rows| {
                        let (a, b) = rows.split_at(width as usize);
                        a.chunks_exact(2).zip(b.chunks_exact(2)).map(|(a, b)| {
                            ((a[0] as u16 + a[1] as u16 + b[0] as u16 + b[1] as u16 + 2) / 4) as u8
                        })
                    })
                    .collect()),
                _ => Err(invalid()),
            }
        };
        let stride = width as usize;
        self.encoder
            .encode(FrameView::I420 {
                width,
                height,
                y: &plane(y)?,
                y_stride: stride,
                u: &chroma(u)?,
                u_stride: stride / 2,
                v: &chroma(v)?,
                v_stride: stride / 2,
            })
            .map(Some)
            .map_err(bad)
    }
}
