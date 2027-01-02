use crate::jpeg::error::{Error, Result};
use crate::jpeg::marker::Marker;
use crate::jpeg::parser::ScanInfo;
use crate::jpeg::read_u8;
use core::iter;
use std::borrow::ToOwned;
use std::io::BufRead;
use std::vec;
use std::vec::Vec;
// Cover common DC and AC symbols plus their amplitude in one lookup.
const LUT_BITS: u8 = 11;
#[derive(Debug)]
pub struct HuffmanDecoder {
    bits: u64,
    num_bits: u8,
    marker: Option<Marker>,
}
// Step includes the nonzero coefficient. EOB advances beyond the block.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(super) struct Amplitude {
    pub bits: u8,
    pub step: u8,
    pub value: i16,
}

impl HuffmanDecoder {
    pub fn new() -> HuffmanDecoder {
        HuffmanDecoder {
            bits: 0,
            num_bits: 0,
            marker: None,
        }
    }
    #[inline]
    pub fn decode<R: BufRead>(&mut self, reader: &mut R, table: &HuffmanTable) -> Result<u8> {
        if self.num_bits < 16 {
            self.read_bits(reader)?;
        }
        let (value, size) = table.lut[self.peek_bits(LUT_BITS) as usize];
        if size > 0 {
            self.consume_bits(size);
            Ok(value)
        } else {
            let bits = self.peek_bits(16);
            for i in LUT_BITS..16 {
                let code = (bits >> (15 - i)) as i32;
                if code <= table.maxcode[i as usize] {
                    self.consume_bits(i + 1);
                    let index = (code + table.delta[i as usize]) as usize;
                    return Ok(table.values[index]);
                }
            }
            Err(Error::Format("failed to decode huffman code".to_owned()))
        }
    }
    #[inline]
    pub(super) fn decode_amplitude<R: BufRead>(
        &mut self,
        reader: &mut R,
        table: &HuffmanTable,
    ) -> Result<Amplitude> {
        if self.num_bits < LUT_BITS {
            self.read_bits(reader)?;
        }
        let symbol = table.amplitudes[self.peek_bits(LUT_BITS) as usize];
        self.consume_bits(symbol.bits);
        Ok(symbol)
    }
    #[inline]
    pub fn get_bits<R: BufRead>(&mut self, reader: &mut R, count: u8) -> Result<u16> {
        if self.num_bits < count {
            self.read_bits(reader)?;
        }
        let bits = self.peek_bits(count);
        self.consume_bits(count);
        Ok(bits)
    }
    #[inline]
    pub fn receive_extend<R: BufRead>(&mut self, reader: &mut R, count: u8) -> Result<i16> {
        let value = self.get_bits(reader, count)?;
        Ok(extend(value, count))
    }
    // Locate the next bit in the original entropy stream, undoing
    // read-ahead. Each stuffed FF occupies two bytes in the source.
    pub(super) fn offset(&self, raw: &[u8], input: &[u8]) -> Option<usize> {
        if self.marker.is_some() {
            return None;
        }
        let mut i = raw.len() - input.len();
        for _ in 0..self.num_bits.div_ceil(8) {
            i = i.checked_sub(1)?;
            if raw[i] == 0 && i > 0 && raw[i - 1] == 255 {
                i -= 1
            }
        }
        Some(i * 8 + usize::from((8 - self.num_bits % 8) % 8))
    }
    pub fn reset(&mut self) {
        self.bits = 0;
        self.num_bits = 0;
    }
    pub fn take_marker<R: BufRead>(&mut self, reader: &mut R) -> Result<Option<Marker>> {
        self.read_bytes(reader).map(|_| self.marker.take())
    }
    #[inline]
    fn peek_bits(&mut self, count: u8) -> u16 {
        debug_assert!(count <= 16);
        debug_assert!(self.num_bits >= count);
        ((self.bits >> (64 - count)) & ((1 << count) - 1)) as u16
    }
    #[inline]
    fn consume_bits(&mut self, count: u8) {
        debug_assert!(self.num_bits >= count);
        self.bits <<= count as usize;
        self.num_bits -= count;
    }
    #[inline]
    fn read_bits<R: BufRead>(&mut self, reader: &mut R) -> Result<()> {
        // Fast path for ordinary entropy bytes. Leave stuffed FFs and restart
        // markers to the byte reader, including markers split across buffers.
        if self.num_bits <= 16 && self.marker.is_none() {
            let bytes = reader.fill_buf()?;
            if let Some(word) = bytes.first_chunk::<8>() {
                let word = u64::from_be_bytes(*word);
                let inverted = !word;
                if inverted.wrapping_sub(0x0101_0101_0101_0101) & word & 0x8080_8080_8080_8080 == 0
                {
                    self.bits |= (word >> 16) << (16 - self.num_bits);
                    self.num_bits += 48;
                    reader.consume(6);
                    return Ok(());
                }
            }
        }
        self.read_bytes(reader)
    }

    #[inline(never)]
    fn read_bytes<R: BufRead>(&mut self, reader: &mut R) -> Result<()> {
        while self.num_bits <= 56 {
            let byte = match self.marker {
                Some(_) => 0,
                None => read_u8(reader)?,
            };
            if byte == 0xFF {
                let mut next_byte = read_u8(reader)?;
                if next_byte != 0x00 {
                    while next_byte == 0xFF {
                        next_byte = read_u8(reader)?;
                    }
                    match next_byte {
                        0x00 => {
                            return Err(Error::Format(
                                "FF 00 found where marker was expected".to_owned(),
                            ));
                        }
                        _ => self.marker = Some(Marker::from_u8(next_byte).unwrap()),
                    }
                    continue;
                }
            }
            self.bits |= (byte as u64) << (56 - self.num_bits);
            self.num_bits += 8;
        }
        Ok(())
    }
}
fn extend(value: u16, count: u8) -> i16 {
    let vt = 1 << (count as u16 - 1);
    if value < vt {
        value as i16 + (-1 << count as i16) + 1
    } else {
        value as i16
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HuffmanTableClass {
    DC,
    AC,
}
pub struct HuffmanTable {
    values: Vec<u8>,
    delta: [i32; 16],
    maxcode: [i32; 16],
    lut: [(u8, u8); 1 << LUT_BITS],
    amplitudes: Box<[Amplitude; 1 << LUT_BITS]>,
}
impl HuffmanTable {
    pub fn new(bits: &[u8; 16], values: &[u8], class: HuffmanTableClass) -> Result<HuffmanTable> {
        let (huffcode, huffsize) = derive_huffman_codes(bits)?;
        let mut delta = [0i32; 16];
        let mut maxcode = [-1i32; 16];
        let mut j = 0;
        for i in 0..16 {
            if bits[i] != 0 {
                delta[i] = j as i32 - huffcode[j] as i32;
                j += bits[i] as usize;
                maxcode[i] = huffcode[j - 1] as i32;
            }
        }
        let mut lut = [(0u8, 0u8); 1 << LUT_BITS];
        for (i, &size) in huffsize
            .iter()
            .enumerate()
            .filter(|&(_, &size)| size <= LUT_BITS)
        {
            let bits_remaining = LUT_BITS - size;
            let start = (huffcode[i] << bits_remaining) as usize;
            let val = (values[i], size);
            for b in &mut lut[start..][..1 << bits_remaining] {
                *b = val;
            }
        }
        let mut amplitudes = Box::new([Amplitude::default(); 1 << LUT_BITS]);
        for (i, &(value, size)) in lut.iter().enumerate() {
            if class == HuffmanTableClass::DC && value > 11 {
                continue;
            }
            let run_length = value >> 4;
            let magnitude_category = value & 0x0f;
            if value == 0 && size != 0 {
                // EOB and a zero DC difference have no amplitude.
                amplitudes[i] = Amplitude {
                    bits: size,
                    step: 64,
                    value: 0,
                };
            } else if magnitude_category > 0 && size + magnitude_category <= LUT_BITS {
                let raw = (((i << size) & ((1 << LUT_BITS) - 1)) >> (LUT_BITS - magnitude_category))
                    as u16;
                let amplitude = extend(raw, magnitude_category);
                amplitudes[i] = Amplitude {
                    bits: size + magnitude_category,
                    step: run_length + 1,
                    value: amplitude,
                };
            }
        }
        Ok(HuffmanTable {
            values: values.to_vec(),
            delta,
            maxcode,
            lut,
            amplitudes,
        })
    }
}
fn derive_huffman_codes(bits: &[u8; 16]) -> Result<(Vec<u16>, Vec<u8>)> {
    let huffsize = bits
        .iter()
        .enumerate()
        .fold(Vec::new(), |mut acc, (i, &value)| {
            acc.extend(iter::repeat((i + 1) as u8).take(value as usize));
            acc
        });
    let mut huffcode = vec![0u16; huffsize.len()];
    let mut code_size = huffsize[0];
    let mut code = 0u32;
    for (i, &size) in huffsize.iter().enumerate() {
        while code_size < size {
            code <<= 1;
            code_size += 1;
        }
        if code >= (1u32 << size) {
            return Err(Error::Format("bad huffman code length".to_owned()));
        }
        huffcode[i] = code as u16;
        code += 1;
    }
    Ok((huffcode, huffsize))
}
pub fn fill_default_mjpeg_tables(
    scan: &ScanInfo,
    dc_huffman_tables: &mut [Option<HuffmanTable>],
    ac_huffman_tables: &mut [Option<HuffmanTable>],
) {
    if dc_huffman_tables[0].is_none() && scan.dc_table_indices.iter().any(|&i| i == 0) {
        dc_huffman_tables[0] = Some(
            HuffmanTable::new(
                &[
                    0x00, 0x01, 0x05, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00,
                    0x00, 0x00, 0x00,
                ],
                &[
                    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B,
                ],
                HuffmanTableClass::DC,
            )
            .unwrap(),
        );
    }
    if dc_huffman_tables[1].is_none() && scan.dc_table_indices.iter().any(|&i| i == 1) {
        dc_huffman_tables[1] = Some(
            HuffmanTable::new(
                &[
                    0x00, 0x03, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x00, 0x00,
                    0x00, 0x00, 0x00,
                ],
                &[
                    0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B,
                ],
                HuffmanTableClass::DC,
            )
            .unwrap(),
        );
    }
    if ac_huffman_tables[0].is_none() && scan.ac_table_indices.iter().any(|&i| i == 0) {
        ac_huffman_tables[0] = Some(
            HuffmanTable::new(
                &[
                    0x00, 0x02, 0x01, 0x03, 0x03, 0x02, 0x04, 0x03, 0x05, 0x05, 0x04, 0x04, 0x00,
                    0x00, 0x01, 0x7D,
                ],
                crate::image_codecs::jpeg::LUMA_AC_VALUES,
                HuffmanTableClass::AC,
            )
            .unwrap(),
        );
    }
    if ac_huffman_tables[1].is_none() && scan.ac_table_indices.iter().any(|&i| i == 1) {
        ac_huffman_tables[1] = Some(
            HuffmanTable::new(
                &[
                    0x00, 0x02, 0x01, 0x02, 0x04, 0x04, 0x03, 0x04, 0x07, 0x05, 0x04, 0x04, 0x00,
                    0x01, 0x02, 0x77,
                ],
                crate::image_codecs::jpeg::CHROMA_AC_VALUES,
                HuffmanTableClass::AC,
            )
            .unwrap(),
        );
    }
}

// A scaled sequential scan needs only the top-left square of each block.
// After the last contributing zigzag index, advance over whole AC symbols
// without constructing discarded amplitudes. The second table pairs short AC codes for the retained frequencies.
const PREFIX: u8 = 13;
pub(super) struct Tail {
    skips: Box<[(u8, u8)]>,
    pairs: Box<[[Amplitude; 2]]>,
}

impl Tail {
    pub(super) fn new(ac: &HuffmanTable) -> Self {
        let mut entries = Vec::with_capacity(1 << PREFIX);
        for i in 0..(1usize << PREFIX) {
            let mut bits = 0u8;
            let mut step = 0u8;
            while bits < PREFIX {
                let idx = ((i << bits) & ((1 << PREFIX) - 1)) >> (PREFIX - LUT_BITS);
                let (code, len) = ac.lut[idx];
                if len == 0 || len + bits > PREFIX {
                    break;
                }
                let size = code & 15;
                // Bit 6 flags EOB. The lower bits count coefficients before it.
                if code == 0 {
                    bits += len;
                    step += 64;
                    break;
                }
                if size == 0 && code != 240 {
                    break;
                }
                // Limit the whole group to one guaranteed bit reservoir window.
                if bits + len + size > 16 || step + (code >> 4) + 1 >= 63 {
                    break;
                }
                bits += len + size;
                step += (code >> 4) + 1;
            }
            entries.push((bits, step));
        }
        // A lookup may only consume complete symbols within its prefix.
        // Never look beyond an EOB, even if more bits are available.
        let pairs = ac.amplitudes.iter().enumerate().map(|(i, &first)| {
            let mut second = Amplitude::default();
            if first.bits != 0 && first.step != 64 {
                let next = ac.amplitudes[(i << first.bits) & ((1 << LUT_BITS) - 1)];
                if first.bits + next.bits <= LUT_BITS {
                    second = next;
                }
            }
            // When only one coefficient fits, the second store rewrites
            // that coefficient with the same value and advances zero bits.
            if second.bits == 0 {
                second.value = first.value;
            }
            [first, second]
        }).collect();
        Self { skips: entries.into_boxed_slice(), pairs }
    }
}

impl HuffmanDecoder {
    #[inline(always)]
    pub(super) fn ac_pair(&mut self, reader: &mut impl BufRead, table: &Tail) -> Result<[Amplitude; 2]> {
        if self.num_bits < LUT_BITS {
            self.read_bits(reader)?;
        }
        let pair = table.pairs[self.peek_bits(LUT_BITS) as usize];
        self.consume_bits(pair[0].bits + pair[1].bits);
        Ok(pair)
    }

    #[inline(always)]
    pub(super) fn skip_tail(
        &mut self,
        reader: &mut impl BufRead,
        tail: &Tail,
        mut index: u8,
    ) -> Result<u8> {
        while index < 64 {
            if self.num_bits < 16 {
                self.read_bits(reader)?;
            }
            let (bits, step) = tail.skips[self.peek_bits(PREFIX) as usize];
            // Never cross the block boundary by consuming an extra symbol.
            if bits == 0 || index + (step & 63) > 63 {
                break;
            }
            self.consume_bits(bits);
            index += step;
        }
        Ok(index)
    }
}

#[cfg(test)]
#[path = "../../../tests/plain-libs/unit/jpeg/huffman.rs"]
mod tests;
