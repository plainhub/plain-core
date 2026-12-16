// Adapted from h264r-encoder 0.2.0 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::avc::bits::BitWriter;
use crate::media::video_coding::avc::tables::cabac::{
    CabacCtx, NUM_CABAC_CONTEXTS, RANGE_TAB_LPS, TRANS_IDX_LPS, TRANS_IDX_MPS, init_cabac_contexts,
};
#[derive(Debug, Clone)]
pub struct CabacEncoder {
    low: u32,
    range: u32,
    bits_outstanding: u32,
    first_bit_flag: bool,
    writer: BitWriter,
    pub ctx: [CabacCtx; NUM_CABAC_CONTEXTS],
}
impl CabacEncoder {
    #[must_use]
    pub fn new(slice_type: u8, cabac_init_idc: u8, slice_qp: u8) -> Self {
        Self {
            low: 0,
            range: 510,
            bits_outstanding: 0,
            first_bit_flag: true,
            writer: BitWriter::with_capacity(1024),
            ctx: init_cabac_contexts(slice_type, cabac_init_idc, slice_qp),
        }
    }
    pub fn encode_decision(&mut self, ctx_idx: usize, bin_val: u8) {
        let entry = &mut self.ctx[ctx_idx];
        let q_range = ((self.range >> 6) & 3) as usize;
        let range_lps = u32::from(RANGE_TAB_LPS[usize::from(entry.state)][q_range]);
        self.range -= range_lps;
        if bin_val != entry.mps {
            self.low += self.range;
            self.range = range_lps;
            if entry.state == 0 {
                entry.mps = 1 - entry.mps;
            }
            entry.state = TRANS_IDX_LPS[usize::from(entry.state)];
        } else {
            entry.state = TRANS_IDX_MPS[usize::from(entry.state)];
        }
        self.renormalize();
    }
    pub fn encode_bypass(&mut self, bin_val: u8) {
        self.low <<= 1;
        if bin_val != 0 {
            self.low += self.range;
        }
        if self.low >= 1024 {
            self.put_bit(1);
            self.low -= 1024;
        } else if self.low < 512 {
            self.put_bit(0);
        } else {
            self.low -= 512;
            self.bits_outstanding += 1;
        }
    }
    pub fn encode_terminate(&mut self, bin_val: u8) {
        self.range -= 2;
        if bin_val != 0 {
            self.low += self.range;
            self.range = 2;
            self.renormalize();
            self.flush();
        } else {
            self.renormalize();
        }
    }
    pub fn encode_tu(&mut self, val: u32, c_max: u32, mut ctx_for_bin: impl FnMut(u32) -> usize) {
        let v = val.min(c_max);
        for bin_idx in 0..v {
            self.encode_decision(ctx_for_bin(bin_idx), 1);
        }
        if v < c_max {
            self.encode_decision(ctx_for_bin(v), 0);
        }
    }
    fn encode_eg_bypass(&mut self, mut suf: u32, mut k: u32) {
        while suf >= (1u32 << k) {
            self.encode_bypass(1);
            suf -= 1u32 << k;
            k += 1;
        }
        self.encode_bypass(0);
        for shift in (0..k).rev() {
            self.encode_bypass(((suf >> shift) & 1) as u8);
        }
    }
    pub fn encode_ueg0(&mut self, val: i32, ctx_base: usize, ctx_inc0: usize) {
        let mag = val.unsigned_abs();
        let prefix = mag.min(9);
        self.encode_tu(prefix, 9, |bin| {
            ctx_base
                + match bin {
                    0 => ctx_inc0,
                    1 => 3,
                    2 => 4,
                    3 => 5,
                    _ => 6,
                }
        });
        if mag == 0 {
            return;
        }
        if mag >= 9 {
            self.encode_eg_bypass(mag - 9, 3);
        }
        self.encode_bypass(u8::from(val < 0));
    }
    pub fn encode_ueg3(&mut self, val: u32, ctx_bin0: usize, ctx_bin_gt0: usize) {
        let prefix = val.min(14);
        self.encode_tu(
            prefix,
            14,
            |bin| if bin == 0 { ctx_bin0 } else { ctx_bin_gt0 },
        );
        if val >= 14 {
            self.encode_eg_bypass(val - 14, 0);
        }
    }
    pub fn encode_fl(&mut self, val: u32, bits: u8, ctx_idx: usize) {
        for i in 0..bits.min(31) {
            self.encode_decision(ctx_idx, ((val >> i) & 1) as u8);
        }
    }
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.writer.into_bytes()
    }
    fn renormalize(&mut self) {
        while self.range < 256 {
            if self.low < 256 {
                self.put_bit(0);
            } else if self.low >= 512 {
                self.low -= 512;
                self.put_bit(1);
            } else {
                self.low -= 256;
                self.bits_outstanding += 1;
            }
            self.range <<= 1;
            self.low <<= 1;
        }
    }
    fn put_bit(&mut self, b: u8) {
        if self.first_bit_flag {
            self.first_bit_flag = false;
        } else {
            self.writer.write_bit(b != 0);
        }
        while self.bits_outstanding > 0 {
            self.writer.write_bit(b == 0);
            self.bits_outstanding -= 1;
        }
    }
    fn flush(&mut self) {
        self.put_bit(((self.low >> 9) & 1) as u8);
        self.writer.write_bit(((self.low >> 8) & 1) != 0);
        self.writer.write_rbsp_trailing_bits();
    }
}
