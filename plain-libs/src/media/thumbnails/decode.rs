use crate::media::thumbnails::scale::Bitmap;
use crate::anyhow::{Result, bail};
use std::io::{self, BufRead, BufReader, Read};

/// Largest JPEG dimension accepted by `Decoder::scale` (u16 API).
const SCALE_DIM_MAX: u32 = 65_535;

/// Predict the output dimensions `crate::jpeg::Decoder::scale` will pick
/// for a source of (w, h) with target box (tw, th).
///
/// Mirrors the crate's rule: the smallest supported scale factor (most
/// aggressive reduction: 1/8 first) whose result is ≥ the requested size in
/// at least one axis. Used for admission pricing *before* decoding and
/// asserted against real decoder output in benchmarks/tests.
pub fn predict_scaled(w: u32, h: u32, tw: u32, th: u32) -> (u32, u32) {
    for f in [8u32, 4, 2, 1] {
        let sw = w.div_ceil(f);
        let sh = h.div_ceil(f);
        if sw >= tw || sh >= th {
            return (sw, sh);
        }
    }
    (w, h)
}

struct JpegInput<R>(BufReader<R>);

impl<R: Read> BufRead for JpegInput<R> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.0.fill_buf()
    }
    fn consume(&mut self, amount: usize) {
        self.0.consume(amount);
    }
}

impl<R: Read> Read for JpegInput<R> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        self.0.read(out)
    }

    #[inline]
    fn read_exact(&mut self, out: &mut [u8]) -> io::Result<()> {
        // JPEG entropy decoding asks for one byte at a time; refill only at window boundaries.
        if let [byte] = out
            && let Some(&next) = self.0.buffer().first()
        {
            *byte = next;
            self.0.consume(1);
            return Ok(());
        }
        self.0.read_exact(out)
    }
}

/// Decode a JPEG file directly at reduced resolution (IDCT scaling).
/// `tw`/`th` describe the *final* thumbnail box; the decoder returns the
/// nearest supported scale ≥ that box.
pub fn jpeg_scaled(path: &std::path::Path, tw: u32, th: u32) -> Result<Bitmap> {
    let file = std::fs::File::open(path)?;
    jpeg_scaled_stream(file, tw, th)
}

pub(super) fn jpeg_preview(input: impl Read, w: u32, h: u32) -> Result<Vec<u8>> {
    let mut decoder = crate::jpeg::Decoder::new(JpegInput(BufReader::with_capacity(64 * 1024, input)));
    let (sw, sh) = decoder.scale(w.try_into()?, h.try_into()?)?;
    let (sw, sh) = (u32::from(sw), u32::from(sh));
    if sw <= w || sh <= h || sw >= 2 * w || sh >= 2 * h {
        bail!("expected single-pass JPEG downscale");
    }
    let rows = decoder.decode_rgb_rows()?;
    super::encode::encode_rows((sw, sh), (w, h), |first, out| rows.read(first, out))
}

pub(super) fn jpeg_scaled_stream(input: impl Read, tw: u32, th: u32) -> Result<Bitmap> {
    // Large scans can span thousands of default-sized reads.
    let capacity = if tw.max(th) >= 1024 { 64 * 1024 } else { 8192 };
    jpeg_scaled_reader(JpegInput(BufReader::with_capacity(capacity, input)), tw, th)
}

/// Same as [`jpeg_scaled`] for in-memory JPEG bytes (embedded covers).
pub fn jpeg_scaled_bytes(data: &[u8], tw: u32, th: u32) -> Result<Bitmap> {
    jpeg_scaled_reader(std::io::Cursor::new(data), tw, th)
}

fn jpeg_scaled_reader<R: BufRead>(reader: R, tw: u32, th: u32) -> Result<Bitmap> {
    let mut dec = crate::jpeg::Decoder::new(reader);
    dec.read_info()?;
    let info = dec
        .info()
        .ok_or_else(|| crate::anyhow::anyhow!("jpeg-decoder gave no info after read_info"))?;
    let (sw, sh) = (u32::from(info.width), u32::from(info.height));
    let (rw, rh) = clamp_request(sw, sh, tw, th);
    dec.scale(rw as u16, rh as u16)?;
    let pixels = dec.decode()?;
    let info = dec
        .info()
        .ok_or_else(|| crate::anyhow::anyhow!("jpeg-decoder gave no info after decode"))?;
    let (w, h) = (u32::from(info.width), u32::from(info.height));

    let bitmap = match info.pixel_format {
        crate::jpeg::PixelFormat::RGB24 => Bitmap::new_rgb(pixels, w, h),
        crate::jpeg::PixelFormat::L8 => {
            let mut rgb = Vec::with_capacity(pixels.len() * 3);
            for v in &pixels {
                rgb.extend_from_slice(&[*v, *v, *v]);
            }
            Bitmap::new_rgb(rgb, w, h)
        }
        crate::jpeg::PixelFormat::L16 => {
            let mut rgb = Vec::with_capacity(pixels.len() / 2 * 3);
            for p in pixels.chunks_exact(2) {
                let v = (u16::from_le_bytes([p[0], p[1]]) >> 8) as u8;
                rgb.extend_from_slice(&[v, v, v]);
            }
            Bitmap::new_rgb(rgb, w, h)
        }
        crate::jpeg::PixelFormat::CMYK32 => {
            // Adobe JPEGs store inverted CMYK: 0 = full ink, 255 = paper.
            // Standard conversion: R = C·K/255 (per channel).
            let mut rgb = Vec::with_capacity(pixels.len() / 4 * 3);
            for p in pixels.chunks_exact(4) {
                let k = p[3] as u32;
                rgb.push((p[0] as u32 * k / 255) as u8);
                rgb.push((p[1] as u32 * k / 255) as u8);
                rgb.push((p[2] as u32 * k / 255) as u8);
            }
            Bitmap::new_rgb(rgb, w, h)
        }
    };
    Ok(bitmap)
}

/// Clamp the scale() request into u16 range while keeping the aspect hint.
fn clamp_request(sw: u32, sh: u32, tw: u32, th: u32) -> (u32, u32) {
    let mut rw = tw.clamp(1, SCALE_DIM_MAX);
    let mut rh = th.clamp(1, SCALE_DIM_MAX);
    // Never request more than the source itself: scale() must not upscale.
    if rw > sw || rh > sh {
        // Match the dominant axis so the 1/1 bucket is chosen naturally.
        if sw >= sh {
            rw = rw.min(sw);
            rh = rh.min(sh.max(1));
        } else {
            rh = rh.min(sh);
            rw = rw.min(sw.max(1));
        }
    }
    (rw, rh)
}

pub(super) fn jpeg_full(bytes: Vec<u8>) -> Result<Bitmap> {
    use crate::image::codecs::jpeg::JpegDecoder;
    let decoder = JpegDecoder::<std::io::Cursor<Vec<u8>>>::from_vec(bytes)?;
    Ok(Bitmap::from_dynamic(crate::image::DynamicImage::from_decoder(decoder)?))
}

pub(super) fn png_thumbnail(spec: &super::ThumbSpec, source: super::Sniffed) -> Result<Bitmap> {
    use super::{exif::Orientation, scale};
    use crate::image::{ColorType, DynamicImage, ImageDecoder, codecs::png::PngDecoder};

    let mut decoder = PngDecoder::new(BufReader::new(std::fs::File::open(&spec.path)?))?;
    let orientation = Orientation(decoder.orientation()?.to_exif());
    let (w, h) = decoder.dimensions();
    crate::anyhow::ensure!(
        (w, h) == (source.width, source.height),
        "PNG dimensions changed"
    );
    let (tw, th) = super::stored_target_size(spec, source, orientation);
    let color = decoder.color_type();
    let bitmap = if w / tw >= 2
        && h / th >= 2
        && matches!(color, ColorType::Rgb8 | ColorType::Rgba8)
        && let Some(reader) = decoder.scanlines()
    {
        let mid = if color == ColorType::Rgb8 {
            png_rows::<3>(reader, tw, th)?
        } else {
            png_rows::<4>(reader, tw, th)?
        };
        scale::fir_resize(mid, tw, th)
    } else {
        let image = DynamicImage::from_decoder(decoder)?;
        scale::resize_to(Bitmap::from_dynamic(image), tw, th)
    };
    Ok(bitmap.apply_orientation(orientation))
}

fn png_rows<const C: usize>(
    reader: &mut crate::image_codecs::png::Reader<impl BufRead + io::Seek>,
    tw: u32,
    th: u32,
) -> Result<Bitmap> {
    let (w, h) = reader.info().size();
    let mut rows = super::still::rows::Rows::<C>::new(w, h, tw, th);
    let mut row = vec![0; w as usize * C];
    while reader.read_row(&mut row)?.is_some() {
        rows.push(&row);
    }
    Ok(rows.finish())
}

/// Full decode through the `image` crate (JPEG near-full-size, PNG, WebP,
/// GIF, BMP-less). Returns a Bitmap without intermediate DynamicImage
/// copies for the common RGB/RGBA cases.
pub fn image_full(path: &std::path::Path) -> Result<Bitmap> {
    image_full_with_orientation(path).map(|(bitmap, _)| bitmap)
}

pub(super) fn image_full_with_orientation(
    path: &std::path::Path,
) -> Result<(Bitmap, super::exif::Orientation)> {
    use crate::image::{ImageDecoder, ImageFormat};
    use super::exif::Orientation;

    let mut input = std::fs::File::open(path)?;
    let mut header = [0; 64];
    let n = input.read(&mut header)?;
    if let Some(kind) = super::still::kind(&header[..n]) {
        return Ok((super::still::decode_file(path, kind)?, Orientation::NORMAL));
    }
    let mut reader = crate::image::ImageReader::open(path)?;
    reader = reader.with_guessed_format()?;
    if reader.format() == Some(ImageFormat::Bmp) {
        return Ok((super::bmp::decode_reader(reader.into_inner())?, Orientation::NORMAL));
    }
    let reads_orientation = matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::WebP));
    reader.no_limits();
    let mut decoder = reader.into_decoder()?;
    let orientation = if reads_orientation {
        Orientation(decoder.orientation()?.to_exif())
    } else {
        Orientation::NORMAL
    };
    let image = crate::image::DynamicImage::from_decoder(decoder)?;
    Ok((Bitmap::from_dynamic(image), orientation))
}

/// Decode from in-memory bytes (embedded cover art and sidecar covers).
pub fn image_from_bytes(data: &[u8]) -> Result<Bitmap> {
    if data.len() < 12 {
        bail!("cover bytes too short");
    }
    if let Some(kind) = super::still::kind(data) {
        return super::still::decode_bytes(data, kind);
    }
    let mut reader = crate::image::ImageReader::new(std::io::Cursor::new(data));
    reader = reader.with_guessed_format()?;
    if reader.format() == Some(crate::image::ImageFormat::Bmp) {
        return super::bmp::decode_reader(reader.into_inner());
    }
    reader.no_limits();
    let img = reader.decode().map_err(crate::anyhow::Error::from)?;
    Ok(Bitmap::from_dynamic(img))
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/media/thumbnails/decode.rs"]
mod tests;
