//! High-performance pure-Rust thumbnail engine.
//!
//! Decodes and resizes images, embedded covers and video keyframes. The caller owns the cache.

pub mod admission;
mod bmp;
pub mod decode;
pub mod encode;
pub mod exif;
pub mod lru;
pub mod pjpeg;
pub mod scale;
mod thumb_hash;
pub mod sniff;
mod still;
pub mod video;
mod workers;

use crate::anyhow::{Result, bail};
use super::thumbnail_limits::target_size;
use bytes::Bytes;

use exif::Orientation;
use scale::Bitmap;
use sniff::{ImageKind, Sniffed};

/// Largest thumbnail box side accepted from query params.
pub const MAX_TARGET_DIM: u32 = 16_384;

/// Files at or below this size that already fit the target box are served
/// as-is (passthrough) instead of being re-encoded.
pub const PASSTHROUGH_MAX_BYTES: u64 = 1024 * 1024;

/// How much of a file we read to sniff + parse EXIF orientation.
const HEAD_READ: usize = 256 * 1024;

/// Big-to-small JPEG requests (downscale ratio ≥ 2 on either axis) decode
/// via `jpeg-decoder` with IDCT scaling, so the full-resolution bitmap
/// never materializes — the same shrink-on-load libvips/ffmpeg use. Near
/// full-size requests go through the `image` crate (zune-jpeg), whose
/// full decode is faster when almost every decoded pixel is needed.
fn jpeg_use_scaled(w: u32, h: u32, tw: u32, th: u32) -> bool {
    (tw > 0 && w >= tw * 2) || (th > 0 && h >= th * 2)
}

// The DC grid must cover both target axes before discarding AC coefficient values.
fn dc_fast_eligible(s: Sniffed, tw: u32, th: u32) -> bool {
    tw > 0 && th > 0 && tw <= s.width.div_ceil(8) && th <= s.height.div_ceil(8)
}

#[derive(Clone)]
struct ThumbSpec {
    path: String,
    w: u32,
    h: u32,
    quality: u8,
    file_size: i64,
    center_crop: bool,
    short_edge: Option<u32>,
}

impl ThumbSpec {
    /// Clamp hostile query params into a sane request.
    fn sanitize(path: &str, w: i32, h: i32, quality: i32, size: i64) -> Self {
        ThumbSpec {
            path: path.to_string(),
            w: w.clamp(0, MAX_TARGET_DIM as i32) as u32,
            h: h.clamp(0, MAX_TARGET_DIM as i32) as u32,
            quality: quality.clamp(1, 100) as u8,
            file_size: size,
            center_crop: false,
            short_edge: None,
        }
    }
}

pub fn read_original_thumbnail(
    file: impl std::io::Read + std::io::Seek,
    size: u64,
    width: u32,
    height: u32,
    short_edge: Option<u32>,
) -> std::io::Result<Option<Vec<u8>>> {
    use crate::utils::range_reader::RangeReader;
    use std::io::{BufRead, BufReader, Cursor, Read, Seek};
    if size > PASSTHROUGH_MAX_BYTES {
        return Ok(None);
    }
    let mut reader = BufReader::new(file);
    let head = reader.fill_buf()?;
    let jpeg = head.starts_with(b"\xff\xd8");
    match sniff::sniff_header(head) {
        Ok(source) => {
            if !source.kind.can_passthrough() {
                return Ok(None);
            }
            // A square bounding box and a short-edge limit are independent of EXIF orientation.
            if width != 0 && width == height
                && (source.width.max(source.height) > width
                    || short_edge.is_some_and(|limit| source.width.min(source.height) > limit))
            {
                return Ok(None);
            }
        }
        Err(sniff::SniffError::Unknown) if !jpeg => return Ok(None),
        Err(_) => {}
    }
    let fits = |source: Sniffed| {
        source.orientation == 1
            && target_size(source.width, source.height, (width, height), short_edge)
                == (source.width, source.height)
    };
    if jpeg {
        let mut prefix = Cursor::new(head);
        match sniff::sniff_jpeg(&mut prefix, true) {
            Ok(source) if prefix.position() < head.len() as u64 => {
                if !fits(source) {
                    return Ok(None);
                }
            }
            _ => {
                let range = RangeReader::new(reader.get_mut(), 0, PASSTHROUGH_MAX_BYTES + 1)?;
                if !sniff::sniff_jpeg(&mut BufReader::new(range), true).is_ok_and(fits) {
                    return Ok(None);
                }
                reader.rewind()?;
            }
        }
    }
    let mut bytes = Vec::new();
    reader.take(PASSTHROUGH_MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > PASSTHROUGH_MAX_BYTES {
        return Ok(None);
    }
    let original = jpeg
        || (sniff::sniff_header(&bytes).is_ok_and(|source| source.kind.can_passthrough() && fits(source))
            && exif::orientation(&bytes).is_none_or(|value| value == 1));
    Ok(original.then_some(bytes))
}

fn stored_target_size(spec: &ThumbSpec, s: Sniffed, orientation: Orientation) -> (u32, u32) {
    let (uw, uh) = if orientation.swaps_axes() {
        (s.height, s.width)
    } else {
        (s.width, s.height)
    };
    let (tw, th) = target_size(uw, uh, (spec.w, spec.h), spec.short_edge);

    // Resize in stored coordinates, then orient the smaller bitmap.
    if orientation.swaps_axes() { (th, tw) } else { (tw, th) }
}

enum StillOutput {
    Encoded,
    Hash,
}

async fn process_image(
    spec: &ThumbSpec,
    s: Sniffed,
    mut input: ImageInput,
    output: StillOutput,
) -> Result<Vec<u8>> {
    let orientation = Orientation(s.orientation);
    let (rw, rh) = stored_target_size(spec, s, orientation);

    // Decompression-bomb guard for full decodes; scaled JPEG decodes only
    // materialize their scaled output, so they are priced by that instead.
    let scaled_jpeg = s.kind == ImageKind::Jpeg
        && (jpeg_use_scaled(s.width, s.height, rw, rh) || dc_fast_eligible(s, rw, rh));
    if !scaled_jpeg && u64::from(s.width) * u64::from(s.height) > admission::MAX_SOURCE_PIXELS {
        bail!("source {}x{} exceeds pixel guard", s.width, s.height);
    }
    let preview = if spec.short_edge.is_none() && orientation == Orientation::NORMAL {
        crate::utils::image_metadata::thumbnail(&input.head).and_then(|bytes| {
            let dimensions = sniff::sniff_header(bytes).ok()?;
            (dimensions.kind == ImageKind::Jpeg && dimensions.width >= rw && dimensions.height >= rh)
                .then(|| (bytes.to_vec(), dimensions))
        })
    } else {
        None
    };
    let mut est = estimated_decoded_bytes(s, rw, rh);
    if let Some((_, dimensions)) = &preview {
        est = est.max(estimated_decoded_bytes(*dimensions, rw, rh));
    }
    let est = est
        .saturating_mul(2)
        .saturating_add(u64::from(spec.w) * u64::from(spec.h) * 4);
    let est = est.saturating_add(if matches!(s.kind, ImageKind::Avif | ImageKind::Heif) {
        (spec.file_size.max(0) as u64).saturating_mul(2)
    } else {
        dc_input_bytes(s, rw, rh, spec.file_size)
    });

    let spec = spec.clone();
    admission::global()
        .run(est, move || {
            let finish = |bitmap| match output {
                StillOutput::Encoded => encode_bitmap(bitmap, spec.quality, s.preserve_alpha),
                StillOutput::Hash => Ok(thumb_hash::from_bitmap(&bitmap)),
            };
            let preview = preview.as_ref().map(|(bytes, _)| bytes.as_slice());
            if s.kind == ImageKind::Png {
                return finish(decode::png_thumbnail(&spec, s)?);
            }
            let _priority = (spec.short_edge.is_some_and(|edge| edge >= 1024)
                && scaled_jpeg && !dc_fast_eligible(s, rw, rh))
                .then(|| pjpeg::PREVIEW.lock().unwrap_or_else(|e| e.into_inner()));
            if matches!(output, StillOutput::Encoded)
                && spec.short_edge == Some(1024) && spec.quality == 85
                && orientation == Orientation::NORMAL && !s.progressive
                && scaled_jpeg && !dc_fast_eligible(s, rw, rh)
                && rw.max(rh) <= 2048
            {
                use std::io::{Read, Seek, SeekFrom};
                let result = match &mut input.jpeg_tail {
                    Some(file) => decode::jpeg_preview(input.head.as_slice().chain(file), rw, rh),
                    None => decode::jpeg_preview(input.head.as_slice(), rw, rh),
                };
                if let Ok(bytes) = result {
                    return Ok(bytes);
                }
                if let Some(file) = &mut input.jpeg_tail {
                    file.seek(SeekFrom::Start(input.head.len() as u64))?;
                }
            }
            let (bm, orientation, (rw, rh)) = if s.kind == ImageKind::WebP {
                let (bm, orientation) = decode::image_full_with_orientation(std::path::Path::new(&spec.path))?;
                (bm, orientation, stored_target_size(&spec, s, orientation))
            } else {
                (decode_to_target(&spec.path, input, s, rw, rh, preview)?, orientation, (rw, rh))
            };
            let bm = scale::resize_to(bm, rw, rh);
            let bm = bm.apply_orientation(orientation);
            finish(bm)
        })
        .await?
}

fn decode_to_target(
    path: &str,
    mut input: ImageInput,
    s: Sniffed,
    rw: u32,
    rh: u32,
    preview: Option<&[u8]>,
) -> Result<Bitmap> {
    if let Some(bytes) = preview
        && let Ok(bitmap) = decode::jpeg_scaled_bytes(bytes, rw, rh)
    {
        return Ok(bitmap);
    }
    let p = std::path::Path::new(path);
    if matches!(s.kind, ImageKind::Tiff | ImageKind::Avif | ImageKind::Heif) {
        return still::thumbnail(p, s.kind, rw, rh);
    }
    if s.kind == ImageKind::Bmp {
        return bmp::thumbnail(p, rw, rh, None);
    }
    if s.kind != ImageKind::Jpeg {
        return decode::image_full(p);
    }
    use std::io::Read;
    let dc = dc_fast_eligible(s, rw, rh);
    let scaled = jpeg_use_scaled(s.width, s.height, rw, rh);
    if dc && s.progressive && let Some(bitmap) = pjpeg::decode_dc(&mut input.head, true) {
        return Ok(bitmap);
    }
    if let Some(mut file) = input.jpeg_tail {
        if !dc && scaled {
            let reader = input.head.as_slice().chain(file);
            return decode::jpeg_scaled_stream(reader, rw, rh).or_else(|_| decode::image_full(p));
        }
        if let Err(error) = file.read_to_end(&mut input.head) {
            if dc && scaled {
                return decode::jpeg_scaled(p, rw, rh).or_else(|_| decode::image_full(p));
            }
            return Err(error.into());
        }
    }
    if dc && let Some(bitmap) = pjpeg::decode_dc(&mut input.head, false) {
        return Ok(bitmap);
    }
    if scaled && let Ok(bitmap) = decode::jpeg_scaled_bytes(&input.head, rw, rh) {
        return Ok(bitmap);
    }
    decode::jpeg_full(input.head)
}

fn dc_input_bytes(s: Sniffed, rw: u32, rh: u32, file_size: i64) -> u64 {
    if s.kind == ImageKind::Jpeg && dc_fast_eligible(s, rw, rh) {
        file_size.max(0) as u64
    } else {
        0
    }
}

fn estimated_decoded_bytes(s: Sniffed, rw: u32, rh: u32) -> u64 {
    if s.work_bytes > 0 {
        let factor = (s.width / rw.max(1)).min(s.height / rh.max(1)).clamp(1, 64);
        return s.work_bytes.saturating_add(
            u64::from(s.width.div_ceil(factor)) * u64::from(s.height.div_ceil(factor)) * 4,
        );
    }
    let px: u64 = if s.kind == ImageKind::Jpeg && dc_fast_eligible(s, rw, rh) {
        u64::from(s.width.div_ceil(8)) * u64::from(s.height.div_ceil(8))
    } else if s.kind == ImageKind::Jpeg && jpeg_use_scaled(s.width, s.height, rw, rh) {
        let (sw, sh) = decode::predict_scaled(s.width, s.height, rw, rh);
        u64::from(sw) * u64::from(sh)
    } else {
        u64::from(s.width) * u64::from(s.height)
    };
    px.saturating_mul(4)
}

// ---------------------------------------------------------------------------
// Non-image dispatch: cover art, then pure-Rust video frame extraction
// ---------------------------------------------------------------------------

async fn process_non_image<T: Send + 'static>(
    spec: &ThumbSpec,
    finish: impl FnOnce(Bitmap) -> Result<T> + Send + 'static,
) -> Result<T> {
    let path = spec.path.clone();

    {
        let cover = admission::global()
            .run(0, move || crate::media::cover::extract_cover(&path))
            .await?;
        if let Some(cover) = cover {
            let dimensions = sniff::sniff_header(&cover.bytes)?;
            if u64::from(dimensions.width) * u64::from(dimensions.height)
                > admission::MAX_SOURCE_PIXELS
            {
                bail!("cover exceeds pixel guard");
            }
            let est = u64::from(dimensions.width) * u64::from(dimensions.height) * 8
                + u64::from(spec.w) * u64::from(spec.h) * 4;
            let request = spec.clone();
            return admission::global()
                .run(est, move || {
                    let bitmap = resize_bitmap(decode::image_from_bytes(&cover.bytes)?, &request);
                    finish(bitmap)
                })
                .await?;
        }
    }
    if is_video_ext(&spec.path) {
        let path = spec.path.clone();
        let plan = tokio::task::spawn_blocking(move || video::plan_keyframe(&path)).await??;
        let est = plan
            .estimated_bytes()
            .saturating_mul(2)
            .saturating_add(u64::from(spec.w) * u64::from(spec.h) * 4);
        let (bounds, center_crop, short_edge) = ((spec.w, spec.h), spec.center_crop, spec.short_edge);
        return admission::global()
            .run(est, move || {
                let bitmap = video::thumbnail_bitmap(plan, bounds, center_crop, short_edge)?;
                finish(bitmap)
            })
            .await?;
    }

    bail!("unsupported file type for thumbnail")
}

fn resize_bitmap(bm: Bitmap, spec: &ThumbSpec) -> Bitmap {
    if spec.center_crop {
        scale::resize_to_fill(bm, spec.w, spec.h)
    } else {
        let (w, h) = target_size(bm.width(), bm.height(), (spec.w, spec.h), spec.short_edge);
        scale::resize_to(bm, w, h)
    }
}

fn encode_bitmap(bitmap: Bitmap, quality: u8, png: bool) -> Result<Vec<u8>> {
    if png {
        encode::encode_png(bitmap)
    } else {
        encode::encode_jpeg(bitmap, quality)
    }
}

fn is_video_ext(path: &str) -> bool {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    matches!(
        ext.as_str(),
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "flv" | "m4v"
    )
}

#[derive(Default)]
struct ImageInput {
    head: Vec<u8>,
    jpeg_tail: Option<std::fs::File>,
}

async fn inspect_image(path: &str) -> Result<(ImageInput, Option<Sniffed>)> {
    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        use std::io::Read;
        let Ok(mut file) = std::fs::File::open(&path) else {
            return Ok((ImageInput::default(), None));
        };
        let mut input = ImageInput::default();
        let head = &mut input.head;
        if (&mut file).take(64).read_to_end(head).is_err() {
            return Ok((ImageInput::default(), None));
        }
        if let Some(kind) = still::kind(head) {
            return Ok((input, Some(still::probe(std::path::Path::new(&path), kind)?)));
        }
        let jpeg = head.starts_with(b"\xff\xd8");
        let limit = if jpeg {
            HEAD_READ
        } else if head.starts_with(b"BM") {
            70 // The BMP alpha mask occupies bytes 66..70.
        } else {
            64
        };
        if head.len() < limit && head.len() == 64 {
            head.reserve(limit - 64);
            if (&mut file).take((limit - 64) as u64).read_to_end(head).is_err() {
                return Ok((ImageInput::default(), None));
            }
        }
        let facts = if jpeg {
            let facts = inspect_jpeg(head, &mut file)?;
            if head.len() == HEAD_READ && facts.is_some() {
                input.jpeg_tail = Some(file);
            }
            facts
        } else {
            sniff::sniff_header(head).ok()
        };
        Ok((input, facts))
    })
    .await?
}

fn inspect_jpeg(head: &[u8], file: &mut (impl std::io::Read + std::io::Seek)) -> Result<Option<Sniffed>> {
    let mut cursor = std::io::Cursor::new(head);
    let facts = sniff::sniff_jpeg(&mut cursor, true);
    // A SOF before the prefix boundary does not rule out a later EXIF marker.
    if head.len() == HEAD_READ && (facts.is_err() || cursor.position() >= HEAD_READ as u64) {
        let result = sniff::sniff_jpeg(&mut std::io::BufReader::new(&mut *file), true);
        file.seek(std::io::SeekFrom::Start(HEAD_READ as u64))?;
        return Ok(result.ok());
    }
    Ok(facts.ok())
}

pub use crate::media::thumbnail_limits::compute_target_size;

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/media/thumbnails/mod.rs"]
mod tests;

pub async fn generate_still(
    path: &str,
    width: u32,
    height: u32,
    short_edge: Option<u32>,
) -> Result<Option<Bytes>> {
    let size = tokio::fs::metadata(path).await?.len();
    process_still(path, width, height, short_edge, size, StillOutput::Encoded)
        .await.map(|bytes| bytes.map(Bytes::from))
}

async fn process_still(
    path: &str,
    width: u32,
    height: u32,
    short_edge: Option<u32>,
    size: u64,
    output: StillOutput,
) -> Result<Option<Vec<u8>>> {
    if size == 0 {
        return Ok(None);
    }
    let (input, source) = inspect_image(path).await?;
    let source = source.ok_or_else(|| crate::anyhow::anyhow!("unsupported file type for thumbnail"))?;
    let mut spec = ThumbSpec::sanitize(path, width.try_into()?, height.try_into()?, 85, size.try_into()?);
    spec.short_edge = short_edge;
    Ok(Some(process_image(&spec, source, input, output).await?))
}

pub async fn render_thumb_hash(path: &str, video: bool, size: u64) -> Result<Option<Vec<u8>>> {
    let edge = thumb_hash::SAMPLE_EDGE;
    if video {
        let mut spec = ThumbSpec::sanitize(path, edge as i32, edge as i32, 85, size.try_into()?);
        spec.center_crop = true;
        return Ok(Some(process_non_image(&spec, |bitmap| {
            Ok(thumb_hash::from_bitmap(&bitmap))
        }).await?));
    }
    process_still(path, edge, edge, None, size, StillOutput::Hash).await
}

pub async fn render(
    path: &str,
    width: u32,
    height: u32,
    center_crop: bool,
    short_edge: Option<u32>,
) -> Result<Bytes> {
    let size = tokio::fs::metadata(path).await?.len();
    let mut spec = ThumbSpec::sanitize(path, width.try_into()?, height.try_into()?, 85, size.try_into()?);
    spec.short_edge = short_edge;
    let (input, image) = inspect_image(path).await?;
    let quality = spec.quality;
    let bytes = if let Some(source) = image {
        process_image(&spec, source, input, StillOutput::Encoded).await?
    } else {
        if center_crop && (spec.w == 0 || spec.h == 0) {
            bail!("positive crop dimensions required");
        }
        spec.center_crop = center_crop;
        process_non_image(&spec, move |bitmap| encode::encode_jpeg(bitmap, quality)).await?
    };
    Ok(Bytes::from(bytes))
}

pub async fn png_preview(path: &str) -> Result<Vec<u8>> {
    let owned = path.to_owned();
    let (facts, size) = tokio::task::spawn_blocking(move || -> Result<_> {
        let mut file = std::fs::File::open(&owned)?;
        let size = file.metadata()?.len();
        let mut head = [0; 64];
        let length = std::io::Read::read(&mut file, &mut head)?;
        let kind = still::kind(&head[..length])
            .ok_or_else(|| crate::anyhow::anyhow!("Unsupported preview image"))?;
        Ok((still::probe(std::path::Path::new(&owned), kind)?, size))
    })
    .await??;
    if u64::from(facts.width) * u64::from(facts.height) > admission::MAX_SOURCE_PIXELS {
        bail!("Preview exceeds pixel limit");
    }
    let pixels = u64::from(facts.width) * u64::from(facts.height);
    let cost = facts
        .work_bytes
        .saturating_add(pixels.saturating_mul(8))
        .saturating_add(size.saturating_mul(2));
    let path = path.to_owned();
    admission::global()
        .run(cost, move || {
            let image = still::thumbnail(
                std::path::Path::new(&path),
                facts.kind,
                facts.width,
                facts.height,
            )?;
            encode::encode_png(image.apply_orientation(Orientation(facts.orientation)))
        })
        .await?
}
