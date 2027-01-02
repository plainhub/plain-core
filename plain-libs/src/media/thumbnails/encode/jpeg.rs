use crate::anyhow::{Result, ensure};
use std::sync::OnceLock;

#[derive(Clone, Copy, Default)]
struct Code {
    bits: u16,
    len: u8,
}

struct Profile {
    header: Vec<u8>,
    quant: [Quantizer; 2],
    codes: [[Code; 256]; 4],
}

static PROFILES: [OnceLock<Profile>; 89] = [const { OnceLock::new() }; 89];
const ZIGZAG: [usize; 64] = {
    let mut order = [0; 64];
    let mut i = 0;
    let mut diagonal = 0usize;
    while diagonal < 15 {
        let start = diagonal.saturating_sub(7);
        let end = if diagonal < 7 { diagonal } else { 7 };
        let mut step = start;
        while step <= end {
            let row = if diagonal % 2 == 0 {
                end + start - step
            } else {
                step
            };
            order[i] = row * 8 + diagonal - row;
            i += 1;
            step += 1;
        }
        diagonal += 1;
    }
    order
};
// Frozen reference DCT weights preserve half-integer rounding across platform math libraries.
const BASIS: [[f64; 8]; 8] = [
    [0.35355339059327373; 8],
    [
        0.4903926402016152,
        0.4157348061512726,
        0.27778511650980114,
        0.09754516100806417,
        -0.0975451610080641,
        -0.277785116509801,
        -0.4157348061512727,
        -0.4903926402016152,
    ],
    [
        0.46193976625564337,
        0.19134171618254492,
        -0.19134171618254486,
        -0.46193976625564337,
        -0.4619397662556434,
        -0.19134171618254517,
        0.191341716182545,
        0.46193976625564326,
    ],
    [
        0.4157348061512726,
        -0.0975451610080641,
        -0.4903926402016152,
        -0.2777851165098011,
        0.2777851165098009,
        0.4903926402016152,
        0.09754516100806439,
        -0.41573480615127256,
    ],
    [
        0.3535533905932738,
        -0.35355339059327373,
        -0.35355339059327384,
        0.3535533905932737,
        0.35355339059327384,
        -0.35355339059327334,
        -0.3535533905932736,
        0.3535533905932733,
    ],
    [
        0.27778511650980114,
        -0.4903926402016152,
        0.09754516100806415,
        0.41573480615127273,
        -0.41573480615127256,
        -0.09754516100806401,
        0.4903926402016153,
        -0.27778511650980076,
    ],
    [
        0.19134171618254492,
        -0.4619397662556434,
        0.46193976625564326,
        -0.19134171618254495,
        -0.19134171618254528,
        0.46193976625564337,
        -0.4619397662556432,
        0.19134171618254478,
    ],
    [
        0.09754516100806417,
        -0.2777851165098011,
        0.41573480615127273,
        -0.4903926402016153,
        0.4903926402016152,
        -0.4157348061512725,
        0.27778511650980076,
        -0.09754516100806429,
    ],
];

fn profile(quality: u8) -> Result<&'static Profile> {
    let slot = &PROFILES[usize::from(quality - 1)];
    if let Some(profile) = slot.get() {
        return Ok(profile);
    }
    let mut template = Vec::new();
    crate::image::codecs::jpeg::JpegEncoder::new_with_quality(&mut template, quality).encode(
        &[0, 0, 0],
        1,
        1,
        crate::image::ExtendedColorType::Rgb8,
    )?;
    let value = Profile::from_template(&template)?;
    let _ = slot.set(value);
    Ok(slot.get().unwrap())
}

impl Profile {
    fn from_template(template: &[u8]) -> Result<Self> {
        let mut header = vec![0xff, 0xd8];
        let mut divisors = [[0; 64]; 2];
        let mut codes = [[Code::default(); 256]; 4];
        let mut seen_quant = [false; 2];
        let mut seen_codes = [false; 4];
        let mut pos = 2;
        while pos + 4 <= template.len() {
            ensure!(template[pos] == 0xff, "Invalid JPEG table marker");
            let marker = template[pos + 1];
            let size = usize::from(u16::from_be_bytes([template[pos + 2], template[pos + 3]]));
            ensure!(
                size >= 2 && pos + 2 + size <= template.len(),
                "Invalid JPEG table length"
            );
            let payload = &template[pos + 4..pos + 2 + size];
            match marker {
                0xda => break,
                0xdb => {
                    let mut rest = payload;
                    while !rest.is_empty() {
                        let id = usize::from(rest[0]);
                        ensure!(
                            id < 2 && rest.len() >= 65,
                            "Unsupported JPEG quantization table"
                        );
                        divisors[id].copy_from_slice(&rest[1..65]);
                        seen_quant[id] = true;
                        rest = &rest[65..];
                    }
                }
                0xc4 => {
                    let mut rest = payload;
                    while !rest.is_empty() {
                        ensure!(rest.len() >= 17, "Invalid JPEG Huffman table");
                        let id = usize::from(rest[0] & 15);
                        let class = usize::from(rest[0] >> 4);
                        ensure!(id < 2 && class < 2, "Unsupported JPEG Huffman table");
                        let index = id * 2 + class;
                        let counts = &rest[1..17];
                        let count = counts.iter().map(|&n| usize::from(n)).sum::<usize>();
                        ensure!(rest.len() >= 17 + count, "Truncated JPEG Huffman table");
                        let mut code = 0u32;
                        let mut offset = 17;
                        for (bits, &n) in counts.iter().enumerate() {
                            for _ in 0..n {
                                ensure!(code < (1 << (bits + 1)), "Invalid JPEG Huffman code");
                                codes[index][usize::from(rest[offset])] = Code {
                                    bits: code as u16,
                                    len: (bits + 1) as u8,
                                };
                                code += 1;
                                offset += 1;
                            }
                            code <<= 1;
                        }
                        seen_codes[index] = true;
                        rest = &rest[17 + count..];
                    }
                }
                _ => {}
            }
            if marker == 0xdb || marker == 0xc4 || (0xe0..=0xef).contains(&marker) {
                header.extend_from_slice(&template[pos..pos + 2 + size]);
            }
            pos += 2 + size;
        }
        ensure!(
            seen_quant.into_iter().all(|v| v) && seen_codes.into_iter().all(|v| v),
            "Missing JPEG encoding tables"
        );
        Ok(Self {
            header,
            quant: [Quantizer::new(divisors[0])?, Quantizer::new(divisors[1])?],
            codes,
        })
    }
}

#[derive(Default)]
struct Scan {
    bytes: Vec<u8>,
    pending: u64,
    len: u8,
}

// Quantized AC blocks are sparse. Saturation to i8 preserves zero exactly,
// so SSE2 can identify sixteen nonzero positions with one mask.
#[cfg(target_arch = "x86_64")]
#[inline]
fn nonzero_ac(block: &[i16; 64]) -> impl Iterator<Item = (usize, i16)> + '_ {
    use std::arch::x86_64::*;
    let mut zeros = 0u64;
    for (index, group) in block.as_chunks::<16>().0.iter().enumerate() {
        // SAFETY: x86-64 guarantees SSE2. Each load uses eight of the
        // sixteen input coefficients and permits unaligned addresses.
        let mask = unsafe {
            let a = _mm_loadu_si128(group.as_ptr().cast());
            let b = _mm_loadu_si128(group.as_ptr().add(8).cast());
            _mm_movemask_epi8(_mm_cmpeq_epi8(_mm_packs_epi16(a, b), _mm_setzero_si128()))
        };
        zeros |= (mask as u64) << (16 * index);
    }
    let mut remaining = !zeros & !1;
    std::iter::from_fn(move || {
        if remaining == 0 {
            return None;
        }
        let i = remaining.trailing_zeros() as usize;
        remaining &= remaining - 1;
        Some((i, block[i]))
    })
}

#[cfg(not(target_arch = "x86_64"))]
fn nonzero_ac(block: &[i16; 64]) -> impl Iterator<Item = (usize, i16)> + '_ {
    block.iter().copied().enumerate().skip(1).filter(|&(_, v)| v != 0)
}

impl Scan {
    fn append(&mut self, other: &Scan) {
        // Each segment starts at bit zero. Remove local byte stuffing
        // before shifting into the previous segment's partial byte.
        if self.len == 0 {
            self.bytes.extend_from_slice(&other.bytes);
        } else {
            let mut bytes = other.bytes.iter();
            while let Some(&byte) = bytes.next() {
                self.bits(u16::from(byte), 8);
                if byte == 0xff {
                    bytes.next();
                }
            }
        }
        self.bits(other.pending as u16, other.len);
    }

    #[inline]
    fn bits(&mut self, bits: u16, len: u8) {
        self.emit(u32::from(bits), len);
    }

    #[inline]
    fn emit(&mut self, bits: u32, len: u8) {
        self.pending = (self.pending << len) | u64::from(bits);
        self.len += len;
        while self.len >= 8 {
            self.len -= 8;
            let byte = (self.pending >> self.len) as u8;
            self.bytes.push(byte);
            if byte == 0xff {
                self.bytes.push(0);
            }
        }
        self.pending &= (1 << self.len) - 1;
    }

    fn symbol(&mut self, table: &[Code; 256], symbol: u8) -> Result<()> {
        let code = table[usize::from(symbol)];
        ensure!(code.len != 0, "Missing JPEG coefficient code");
        self.bits(code.bits, code.len);
        Ok(())
    }

    // Emit the prefix and signed magnitude in one pass through byte stuffing.
    #[inline]
    fn coefficient(&mut self, code: Code, value: i16, len: u8) -> Result<()> {
        ensure!(code.len != 0, "Missing JPEG coefficient code");
        let magnitude = (i32::from(value) + i32::from(value >> 15)) as u32 & ((1 << len) - 1);
        self.emit((u32::from(code.bits) << len) | magnitude, code.len + len);
        Ok(())
    }

    fn block(
        &mut self,
        coefficients: &[i16; 64],
        component: usize,
        previous: &mut i16,
        profile: &Profile,
    ) -> Result<()> {
        let table = usize::from(component != 0);
        let difference = coefficients[0] - *previous;
        *previous = coefficients[0];
        let len = category(difference);
        self.coefficient(profile.codes[table * 2][usize::from(len)], difference, len)?;
        let mut next = 1;
        for (position, coefficient) in nonzero_ac(coefficients) {
            let mut zeros = (position - next) as u8;
            next = position + 1;
            while zeros >= 16 {
                self.symbol(&profile.codes[table * 2 + 1], 0xf0)?;
                zeros -= 16;
            }
            let len = category(coefficient);
            ensure!(len <= 10, "JPEG coefficient out of range");
            let code = profile.codes[table * 2 + 1][usize::from((zeros << 4) | len)];
            self.coefficient(code, coefficient, len)?;
        }
        if next != 64 {
            self.symbol(&profile.codes[table * 2 + 1], 0)?;
        }
        Ok(())
    }
}

fn category(value: i16) -> u8 {
    (u16::BITS - value.unsigned_abs().leading_zeros()) as u8
}

// Lee's DCT-II decomposition: the odd outputs are adjacent sums of the half-size transform.
fn dct4(x: [f64; 4]) -> [f64; 4] {
    let a = x[0] + x[3];
    let b = x[1] + x[2];
    let c = (x[0] - x[3]) * 0.541196100146197;
    let d = (x[1] - x[2]) * 1.3065629648763766;
    let high = (c - d) * std::f64::consts::FRAC_1_SQRT_2;
    [
        a + b,
        c + d + high,
        (a - b) * std::f64::consts::FRAC_1_SQRT_2,
        high,
    ]
}

fn dct8(x: [f64; 8]) -> [f64; 8] {
    const SECANTS: [f64; 4] = [
        0.5097955791041592,
        0.6013448869350453,
        0.8999762231364156,
        2.5629154477415064,
    ];
    let even = dct4(std::array::from_fn(|j| x[j] + x[7 - j]));
    let odd = dct4(std::array::from_fn(|j| (x[j] - x[7 - j]) * SECANTS[j]));
    [
        even[0],
        odd[0] + odd[1],
        even[1],
        odd[1] + odd[2],
        even[2],
        odd[2] + odd[3],
        even[3],
        odd[3],
    ]
}

#[derive(Clone, Copy)]
struct Quantizer {
    divisors: [u8; 64],
    multipliers: [f64; 64],
}

impl Quantizer {
    fn new(divisors: [u8; 64]) -> Result<Self> {
        ensure!(!divisors.contains(&0), "Invalid JPEG quantization divisor");
        let zigzag = &ZIGZAG;
        let multipliers = std::array::from_fn(|i| {
            let pos = zigzag[i];
            let scale = match (pos % 8 == 0, pos / 8 == 0) {
                (true, true) => 0.125,
                (false, false) => 0.25,
                _ => 0.25 * std::f64::consts::FRAC_1_SQRT_2,
            };
            scale / f64::from(divisors[i])
        });
        Ok(Self {
            divisors,
            multipliers,
        })
    }
}

fn transform(block: &[f64; 64], quant: &Quantizer) -> [i16; 64] {
    let rows: [[f64; 8]; 8] =
        std::array::from_fn(|y| dct8(std::array::from_fn(|x| block[y * 8 + x] - 128.0)));
    let columns: [[f64; 8]; 8] = std::array::from_fn(|x| dct8(std::array::from_fn(|y| rows[y][x])));
    let zigzag = &ZIGZAG;
    std::array::from_fn(|i| {
        let pos = zigzag[i];
        let (x, y) = (pos % 8, pos / 8);
        let value = columns[x][y] * quant.multipliers[i];
        // At this exponent f64 has unit spacing. The low bits hold the
        // nearest signed integer for our bounded 8-bit DCT coefficients.
        const BIAS: f64 = (3u64 << 51) as f64;
        let biased = value + BIAS;
        // Retain the reference rounding at half-integers; reassociation changes the last few bits.
        if (value - (biased - BIAS)).abs() >= 0.5 - 1e-10 {
            let basis = &BASIS;
            let exact: f64 = (0..8)
                .map(|row| {
                    let horizontal: f64 = (0..8)
                        .map(|col| (block[row * 8 + col] - 128.0) * basis[x][col])
                        .sum();
                    horizontal * basis[y][row]
                })
                .sum();
            (exact / f64::from(quant.divisors[i])).round() as i16
        } else {
            biased.to_bits() as i16
        }
    })
}

// Pack three independent integer numerators in 18, 23 and 23 bits.
// Bias each negative chroma term so the sums never borrow or carry across
// lanes. The largest sums are 255500 and 8000000, respectively.
const RGB_TERMS: [[u64; 256]; 3] = {
    let mut terms = [[0; 256]; 3];
    let mut i = 0;
    while i < 256 {
        let v = i as u64;
        let inv = 255 - v;
        terms[0][i] = 299 * v + 500 + ((5273 * inv + 31250) << 18) + ((15625 * v) << 41);
        terms[1][i] = 587 * v + ((10352 * inv) << 18) + ((13084 * inv) << 41);
        terms[2][i] = 114 * v + ((15625 * v) << 18) + ((2541 * inv + 31250) << 41);
        i += 1;
    }
    terms
};

#[inline]
fn ycbcr(pixel: &[u8]) -> [u16; 3] {
    let sums = RGB_TERMS[0][pixel[0] as usize]
        + RGB_TERMS[1][pixel[1] as usize]
        + RGB_TERMS[2][pixel[2] as usize];
    let y = sums as u32 & 0x3ffff;
    let cb = (sums >> 18) as u32 & 0x7fffff;
    let cr = (sums >> 41) as u32;
    if y.is_multiple_of(1000) || cb.is_multiple_of(31250) || cr.is_multiple_of(31250) {
        return rounded_tie(pixel);
    }
    [(y / 1000) as u16, (cb / 31250) as u16, (cr / 31250) as u16]
}

#[cold]
fn rounded_tie(pixel: &[u8]) -> [u16; 3] {
    let r = f64::from(pixel[0]);
    let g = f64::from(pixel[1]);
    let b = f64::from(pixel[2]);
    [
        0.299 * r + 0.587 * g + 0.114 * b,
        128.0 - 0.168736 * r - 0.331264 * g + 0.5 * b,
        128.0 + 0.5 * r - 0.418688 * g - 0.081312 * b,
    ]
    .map(|v| ((v + 0.5) as u16).min(255))
}

fn sampling_blocks(rgb: &[u8], w: usize, h: usize, left: usize, top: usize) -> [[f64; 64]; 6] {
    let mut blocks = [[0.0; 64]; 6];
    for y in 0..8 {
        for x in 0..8 {
            let mut cb_sum = 0;
            let mut cr_sum = 0;
            for dy in 0..2 {
                let row = (top + 2 * y + dy).min(h - 1) * w;
                for dx in 0..2 {
                    let offset = 3 * (row + (left + 2 * x + dx).min(w - 1));
                    let [luma, cb, cr] = ycbcr(&rgb[offset..offset + 3]);
                    let block = (y / 4) * 2 + x / 4;
                    let index = ((2 * y + dy) % 8) * 8 + (2 * x + dx) % 8;
                    blocks[block][index] = f64::from(luma);
                    cb_sum += cb;
                    cr_sum += cr;
                }
            }
            blocks[4][8 * y + x] = f64::from((cb_sum + 2) / 4);
            blocks[5][8 * y + x] = f64::from((cr_sum + 2) / 4);
        }
    }
    blocks
}

const COMPONENTS: [usize; 6] = [0, 0, 0, 0, 1, 2];
type Mcu = [[i16; 64]; 6];

fn quantize(rgb: &[u8], w: usize, h: usize, index: usize, profile: &Profile) -> Mcu {
    let columns = w.div_ceil(16);
    let blocks = sampling_blocks(rgb, w, h, index % columns * 16, index / columns * 16);
    std::array::from_fn(|i| transform(&blocks[i], &profile.quant[usize::from(COMPONENTS[i] != 0)]))
}

fn write_mcu(out: &mut Scan, mcu: &Mcu, previous: &mut [i16; 3], profile: &Profile) -> Result<()> {
    for (block, component) in mcu.iter().zip(COMPONENTS) {
        out.block(block, component, &mut previous[component], profile)?;
    }
    Ok(())
}

fn encode_scan(
    scan: &mut Scan,
    rgb: &[u8],
    w: usize,
    h: usize,
    profile: &Profile,
    parallel: bool,
) -> Result<()> {
    let count = w.div_ceil(16) * h.div_ceil(16);
    use crate::image_resize::threading;
    let encode_range =
        |out: &mut Scan, range: std::ops::Range<usize>, mut previous: [i16; 3]| -> Result<()> {
            for index in range {
                let mcu = quantize(rgb, w, h, index, profile);
                write_mcu(out, &mcu, &mut previous, profile)?;
            }
            Ok(())
        };
    let parts = threading::batch_parts();
    if !parallel || parts == 1 {
        return encode_range(scan, 0..count, [0; 3]);
    }
    // Only three DC predictors cross segment boundaries. Recompute one
    // preceding MCU per segment to keep quantization and coding independent.
    // Bound scratch storage even when encoding a very large image.
    // Most 1024-short-edge previews fit into one group of worker segments.
    // A 2048 x 1024 image has 8192 MCUs. Keep larger encodes bounded.
    const BATCH: usize = 8192;
    let mut segments: Vec<_> = (0..parts)
        .map(|_| (Scan::default(), Ok(())))
        .collect();
    for start in (0..count).step_by(BATCH) {
        let end = count.min(start + BATCH);
        let n = parts.min(end - start);
        let segments = &mut segments[..n];
        threading::for_each_part(segments.iter_mut().enumerate(), |(i, (out, result))| {
            out.bytes.clear();
            out.pending = 0;
            out.len = 0;
            let begin = start + (end - start) * i / n;
            let next = start + (end - start) * (i + 1) / n;
            let previous = if begin == 0 {
                [0; 3]
            } else {
                let mcu = quantize(rgb, w, h, begin - 1, profile);
                [mcu[3][0], mcu[4][0], mcu[5][0]]
            };
            *result = encode_range(out, begin..next, previous);
        });
        for (out, result) in segments {
            std::mem::replace(result, Ok(()))?;
            scan.append(out);
        }
    }
    Ok(())
}

pub(super) fn encode(rgb: &[u8], width: u16, height: u16, quality: u8) -> Result<Vec<u8>> {
    let (w, h) = (usize::from(width), usize::from(height));
    ensure!(rgb.len() == w * h * 3, "Invalid JPEG pixel buffer length");
    write_image(width, height, quality, |scan, profile| {
        encode_scan(scan, rgb, w, h, profile, w * h >= 512 * 1024)
    })
}

pub(in crate::media::thumbnails) fn encode_rows(
    source: (u32, u32),
    target: (u32, u32),
    read: impl Fn(usize, &mut [u8]) + Sync,
) -> Result<Vec<u8>> {
    let (width, height) = target;
    let w = width as usize;
    write_image(width as u16, height as u16, 85, |scan, profile| {
        let segments = crate::image_resize::map_rgb_bands(source, target, read, |rgb, h| -> Result<_> {
            // Only the first MCU needs a predictor from the preceding strip.
            // Encode the rest immediately, without waiting for other workers.
            let first = quantize(rgb, w, h, 0, profile);
            let mut dc = [first[3][0], first[4][0], first[5][0]];
            let mut tail = Scan::default();
            for index in 1..w.div_ceil(16) * h.div_ceil(16) {
                let mcu = quantize(rgb, w, h, index, profile);
                write_mcu(&mut tail, &mcu, &mut dc, profile)?;
            }
            Ok((first, tail, dc))
        });
        let mut previous = [0; 3];
        for segment in segments {
            let (first, tail, last) = segment?;
            write_mcu(scan, &first, &mut previous, profile)?;
            scan.append(&tail);
            previous = last;
        }
        Ok(())
    }).map(|bytes| bytes.into_boxed_slice().into_vec())
}

fn write_image(
    width: u16, height: u16, quality: u8,
    build: impl FnOnce(&mut Scan, &Profile) -> Result<()>,
) -> Result<Vec<u8>> {
    let profile = profile(quality)?;
    let mut scan = Scan {
        bytes: profile.header.clone(),
        pending: 0,
        len: 0,
    };
    scan.bytes.extend_from_slice(&[0xff, 0xc0, 0, 17, 8]);
    scan.bytes.extend_from_slice(&height.to_be_bytes());
    scan.bytes.extend_from_slice(&width.to_be_bytes());
    scan.bytes
        .extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    scan.bytes
        .extend_from_slice(&[0xff, 0xda, 0, 12, 3, 1, 0, 2, 0x11, 3, 0x11, 0, 63, 0]);
    build(&mut scan, profile)?;
    if scan.len != 0 {
        scan.bits((1 << (8 - scan.len)) - 1, 8 - scan.len);
    }
    scan.bytes.extend_from_slice(&[0xff, 0xd9]);
    Ok(scan.bytes)
}

#[cfg(test)]
#[path = "../../../../../tests/plain-libs/unit/media/thumbnails/encode/jpeg.rs"]
mod tests;
