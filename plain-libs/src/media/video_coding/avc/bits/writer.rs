// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
#[derive(Debug, Clone, Default)]
pub struct BitWriter {
    bytes: Vec<u8>,
    current_byte: u8,
    bits_in_current: u8,
}
impl BitWriter {
    #[must_use]
    pub fn with_capacity(cap: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(cap),
            current_byte: 0,
            bits_in_current: 0,
        }
    }
    pub fn write_bit(&mut self, bit: bool) {
        self.current_byte = (self.current_byte << 1) | u8::from(bit);
        self.bits_in_current += 1;
        if self.bits_in_current == 8 {
            self.bytes.push(self.current_byte);
            self.current_byte = 0;
            self.bits_in_current = 0;
        }
    }
    pub fn write_bits(&mut self, value: u32, n: u8) {
        if n == 0 {
            return;
        }
        let mut rem = n.min(32);
        while rem > 0 {
            let space = 8 - self.bits_in_current;
            let take = rem.min(space);
            let shift = rem - take;
            let mask = if take == 8 {
                0xFFu32
            } else {
                (1u32 << take) - 1
            };
            let chunk = ((value >> shift) & mask) as u8;
            if take == 8 {
                self.bytes.push(chunk);
            } else {
                self.current_byte = (self.current_byte << take) | chunk;
                self.bits_in_current += take;
                if self.bits_in_current == 8 {
                    self.bytes.push(self.current_byte);
                    self.current_byte = 0;
                    self.bits_in_current = 0;
                }
            }
            rem -= take;
        }
    }
    pub fn write_ue(&mut self, value: u32) {
        let code = u64::from(value) + 1;
        let bits = 64 - code.leading_zeros() as u8;
        let leading_zeros = bits - 1;
        if leading_zeros > 0 {
            self.write_bits(0, leading_zeros);
        }
        self.write_bits(code as u32, bits);
    }
    pub fn write_se(&mut self, value: i32) {
        let code_num = if value > 0 {
            (value as u32).saturating_mul(2).saturating_sub(1)
        } else {
            value.unsigned_abs().saturating_mul(2)
        };
        self.write_ue(code_num);
    }
    pub fn write_rbsp_trailing_bits(&mut self) {
        self.write_bit(true);
        if self.bits_in_current != 0 {
            let pad = 8 - self.bits_in_current;
            self.write_bits(0, pad);
        }
    }
    pub fn align_to_byte_ones(&mut self) {
        while self.bits_in_current != 0 {
            self.write_bit(true);
        }
    }
    pub fn write_bytes(&mut self, data: &[u8]) {
        if self.bits_in_current != 0 {
            let pad = 8 - self.bits_in_current;
            self.write_bits(0, pad);
        }
        self.bytes.extend_from_slice(data);
    }
    #[must_use]
    pub fn into_bytes(mut self) -> Vec<u8> {
        if self.bits_in_current != 0 {
            let pad = 8 - self.bits_in_current;
            self.write_bits(0, pad);
        }
        self.bytes
    }
}
