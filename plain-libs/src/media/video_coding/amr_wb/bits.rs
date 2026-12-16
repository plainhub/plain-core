// Adapted from amr-wb 0.4.4 for decoding (see SOURCE.json).
pub(crate) struct Bits<'a> {
    bits: &'a [i16],
    pos: usize,
}
impl<'a> Bits<'a> {
    pub(crate) fn new(bits: &'a [i16]) -> Self {
        Self { bits, pos: 0 }
    }
    #[inline]
    pub(crate) fn parm(&mut self, n: usize) -> i16 {
        let mut v: i16 = 0;
        for &b in &self.bits[self.pos..self.pos + n] {
            v = (v << 1) | (b != 0) as i16;
        }
        self.pos += n;
        v
    }
    #[inline]
    pub(crate) fn bit(&mut self) -> i16 {
        self.parm(1)
    }
}
