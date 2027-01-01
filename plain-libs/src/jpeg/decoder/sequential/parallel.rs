//! Split a large sequential scan at verified MCU boundaries. Prefixes only
//! predict boundaries. Each prediction must agree with the exact end of
//! the preceding segment, starting at bit zero. DC differences are relative
//! to the start of a segment until the prefix sums have been applied.
use super::super::{Marker, Result};
use super::{Channel, HuffmanDecoder, decode_block, decode_rows, read_interval};
use crate::jpeg::huffman::Tail;
use std::io::{BufRead, Read};
use std::sync::Mutex;

// Bound extra scratch space across concurrent previews. When busy or
// outside these limits the usual streaming decoder still works.
static SCRATCH: Mutex<()> = Mutex::new(());
const MAX_INPUT: usize = 16 << 20;

pub(super) fn scan(
    input: &mut impl BufRead,
    channels: &[Channel<'_>],
    planes: &mut [&mut [u8]],
    width: usize,
    height: usize,
) -> Result<Option<Marker>> {
    let scale = channels[0].component.dct_scale;
    let samples = channels
        .iter()
        .map(|ch| ch.row_bytes * height)
        .sum::<usize>();
    if channels.len() != 3
        || !(1 << 20..=10 << 20).contains(&samples)
        || !matches!(scale, 2 | 4)
        || channels.iter().any(|ch| ch.component.dct_scale != scale)
        || threading::batch_parts() == 1
    {
        return decode_rows(input, channels, planes, width, height);
    }
    let Ok(_guard) = SCRATCH.try_lock() else {
        return decode_rows(input, channels, planes, width, height);
    };
    let mut raw = Vec::with_capacity(MAX_INPUT);
    // Leave room for look-ahead without consuming any bytes after the marker.
    if let Ok(end) = read_interval(input, &mut raw, MAX_INPUT - 16)
        && raw.len() > 256 * 1024
        && raw[raw.len() - 3] != 255
    {
        let len = raw.len() - 2;
        let code = raw[len + 1];
        raw[len..].fill(0);
        raw.resize(len + 16, 0);
        let verified = match scale {
            2 => decode::<4>(&raw, len, channels, planes, width, height),
            _ => decode::<16>(&raw, len, channels, planes, width, height),
        };
        if verified.is_some() {
            #[cfg(test)]
            tests::VERIFIED.set(tests::VERIFIED.get() + 1);
            return Ok(Some(end));
        }
        raw.truncate(len + 2);
        raw[len] = 255;
        raw[len + 1] = code;
    }
    decode_rows(
        &mut raw.as_slice().chain(input),
        channels,
        planes,
        width,
        height,
    )
}

use crate::image_resize::threading;

struct Segment<const N: usize> {
    start: usize,
    end: usize,
    blocks: Vec<[i16; N]>,
    dc: [i16; 3],
}

#[inline(always)]
fn mcu<const N: usize>(
    input: &mut &[u8],
    decoder: &mut HuffmanDecoder,
    channels: &[Channel<'_>],
    tables: &[Tail],
    dc: &mut [i16; 3],
    out: &mut Vec<[i16; N]>,
) -> Option<()> {
    for ((ch, predictor), table) in channels.iter().zip(dc).zip(tables) {
        let c = ch.component;
        for _ in 0..c.horizontal_sampling_factor * c.vertical_sampling_factor {
            let mut block = [0; 64];
            let mut eob = 0;
            decode_block(
                input,
                &mut block,
                decoder,
                Some(ch.dc),
                Some(ch.ac),
                0..64,
                0,
                &mut eob,
                predictor,
                // Zigzag positions of (1,1) and (3,3), respectively.
                Some((table, if N == 4 { 4 } else { 24 })),
            )
            .ok()?;
            if eob != 0 {
                return None;
            }
            // Reduced IDCT only reads the top left square.
            let side = if N == 4 { 2 } else { 4 };
            out.push(std::array::from_fn(|i| block[i / side * 8 + i % side]));
        }
    }
    Some(())
}

fn segment<const N: usize>(
    raw: &[u8],
    begin: usize,
    end: usize,
    channels: &[Channel<'_>],
    tables: &[Tail],
    limit: usize,
) -> Option<Segment<N>> {
    let mut input = &raw[begin.saturating_sub(8192)..];
    let mut decoder = HuffmanDecoder::new();
    let mut dc = [0; 3];
    let mut blocks = Vec::with_capacity(limit);
    // A probe begins mid-code, so early invalid symbols are expected.
    while raw.len() - input.len() < begin || decoder.offset(raw, input)? < begin * 8 {
        if mcu(
            &mut input,
            &mut decoder,
            channels,
            tables,
            &mut dc,
            &mut blocks,
        )
        .is_none()
        {
            decoder = HuffmanDecoder::new();
        }
        blocks.clear();
    }
    let boundary = |decoder: &HuffmanDecoder, input: &[u8], at: usize| -> Option<bool> {
        let bytes = raw.len() - input.len();
        if bytes < at {
            return Some(false);
        }
        if bytes > at + 16 {
            return Some(true);
        }
        Some(decoder.offset(raw, input)? >= at * 8)
    };
    let start = decoder.offset(raw, input)?;
    dc = [0; 3];
    while !boundary(&decoder, input, end)? {
        if blocks.len() >= limit {
            return None;
        }
        mcu(
            &mut input,
            &mut decoder,
            channels,
            tables,
            &mut dc,
            &mut blocks,
        )?;
    }
    Some(Segment {
        start,
        end: decoder.offset(raw, input)?,
        blocks,
        dc,
    })
}

fn decode<const N: usize>(
    raw: &[u8],
    len: usize,
    channels: &[Channel<'_>],
    planes: &mut [&mut [u8]],
    width: usize,
    height: usize,
) -> Option<()> {
    let parts = threading::batch_parts();
    let per_mcu = channels
        .iter()
        .map(|ch| {
            usize::from(
                ch.component.horizontal_sampling_factor * ch.component.vertical_sampling_factor,
            )
        })
        .sum::<usize>();
    let total = per_mcu * width * height;
    // Allow uneven compression across the image. Two i16 copies of the
    // scaled sample count cap coefficient storage at about 40 MiB.
    let limit = total.div_ceil(parts) * 2;
    let tables: Vec<_> = channels.iter().map(|ch| Tail::new(ch.ac)).collect();
    let mut work: Vec<_> = (0..parts).map(|_| None).collect();
    threading::for_each_scan_part(work.iter_mut().enumerate(), |(i, slot)| {
        *slot = segment::<N>(
            raw,
            len * i / parts,
            if i + 1 == parts {
                len - 1
            } else {
                len * (i + 1) / parts
            },
            channels,
            &tables,
            limit,
        );
    });
    let mut segments = work.into_iter().collect::<Option<Vec<_>>>()?;
    #[cfg(test)]
    if tests::BREAK_JOIN.get() {
        segments[1].start ^= 1;
    }
    let mut expected = 0;
    let mut count = 0;
    let mut dc = [0i16; 3];
    for seg in &mut segments {
        if seg.start != expected {
            return None;
        }
        expected = seg.end;
        count += seg.blocks.len();
        for (sum, delta) in dc.iter_mut().zip(&mut seg.dc) {
            let next = sum.wrapping_add(*delta);
            *delta = *sum;
            *sum = next;
        }
    }
    // No output has been touched yet. Accept only a complete scan with
    // at most the seven JPEG byte-alignment bits left over.
    if count != total || expected > len * 8 || len * 8 - expected > 7 {
        return None;
    }
    let band = height.div_ceil(parts);
    let mut jobs: Vec<_> = (0..height)
        .step_by(band)
        .map(|y| (y, [&mut [][..], &mut [][..], &mut [][..]]))
        .collect();
    for (i, (plane, ch)) in planes.iter_mut().zip(channels).enumerate() {
        for ((_, rows), slice) in jobs.iter_mut().zip(plane.chunks_mut(band * ch.row_bytes)) {
            rows[i] = slice;
        }
    }
    threading::for_each_part(jobs.into_iter(), |(first, mut rows)| {
        let mut offset = first * width * per_mcu;
        let mut pieces = segments.iter();
        let mut piece = pieces.next().unwrap();
        for row in 0..band.min(height - first) {
            for col in 0..width {
                while offset >= piece.blocks.len() {
                    offset -= piece.blocks.len();
                    piece = pieces.next().unwrap();
                }
                for (i, (ch, plane)) in channels.iter().zip(&mut rows).enumerate() {
                    let c = ch.component;
                    let nx = usize::from(c.horizontal_sampling_factor);
                    let ny = usize::from(c.vertical_sampling_factor);
                    for y in row * ny..(row + 1) * ny {
                        for x in col * nx..(col + 1) * nx {
                            // Keep the compact coefficient stride through IDCT.
                            // Quantization tables always retain their 8x8 layout.
                            let mut block = piece.blocks[offset];
                            block[0] = block[0].wrapping_add(piece.dc[i]);
                            let side = if N == 4 { 2 } else { 4 };
                            let stride = usize::from(c.block_size.width) * side;
                            let output = &mut plane[(y * stride + x) * side..];
                            if N == 4 {
                                crate::jpeg::idct::dequantize_and_idct_block_2x2::<2>(
                                    &block, ch.quant, stride, output,
                                );
                            } else {
                                crate::jpeg::idct::dequantize_and_idct_block_4x4::<4>(
                                    &block, ch.quant, stride, output,
                                );
                            }
                            offset += 1;
                        }
                    }
                }
            }
        }
    });
    Some(())
}

#[cfg(test)]
#[path = "../../../../../tests/plain-libs/unit/jpeg/decoder/sequential/parallel.rs"]
mod tests;
