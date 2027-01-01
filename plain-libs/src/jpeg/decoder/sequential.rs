mod parallel;
use super::{
    Component, Decoder, Error, FrameInfo, HuffmanDecoder, HuffmanTable, Marker, Result, ScanInfo,
    decode_block, write_block,
};
use std::io::{BufRead, Read};

struct Channel<'a> {
    component: &'a Component,
    quant: &'a [u16; 64],
    dc: &'a HuffmanTable,
    ac: &'a HuffmanTable,
    row_bytes: usize,
    tail: Option<(crate::jpeg::huffman::Tail, u8)>,
}

fn decode_rows(
    input: &mut impl BufRead,
    channels: &[Channel<'_>],
    planes: &mut [&mut [u8]],
    width: usize,
    rows: usize,
) -> Result<Option<Marker>> {
    let mut decoder = HuffmanDecoder::new();
    let mut previous = [0; super::MAX_COMPONENTS];
    let mut eob = 0;
    for row in 0..rows {
        for col in 0..width {
            for ((channel, predictor), plane) in
                channels.iter().zip(&mut previous).zip(planes.iter_mut())
            {
                let c = channel.component;
                let nx = usize::from(c.horizontal_sampling_factor);
                let ny = usize::from(c.vertical_sampling_factor);
                for y in row * ny..(row + 1) * ny {
                    for x in col * nx..(col + 1) * nx {
                        let mut block = [0; 64];
                        decode_block(
                            input,
                            &mut block,
                            &mut decoder,
                            Some(channel.dc),
                            Some(channel.ac),
                            0..64,
                            0,
                            &mut eob,
                            predictor,
                            channel.tail.as_ref().map(|(table, last)| (table, *last)),
                        )?;
                        write_block(c, channel.quant, &block, x, y, plane);
                    }
                }
            }
        }
    }
    decoder.take_marker(input)
}

// Keep entropy bytes intact, including byte-stuffed FFs and the terminator.
fn read_interval(input: &mut impl BufRead, bytes: &mut Vec<u8>, limit: usize) -> Result<Marker> {
    let mut input = input.take(limit as u64);
    loop {
        // Copy a buffer at a time. Stuffed FF 00 pairs are data, so
        // don't split a multi-megabyte scan into thousands of tiny copies.
        let buf = input.fill_buf()?;
        if buf.is_empty() {
            return Err(Error::Format("missing JPEG row marker".into()));
        }
        let mut pos = 0;
        while pos + 8 < buf.len() {
            let word = u64::from_le_bytes(buf[pos..pos + 8].try_into().unwrap());
            let mask = (!word).wrapping_sub(0x0101_0101_0101_0101) & word & 0x8080_8080_8080_8080;
            if mask == 0 {
                pos += 8;
            } else {
                pos += mask.trailing_zeros() as usize / 8;
                if buf[pos + 1] != 0 {
                    break;
                }
                pos += 2;
            }
        }
        while pos < buf.len() && buf[pos] != 0xff {
            pos += 1;
        }
        let found = pos < buf.len();
        let n = pos + usize::from(found);
        bytes.extend_from_slice(&buf[..n]);
        input.consume(n);
        if !found {
            continue;
        }
        let mut code = super::read_u8(&mut input)?;
        bytes.push(code);
        if code == 0 {
            continue;
        }
        while code == 0xff {
            code = super::read_u8(&mut input)?;
            bytes.push(code);
        }
        return Marker::from_u8(code)
            .ok_or_else(|| Error::Format("invalid JPEG row marker".into()));
    }
}

impl<R: BufRead> Decoder<R> {
    pub(super) fn sequential_rows(
        &mut self,
        frame: &FrameInfo,
        scan: &ScanInfo,
        planes: &mut [Vec<u8>],
    ) -> Result<Option<Marker>> {
        let channels: Vec<_> = scan
            .component_indices
            .iter()
            .enumerate()
            .map(|(i, &plane)| {
                let c = &frame.components[plane];
                let ac = self.ac_huffman_tables[scan.ac_table_indices[i]].as_ref().unwrap();
                // Restart rows share one lookup per channel for the entire scan.
                let tail = if self.restart_interval != 0 && matches!(c.dct_scale, 2 | 4)
                    && usize::from(c.block_size.width) * usize::from(c.block_size.height) >= 4096
                {
                    Some((crate::jpeg::huffman::Tail::new(ac), if c.dct_scale == 2 { 4 } else { 24 }))
                } else {
                    None
                };
                Channel {
                    component: c,
                    quant: self.quantization_tables[c.quantization_table_index]
                        .as_ref()
                        .unwrap(),
                    dc: self.dc_huffman_tables[scan.dc_table_indices[i]]
                        .as_ref()
                        .unwrap(),
                    ac,
                    tail,
                    row_bytes: usize::from(c.block_size.width)
                        * c.dct_scale
                        * c.dct_scale
                        * usize::from(c.vertical_sampling_factor),
                }
            })
            .collect();
        let width = usize::from(frame.mcu_size.width);
        let height = usize::from(frame.mcu_size.height);
        let mut remaining: Vec<_> = planes.iter_mut().map(Vec::as_mut_slice).collect();
        let mut marker = if self.restart_interval == 0 {
            parallel::scan(&mut self.reader, &channels, &mut remaining, width, height)?
        } else {
            let mut bytes = Vec::new();
            let mut first = 0;
            let mut last = None;
            // Even a fully stuffed 16-bit code and 15-bit amplitude per coefficient
            // fit within 512 bytes per block.
            let limit = channels
                .iter()
                .map(|ch| {
                    usize::from(ch.component.block_size.width)
                        * usize::from(ch.component.vertical_sampling_factor)
                        * 512
                })
                .sum::<usize>()
                + 1024;
            let mut jobs = Vec::new();
            while first < height {
                bytes.clear();
                while first < height && jobs.len() < 96 && bytes.len() < 2 * 1024 * 1024 {
                    let start = bytes.len();
                    let end = read_interval(&mut self.reader, &mut bytes, limit)?;
                    if first + 1 < height && end != Marker::RST((first % 8) as u8) {
                        return Err(Error::Format("unexpected JPEG restart marker".into()));
                    }
                    let mut row: [&mut [u8]; super::MAX_COMPONENTS] =
                        std::array::from_fn(|_| &mut [][..]);
                    for ((dst, plane), channel) in row.iter_mut().zip(&mut remaining).zip(&channels)
                    {
                        let (head, tail) = std::mem::take(plane).split_at_mut(channel.row_bytes);
                        *plane = tail;
                        *dst = head;
                    }
                    jobs.push((start..bytes.len(), row, end, Ok(())));
                    last = Some(end);
                    first += 1;
                }
                let chunk = jobs
                    .len()
                    .div_ceil(crate::image_resize::threading::batch_parts());
                crate::image_resize::threading::for_each_part(jobs.chunks_mut(chunk), |part| {
                    for (range, row, end, result) in part {
                        *result = decode_rows(&mut &bytes[range.clone()], &channels, row, width, 1)
                            .and_then(|marker| {
                                if marker == Some(*end) {
                                    Ok(())
                                } else {
                                    Err(Error::Format("incorrect JPEG restart interval".into()))
                                }
                            });
                    }
                });
                for (_, _, _, result) in jobs.drain(..) {
                    result?;
                }
            }
            last
        };
        while let Some(Marker::RST(_)) = marker {
            marker = self.read_marker().ok();
        }
        Ok(marker)
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/jpeg/decoder/sequential.rs"]
mod tests;
