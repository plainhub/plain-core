// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BitReaderError {
    EndOfStream,
    TooManyBits,
}
#[derive(Debug, Clone)]
pub struct BitReader<'a> {
    data: &'a [u8],
    bit_pos: usize,
}
impl<'a> BitReader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, bit_pos: 0 }
    }
    pub fn data(&self) -> &'a [u8] {
        self.data
    }
    pub fn len_bits(&self) -> usize {
        self.data.len() * 8
    }
    pub fn remaining_bits(&self) -> usize {
        self.len_bits().saturating_sub(self.bit_pos)
    }
    pub fn bit_position(&self) -> usize {
        self.bit_pos
    }
    pub fn is_byte_aligned(&self) -> bool {
        self.bit_pos.is_multiple_of(8)
    }
    pub fn skip_bits(&mut self, n: usize) -> Result<(), BitReaderError> {
        if self.remaining_bits() < n {
            return Err(BitReaderError::EndOfStream);
        }
        self.bit_pos += n;
        Ok(())
    }
    pub fn align_to_byte(&mut self) {
        let rem = self.bit_pos % 8;
        if rem != 0 {
            self.bit_pos += 8 - rem;
        }
    }
    pub fn read_bits(&mut self, n: usize) -> Result<u32, BitReaderError> {
        if n == 0 {
            return Ok(0);
        }
        if n > 32 {
            return Err(BitReaderError::TooManyBits);
        }
        if self.remaining_bits() < n {
            return Err(BitReaderError::EndOfStream);
        }
        let value = self.window(n);
        self.bit_pos += n;
        Ok(value)
    }
    #[inline]
    fn window(&self, n: usize) -> u32 {
        let byte = self.bit_pos >> 3;
        let offset = self.bit_pos & 7;
        let word = match self.data.get(byte..byte + 8) {
            Some(chunk) => u64::from_be_bytes(chunk.try_into().expect("eight bytes")),
            None => {
                let mut buf = [0u8; 8];
                let tail = &self.data[byte..];
                buf[..tail.len()].copy_from_slice(tail);
                u64::from_be_bytes(buf)
            }
        };
        ((word << offset) >> (64 - n)) as u32
    }
    #[inline]
    pub fn read_bool(&mut self) -> Result<bool, BitReaderError> {
        let Some(&byte) = self.data.get(self.bit_pos >> 3) else {
            return Err(BitReaderError::EndOfStream);
        };
        let bit = (byte >> (7 - (self.bit_pos & 7))) & 1;
        self.bit_pos += 1;
        Ok(bit == 1)
    }
    #[inline]
    pub fn next_bits(&self, n: usize) -> Result<u32, BitReaderError> {
        if n == 0 {
            return Ok(0);
        }
        if n > 32 {
            return Err(BitReaderError::TooManyBits);
        }
        if self.remaining_bits() < n {
            return Err(BitReaderError::EndOfStream);
        }
        Ok(self.window(n))
    }
}
#[derive(Debug, Clone)]
pub struct BackwardBitReader<'a> {
    data: &'a [u8],
    cur: usize,
    start: usize,
}
impl<'a> BackwardBitReader<'a> {
    pub fn new(data: &'a [u8], start_bit: usize, end_bit: usize) -> Self {
        debug_assert!(start_bit <= end_bit);
        debug_assert!(end_bit <= data.len() * 8);
        Self {
            data,
            cur: end_bit,
            start: start_bit,
        }
    }
    pub fn remaining_bits(&self) -> usize {
        self.cur.saturating_sub(self.start)
    }
    pub fn bit_position(&self) -> usize {
        self.cur
    }
    pub fn read_bit_reverse(&mut self) -> Result<u8, BitReaderError> {
        if self.cur <= self.start {
            return Err(BitReaderError::EndOfStream);
        }
        self.cur -= 1;
        let byte = self.data[self.cur / 8];
        Ok((byte >> (7 - (self.cur % 8))) & 1)
    }
    pub fn read_bits_value(&mut self, n: usize) -> Result<u32, BitReaderError> {
        if n == 0 {
            return Ok(0);
        }
        if n > 32 {
            return Err(BitReaderError::TooManyBits);
        }
        if self.remaining_bits() < n {
            return Err(BitReaderError::EndOfStream);
        }
        let mut rev: u32 = 0;
        for _ in 0..n {
            let bit = self.read_bit_reverse()?;
            rev = (rev << 1) | u32::from(bit);
        }
        let mut value: u32 = 0;
        for i in 0..n {
            value |= ((rev >> i) & 1) << (n - 1 - i);
        }
        Ok(value)
    }
}
