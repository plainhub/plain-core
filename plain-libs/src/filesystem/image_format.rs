use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const PHOTO_EXTENSIONS: [&str; 13] = [
    "jpg", "jpeg", "png", "bmp", "webp", "heic", "heif", "apng", "avif", "gif", "tiff", "tif",
    "svg",
];

pub fn is_animated_image_or_svg(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if !PHOTO_EXTENSIONS.contains(&ext.as_str()) {
        return false;
    }
    if ext == "svg" {
        return true;
    }
    if ext == "jpg" || ext == "jpeg" {
        return false;
    }

    let mut header = [0u8; 256];
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    if ext == "png" || ext == "apng" {
        return is_animated_png(&mut file);
    }
    let n = std::io::Read::read(&mut file, &mut header).unwrap_or(0);
    let header = &header[..n];

    if n >= 6 && matches!(&header[..6], b"GIF87a" | b"GIF89a") {
        // Keep the original on malformed or unusually large inputs. Reuse the
        // bytes already read and bound the scan independently of file size.
        let input = header.chain(file).take(64 * 1024 * 1024);
        return !single_frame_gif(std::io::BufReader::new(input)).unwrap_or(false);
    }

    let b0 = header.first().copied();
    let b1 = header.get(1).copied();
    if b0 == Some(0xFF) && b1 == Some(0xD8) || b0 == Some(0x89) && b1 == Some(b'P') {
        return false;
    }

    if n >= 12 && &header[..4] == b"RIFF" && &header[8..12] == b"WEBP" {
        return crate::utils::image_dimensions::webp_header(header)
            .is_ok_and(|header| header.animated);
    }

    if n >= 12 && &header[4..8] == b"ftyp" {
        return is_animated_isobmff(&mut file);
    }

    header.windows(4).any(|w| w == b"<svg")
}

// GIF87a and GIF89a can both have multiple images. Walk block lengths
// without expanding any LZW data. A comma inside a palette, extension or
// compressed sub-block is not an image descriptor.
fn single_frame_gif(mut input: impl Read) -> std::io::Result<bool> {
    let mut scratch = [0u8; 768];
    let palette = |flags: u8| {
        if flags & 0x80 == 0 {
            0
        } else {
            6usize << (flags & 7)
        }
    };
    input.read_exact(&mut scratch[..13])?;
    let global = palette(scratch[10]);
    input.read_exact(&mut scratch[..global])?;
    let mut seen = false;
    loop {
        input.read_exact(&mut scratch[..1])?;
        match scratch[0] {
            0x3b => return Ok(seen),
            0x2c if !seen => {
                seen = true;
                input.read_exact(&mut scratch[..9])?;
                let local = palette(scratch[8]);
                input.read_exact(&mut scratch[..local])?;
                input.read_exact(&mut scratch[..1])?; // LZW minimum code size
            }
            0x21 => {
                input.read_exact(&mut scratch[..1])?;
                if scratch[0] == 0x01 {
                    // Plain text is a separate graphic rendering block.
                    return Ok(false);
                }
            }
            _ => return Ok(false),
        }
        loop {
            input.read_exact(&mut scratch[..1])?;
            let length = usize::from(scratch[0]);
            if length == 0 {
                break;
            }
            input.read_exact(&mut scratch[..length])?;
        }
    }
}

fn is_animated_isobmff(file: &mut (impl Read + Seek)) -> bool {
    if file.seek(SeekFrom::Start(0)).is_err() {
        return false;
    }
    let mut header = [0; 8];
    if file.read_exact(&mut header).is_err() || &header[4..] != b"ftyp" {
        return false;
    }
    let size = u32::from_be_bytes(header[..4].try_into().unwrap());
    let (size, header_size) = if size == 1 {
        let mut extended = [0; 8];
        if file.read_exact(&mut extended).is_err() {
            return false;
        }
        (u64::from_be_bytes(extended), 16)
    } else {
        (u64::from(size), 8)
    };
    let sequence = |brand: &[u8]| matches!(brand, b"avis" | b"msf1" | b"hevc" | b"hevx");
    let mut brand = [0; 4];
    if file.read_exact(&mut brand).is_err() {
        return false;
    }
    if sequence(&brand) {
        return true;
    }
    let size = if size == 0 {
        let Ok(size) = file.seek(SeekFrom::End(0)) else {
            return false;
        };
        size
    } else {
        size
    };
    let Some(mut remaining) = size.checked_sub(header_size + 8) else {
        return false;
    };
    if remaining % 4 != 0 || file.seek(SeekFrom::Start(header_size + 8)).is_err() {
        return false;
    }
    let mut brands = [0; 512];
    while remaining != 0 {
        let length = remaining.min(brands.len() as u64) as usize;
        if file.read_exact(&mut brands[..length]).is_err() {
            return false;
        }
        if brands[..length].chunks_exact(4).any(sequence) {
            return true;
        }
        remaining -= length as u64;
    }
    false
}

fn is_animated_png(file: &mut (impl Read + Seek)) -> bool {
    let mut signature = [0; 8];
    if file.read_exact(&mut signature).is_err() || signature != *b"\x89PNG\r\n\x1a\n" {
        return false;
    }
    let mut chunk = [0; 8];
    while file.read_exact(&mut chunk).is_ok() {
        let length = u32::from_be_bytes(chunk[..4].try_into().unwrap());
        match &chunk[4..] {
            b"IDAT" | b"IEND" => return false,
            b"acTL" => {
                let mut animation = [0; 8];
                return length == 8
                    && file.read_exact(&mut animation).is_ok()
                    && u32::from_be_bytes(animation[..4].try_into().unwrap()) > 0;
            }
            _ => {
                if file.seek(SeekFrom::Current(i64::from(length) + 4)).is_err() {
                    return false;
                }
            }
        }
    }
    false
}

#[cfg(test)]
#[path = "../../../tests/plain-libs/unit/filesystem/image_format.rs"]
mod tests;
