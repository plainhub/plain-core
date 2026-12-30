//! Extract an AVC or HEVC random-access frame from an MP4-family video.

use crate::anyhow::{Result, anyhow, ensure};
use std::num::Wrapping;
use std::ops::Range;
use std::sync::Arc;

use crate::h264::common::YuvFrame;
use crate::h264::decoder::Decoder;
use crate::media::isobmff::VideoTrack;
use crate::media::thumbnails::admission::MAX_SOURCE_PIXELS;
use crate::media::thumbnails::encode;
use crate::media::thumbnails::exif::Orientation;
use crate::media::thumbnails::scale;
use crate::media::thumbnails::scale::Bitmap;
use crate::media::thumbnails::still::rows::Rows;

/// How many samples past the located keyframe we feed the decoder at most
/// (covers multi-sample pictures and streams whose "sync" sample is not a
/// clean IDR).
const MAX_FOLLOW_SAMPLES: u32 = 16;

/// Cap on total sample bytes read for one thumbnail.
const MAX_SAMPLE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, PartialEq)]
struct Sample {
    bytes: Vec<u8>,
    units: Vec<Range<usize>>,
}

impl Sample {
    fn new(bytes: Vec<u8>, length_size: usize) -> Result<Self> {
        ensure!((1..=4).contains(&length_size), "invalid NAL length size");
        let mut units = Vec::new();
        let mut offset = 0;
        while offset < bytes.len() {
            let prefix = bytes
                .get(offset..offset + length_size)
                .ok_or_else(|| anyhow!("trailing bytes after last NAL"))?;
            let len = prefix
                .iter()
                .fold(0usize, |size, &byte| (size << 8) | usize::from(byte));
            ensure!(len != 0, "zero-length NAL in sample");
            let start = offset + length_size;
            ensure!(
                len <= bytes.len() - start,
                "NAL length exceeds remaining sample bytes"
            );
            offset = start + len;
            units.push(start..offset);
        }
        Ok(Self { bytes, units })
    }

    fn nals(&self) -> impl Iterator<Item = &[u8]> {
        self.units.iter().map(|range| &self.bytes[range.clone()])
    }
}

#[derive(Debug, PartialEq)]
enum EncodedFrame {
    Avc {
        parameter_sets: Vec<Vec<u8>>,
        sample: Sample,
    },
    Hevc {
        parameter_sets: Vec<Vec<u8>>,
        sample: Sample,
    },
}

fn hevc_parameter_sets<'a>(sets: &'a [Vec<u8>], sample: &'a Sample) -> Vec<&'a [u8]> {
    sets.iter()
        .map(Vec::as_slice)
        .chain(
            sample
                .nals()
                .filter(|nal| (32..=34).contains(&hevc_nal_type(nal))),
        )
        .collect()
}

fn hevc_nal_type(nal: &[u8]) -> u8 {
    (nal[0] >> 1) & 63
}

pub struct FramePlan {
    frame: EncodedFrame,
    orientation: Orientation,
    estimated_bytes: u64,
    first_sample_id: u32,
    follow: Option<(VideoTrack, std::fs::File)>,
}

impl std::fmt::Debug for FramePlan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FramePlan")
            .field("first_sample_id", &self.first_sample_id)
            .field("orientation", &self.orientation)
            .field("estimated_bytes", &self.estimated_bytes)
            .finish_non_exhaustive()
    }
}

impl FramePlan {
    pub fn estimated_bytes(&self) -> u64 {
        self.estimated_bytes
    }
}

/// One-shot extraction (tests, benchmarks). The HTTP layer uses
/// [`plan_keyframe`] + [`decode_plan_to_jpeg`] so admission control can price
/// the decode (YUV+RGB) by the real frame size between the two phases.
pub fn generate_video_thumbnail(path: &str, w: u32, h: u32, quality: u8) -> Result<Vec<u8>> {
    let plan = plan_keyframe(path)?;
    decode_plan_to_jpeg(plan, w, h, quality)
}

/// Phase 1 (cheap I/O): open the container, pick the video track, locate the
/// keyframe at the heuristic timepoint, read its bytes. Reads the moov box
/// and the target samples only — the file is never loaded whole.
pub fn plan_keyframe(path: &str) -> Result<FramePlan> {
    let file = std::fs::File::open(path)?;
    let mut reader = std::io::BufReader::new(file);
    let mut track = VideoTrack::read_thumbnail(&mut reader)?;
    let orientation = match track.rotation {
        90 => Orientation(6),
        180 => Orientation(3),
        270 => Orientation(8),
        _ => Orientation::NORMAL,
    };

    let (frame_w, frame_h) = (track.width, track.height);
    let pixels = u64::from(frame_w) * u64::from(frame_h);
    ensure!(
        pixels <= MAX_SOURCE_PIXELS,
        "video frame {frame_w}x{frame_h} exceeds pixel guard"
    );

    let duration_secs = (track.duration_ticks / u64::from(track.timescale)) as u32;
    let timepoint = compute_video_timepoint(duration_secs);
    let target_tick = (timepoint * f64::from(track.timescale)) as u64;

    ensure!(track.sample_count != 0, "video track has no samples");
    let first_sample_id = track.keyframe_at(target_tick);
    let hevc = matches!(&track.sample_entry, b"hvc1" | b"hev1");
    let mut file = reader.into_inner();
    let bytes = track
        .read_sample(&mut file, first_sample_id, MAX_SAMPLE_BYTES)?
        .filter(|bytes| !hevc || !bytes.is_empty())
        .ok_or_else(|| {
            if hevc {
                anyhow!("no readable HEVC keyframe")
            } else {
                anyhow!("no readable samples at id {first_sample_id}")
            }
        })?;
    let sample = Sample::new(bytes, track.nal_length_size)?;
    let parameter_sets = std::mem::take(&mut track.parameter_sets);
    if hevc {
        ensure!(
            sample.nals().all(|nal| nal.len() >= 2),
            "short HEVC NAL header"
        );
        let coded_pixels =
            heic_rs::hevc::coded_pixels(&hevc_parameter_sets(&parameter_sets, &sample))?;
        ensure!(
            coded_pixels <= MAX_SOURCE_PIXELS,
            "HEVC keyframe exceeds pixel guard"
        );
        return Ok(FramePlan {
            frame: EncodedFrame::Hevc {
                parameter_sets,
                sample,
            },
            orientation,
            estimated_bytes: coded_pixels.max(pixels) * 16,
            first_sample_id,
            follow: None,
        });
    }

    Ok(FramePlan {
        frame: EncodedFrame::Avc {
            parameter_sets,
            sample,
        },
        orientation,
        estimated_bytes: pixels * 5,
        first_sample_id,
        follow: Some((track, file)),
    })
}

enum DecodedFrame {
    Avc(YuvFrame),
    Hevc(heic_rs::hevc::Frame),
}

impl DecodedFrame {
    fn dimensions(&self) -> (u32, u32) {
        match self {
            Self::Avc(frame) => (frame.width as u32, frame.height as u32),
            Self::Hevc(frame) => (frame.width, frame.height),
        }
    }
}

static FRAMES: super::workers::Decodes<EncodedFrame, DecodedFrame> = super::workers::Decodes::new();

fn decode_frame(plan: FramePlan) -> Result<Arc<DecodedFrame>> {
    let mut decoder = Decoder::new();
    let mut remaining = MAX_SAMPLE_BYTES;
    // Only a frame completed by the first sample can be shared by that sample alone.
    let first = FRAMES.run(plan.frame, |frame| match frame {
        EncodedFrame::Avc {
            parameter_sets,
            sample,
        } => {
            remaining -= sample.bytes.len();
            let nals = parameter_sets
                .iter()
                .map(Vec::as_slice)
                .chain(sample.nals());
            decoder
                .decode_nals(nals, false)
                .map_err(|e| anyhow!("H.264 decode failed: {e}"))?
                .map(DecodedFrame::Avc)
                .ok_or_else(|| anyhow!("H.264 stream yielded no frame"))
        }
        EncodedFrame::Hevc {
            parameter_sets,
            sample,
        } => {
            let parameter_sets = hevc_parameter_sets(parameter_sets, sample);
            let slices: Vec<_> = sample
                .nals()
                .filter(|nal| hevc_nal_type(nal) <= 31)
                .collect();
            Ok(DecodedFrame::Hevc(heic_rs::hevc::decode_still_limited(
                &parameter_sets,
                &slices,
                MAX_SOURCE_PIXELS,
            )?))
        }
    });
    let (mut error, track, mut file) = match (first, plan.follow) {
        (Err(error), Some((track, file))) => (error, track, file),
        (result, _) => return result,
    };
    let last = plan
        .first_sample_id
        .saturating_add(MAX_FOLLOW_SAMPLES)
        .min(track.sample_count);
    for id in plan.first_sample_id..last {
        let Some(bytes) = track.read_sample(&mut file, id + 1, remaining)? else {
            break;
        };
        remaining -= bytes.len();
        let sample = Sample::new(bytes, track.nal_length_size)?;
        match decoder.decode_nals(sample.nals(), false) {
            Ok(Some(frame)) => return Ok(Arc::new(DecodedFrame::Avc(frame))),
            Ok(None) => {}
            Err(e) => error = anyhow!("H.264 decode failed: {e}"),
        }
    }
    Err(error)
}

pub fn decode_plan_to_jpeg(
    plan: FramePlan,
    width: u32,
    height: u32,
    quality: u8,
) -> Result<Vec<u8>> {
    let bitmap = thumbnail_bitmap(plan, (width, height), false, None)?;
    encode::encode_jpeg(bitmap, quality)
}

pub(super) fn thumbnail_bitmap(
    plan: FramePlan,
    mut bounds: (u32, u32),
    center_crop: bool,
    short_edge: Option<u32>,
) -> Result<Bitmap> {
    let orientation = plan.orientation;
    if orientation.swaps_axes() && (center_crop || short_edge.is_none()) {
        bounds = (bounds.1, bounds.0);
    }
    let frame = decode_frame(plan)?;
    Ok(render_frame(&frame, bounds, center_crop, short_edge)?.apply_orientation(orientation))
}

fn render_frame(
    frame: &DecodedFrame,
    bounds: (u32, u32),
    center_crop: bool,
    short_edge: Option<u32>,
) -> Result<Bitmap> {
    let (source_w, source_h) = frame.dimensions();
    let crop = center_crop.then_some(bounds);
    let (crop_w, crop_h) = scale::crop_size(source_w, source_h, crop);
    let (target_w, target_h) =
        crop.unwrap_or_else(|| super::target_size(source_w, source_h, bounds, short_edge));
    let left = (source_w - crop_w) / 2;
    let top = (source_h - crop_h) / 2;
    let mut rows = Rows::<3>::new(crop_w, crop_h, target_w, target_h);
    match frame {
        DecodedFrame::Avc(frame) if rows.remaining() > 1 => {
            let mut y = top;
            while y < top + crop_h {
                let pair = y % 2 == 0 && rows.remaining() >= 2;
                let count = if pair { 2 } else { 1 };
                rows.accumulate(count, |sums, add| {
                    if pair {
                        avc_row::<32, true, _>(frame, y as usize, left as usize, sums, add);
                    } else {
                        avc_row::<32, false, _>(frame, y as usize, left as usize, sums, add);
                    }
                });
                y += count;
            }
        }
        DecodedFrame::Avc(frame) => {
            let mut rgb = vec![0; crop_w as usize * 3];
            for y in top..top + crop_h {
                avc_rgb_row(frame, y as usize, left as usize, &mut rgb);
                rows.push(&rgb);
            }
        }
        DecodedFrame::Hevc(frame) => {
            heic_rs::color::rgb8_rows(
                frame,
                left..left + crop_w,
                top..top + crop_h,
                MAX_SOURCE_PIXELS,
                |row| rows.push(row),
            )?;
        }
    }
    let (rgb, width, height) = rows.finish();
    Ok(scale::fir_resize(
        Bitmap::new_rgb(rgb, width, height),
        target_w,
        target_h,
    ))
}

/// Frame timepoint heuristic (unchanged from the original pipeline).
fn compute_video_timepoint(duration_secs: u32) -> f64 {
    if duration_secs < 4 {
        0.0
    } else if duration_secs < 60 {
        1.0
    } else {
        f64::from(duration_secs) * 0.1
    }
}

pub(crate) fn avc_rgb_row(frame: &YuvFrame, y: usize, left: usize, rgb: &mut [u8]) {
    avc_row::<16, false, _>(frame, y, left, rgb, false);
}

fn avc_row<const BLOCK: usize, const PAIR: bool, T: Copy + From<u8> + std::ops::AddAssign>(
    frame: &YuvFrame,
    y: usize,
    left: usize,
    rgb: &mut [T],
    add: bool,
) {
    let (pixels, _) = rgb.as_chunks_mut::<3>();
    let start = y * frame.width + left;
    let luma = &frame.y[start..start + pixels.len()];
    let next = if PAIR { start + frame.width } else { start };
    let second = &frame.y[next..next + pixels.len()];
    let chroma = (y / 2) * frame.chroma_width() + left / 2;
    let u = &frame.u[chroma..];
    let v = &frame.v[chroma..];
    let [offset, scale, rv, gu, gv, bu] = if frame.full_range {
        [0, 256, 359, 88, 183, 454]
    } else {
        [16, 298, 409, 100, 208, 516]
    }
    .map(Wrapping);
    let pixel = |a: u8, b: u8, u: u8, v: u8| {
        let d = Wrapping(i32::from(u) - 128);
        let e = Wrapping(i32::from(v) - 128);
        let delta = [rv * e, -gu * d - gv * e, bu * d];
        let convert = |y: u8| {
            let c = scale * (Wrapping(i32::from(y)) - offset) + Wrapping(128);
            delta.map(|x| T::from(((c + x).0.clamp(0, i32::from(u16::MAX)) >> 8) as u8))
        };
        let mut color = convert(a);
        if PAIR {
            let other = convert(b);
            for i in 0..3 {
                color[i] += other[i];
            }
        }
        color
    };
    let store = |dst: &mut [T; 3], color: [T; 3]| {
        if add {
            for i in 0..3 {
                dst[i] += color[i];
            }
        } else {
            *dst = color;
        }
    };

    let odd = left % 2;
    if odd != 0 {
        store(&mut pixels[0], pixel(luma[0], second[0], u[0], v[0]));
    }

    // Expand chroma before the matrix so each lane reads one sample from each plane.
    let (other, end) = second[odd..].as_chunks::<BLOCK>();
    let (blocks, tail) = luma[odd..].as_chunks::<BLOCK>();
    let (out, last) = pixels[odd..].as_chunks_mut::<BLOCK>();
    #[cfg(test)]
    {
        tests::AVC_BLOCKS.set(blocks.len());
        if PAIR {
            tests::AVC_PAIRS.set(tests::AVC_PAIRS.get() + 1);
        }
    }
    let mut pos = odd;
    for ((dst, ys), zs) in out.iter_mut().zip(blocks).zip(other) {
        let expand = |plane: &[u8]| -> [u8; BLOCK] {
            let samples = &plane[pos..pos + BLOCK / 2];
            std::array::from_fn(|i| samples[i / 2])
        };
        let (us, vs) = (expand(u), expand(v));
        let (mut r, mut g, mut b) = (
            [T::from(0); BLOCK],
            [T::from(0); BLOCK],
            [T::from(0); BLOCK],
        );
        for i in 0..BLOCK {
            [r[i], g[i], b[i]] = pixel(ys[i], zs[i], us[i], vs[i]);
        }
        for i in 0..BLOCK {
            store(&mut dst[i], [r[i], g[i], b[i]]);
        }
        pos += BLOCK / 2;
    }
    for (i, dst) in last.iter_mut().enumerate() {
        store(dst, pixel(tail[i], end[i], u[pos + i / 2], v[pos + i / 2]));
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/media/thumbnails/video.rs"]
mod tests;
