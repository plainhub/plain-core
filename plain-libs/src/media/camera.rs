use super::thumbnails::video::avc_rgb_row;
use crate::h264::{common::YuvFrame, decoder::Decoder};

pub const WIDTH: usize = 1280;
pub const HEIGHT: usize = 720;

#[derive(Default)]
pub struct CameraDecoder {
    decoder: Decoder,
}

impl CameraDecoder {
    pub fn decode(&mut self, annex_b: &[u8], key: bool, turns: u8) -> Result<Vec<u8>, String> {
        if key {
            self.decoder = Decoder::new();
        }
        let mut bytes = annex_b;
        let mut picture = None;
        while !bytes.is_empty() {
            let body = bytes
                .strip_prefix(&[0, 0, 0, 1])
                .or_else(|| bytes.strip_prefix(&[0, 0, 1]))
                .ok_or("Missing H.264 start code")?;
            let next = body.windows(3).position(|w| w == [0, 0, 1]);
            let end = next.map_or(body.len(), |n| {
                if n > 0 && body[n - 1] == 0 { n - 1 } else { n }
            });
            let (nal, rest) = body.split_at(end);
            bytes = rest;
            let header = *nal.first().ok_or("Empty H.264 unit")?;
            let kind = header & 31;
            if header & 128 != 0
                || !matches!(kind, 1 | 5..=9 | 12)
                || (matches!(kind, 1 | 5) && key != (kind == 5))
            {
                return Err("Unexpected camera NAL".into());
            }
            let frame = self.decoder.decode_nals([nal], true).map_err(|e| e.to_string())?;
            if kind == 7
                && self.decoder.sps.values().any(|s| {
                    s.pic_width_in_mbs != WIDTH / 16
                        || s.pic_height_in_mbs != HEIGHT / 16
                        || s.max_num_ref_frames > 16
                        || s.frame_crop_left
                            | s.frame_crop_right
                            | s.frame_crop_top
                            | s.frame_crop_bottom
                            != 0
                })
            {
                return Err("Unexpected camera SPS".into());
            }
            if let Some(frame) = frame {
                if picture.replace(frame).is_some() {
                    return Err("Multiple camera pictures".into());
                }
            }
        }
        let frame = picture.ok_or("Missing camera picture")?;
        if frame.width != WIDTH || frame.height != HEIGHT || turns > 3 {
            return Err("Invalid camera frame".into());
        }
        Ok(oriented_rgb(&frame, turns))
    }
}

fn oriented_rgb(frame: &YuvFrame, turns: u8) -> Vec<u8> {
    let mut rgb = vec![0; WIDTH * HEIGHT * 3];
    if turns % 2 == 0 {
        for (y, row) in rgb.chunks_exact_mut(WIDTH * 3).enumerate() {
            avc_rgb_row(frame, y, 0, row);
        }
    } else {
        // Rotate only the centered source strip that fills a landscape frame.
        let strip = (HEIGHT * HEIGHT / WIDTH + 1) & !1;
        let left = (WIDTH - strip) / 2;
        let mut column = vec![0; strip * 3];
        for x in 0..WIDTH {
            let source_y = HEIGHT - 1 - (2 * x + 1) * HEIGHT / (2 * WIDTH);
            avc_rgb_row(frame, source_y, left, &mut column);
            for (row, target) in rgb.chunks_exact_mut(WIDTH * 3).enumerate() {
                let src = ((2 * row + 1) * HEIGHT / (2 * WIDTH)) * 3;
                target[3 * x..3 * x + 3].copy_from_slice(&column[src..src + 3]);
            }
        }
    }
    if turns >= 2 {
        rgb.as_chunks_mut::<3>().0.reverse();
    }
    rgb
}

#[cfg(test)]
#[path = "../../../tests/plain-libs/unit/media/camera.rs"]
mod tests;
