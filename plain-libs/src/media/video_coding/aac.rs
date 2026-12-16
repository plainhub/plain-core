use super::avc::bits::BitWriter;
use std::f64::consts::PI;

pub(super) const SAMPLES: usize = 1024;
const WINDOW: usize = 2 * SAMPLES;

pub(super) struct Aac {
    previous: [i16; SAMPLES],
    bands: u32,
}

impl Aac {
    pub fn new(wide: bool) -> Self {
        Self {
            previous: [0; SAMPLES],
            bands: if wide { 43 } else { 40 },
        }
    }

    pub fn encode(&mut self, pcm: &[i16; SAMPLES]) -> Vec<u8> {
        let spectrum = mdct(&self.previous, pcm);
        self.previous.copy_from_slice(pcm);
        let peak = spectrum.iter().copied().map(f64::abs).fold(0.0, f64::max);
        let mut gain = 100 + (4.0 * (peak / 165000.0).log2()).ceil().max(0.0) as u32;
        loop {
            let scale = 2f64.powf((100.0 - gain as f64) / 4.0);
            let mut bits = BitWriter::with_capacity(768);
            bits.write_bits(0, 7);
            bits.write_bits(gain, 8);
            bits.write_bits(self.bands, 10);
            bits.write_bit(false);
            bits.write_bits(11, 4);
            bits.write_bits(31, 5);
            bits.write_bits(self.bands - 31, 5);
            for _ in 0..self.bands {
                bits.write_bit(false);
            }
            bits.write_bits(0, 3);
            for pair in spectrum.chunks_exact(2) {
                let quantize = |x: f64| ((x.abs() * scale).powf(0.75) + 0.4054) as u32;
                let a = quantize(pair[0]);
                let b = quantize(pair[1]);
                let (length, code) = HCOD11[(a.min(16) * 17 + b.min(16)) as usize];
                bits.write_bits(code.into(), length);
                if a != 0 {
                    bits.write_bit(pair[0] < 0.0);
                }
                if b != 0 {
                    bits.write_bit(pair[1] < 0.0);
                }
                for value in [a, b] {
                    if value >= 16 {
                        let n = value.ilog2() as u8;
                        bits.write_bits((1 << (n - 4)) - 1, n - 4);
                        bits.write_bit(false);
                        bits.write_bits(value, n);
                    }
                }
            }
            bits.write_bits(7, 3);
            let bytes = bits.into_bytes();
            if bytes.len() <= 768 {
                return bytes;
            }
            gain += 2;
        }
    }
}

// A sine window and half-bin phase shift turn the MDCT into a 2048-point FFT.
fn mdct(previous: &[i16; SAMPLES], current: &[i16; SAMPLES]) -> [f64; SAMPLES] {
    let mut data = vec![(0., 0.); WINDOW];
    let step = PI / WINDOW as f64;
    for (i, &sample) in previous.iter().chain(current).enumerate() {
        let phase = i as f64 * step;
        let amplitude = f64::from(sample) * (phase + step * 0.5).sin();
        let (sin, cos) = phase.sin_cos();
        data[i.reverse_bits() >> (usize::BITS - WINDOW.ilog2())] =
            (amplitude * cos, amplitude * sin);
    }
    for stage in 1..=WINDOW.ilog2() {
        let size = 1usize << stage;
        for i in 0..size / 2 {
            let (sin, cos) = (2. * PI * i as f64 / size as f64).sin_cos();
            for group in data.chunks_exact_mut(size) {
                let (a, b) = group[i];
                let (x, y) = group[i + size / 2];
                let (u, v) = (x * cos - y * sin, x * sin + y * cos);
                group[i] = (a + u, b + v);
                group[i + size / 2] = (a - u, b - v);
            }
        }
    }
    std::array::from_fn(|i| {
        let (sin, cos) = ((i as f64 + 0.5) * (SAMPLES + 1) as f64 * step).sin_cos();
        data[i].0 * cos - data[i].1 * sin
    })
}

// AAC spectral codebook 11 from oxideav-aac 0.2.0 (see SOURCE.json).
const HCOD11: [(u8, u16); 289] = [
    (4, 0x0000),
    (5, 0x0006),
    (6, 0x0019),
    (7, 0x003d),
    (8, 0x009c),
    (8, 0x00c6),
    (9, 0x01a7),
    (10, 0x0390),
    (10, 0x03c2),
    (10, 0x03df),
    (11, 0x07e6),
    (11, 0x07f3),
    (12, 0x0ffb),
    (11, 0x07ec),
    (12, 0x0ffa),
    (12, 0x0ffe),
    (10, 0x038e),
    (5, 0x0005),
    (4, 0x0001),
    (5, 0x0008),
    (6, 0x0014),
    (7, 0x0037),
    (7, 0x0042),
    (8, 0x0092),
    (8, 0x00af),
    (9, 0x0191),
    (9, 0x01a5),
    (9, 0x01b5),
    (10, 0x039e),
    (10, 0x03c0),
    (10, 0x03a2),
    (10, 0x03cd),
    (11, 0x07d6),
    (8, 0x00ae),
    (6, 0x0017),
    (5, 0x0007),
    (5, 0x0009),
    (6, 0x0018),
    (7, 0x0039),
    (7, 0x0040),
    (8, 0x008e),
    (8, 0x00a3),
    (8, 0x00b8),
    (9, 0x0199),
    (9, 0x01ac),
    (9, 0x01c1),
    (10, 0x03b1),
    (10, 0x0396),
    (10, 0x03be),
    (10, 0x03ca),
    (8, 0x009d),
    (7, 0x003c),
    (6, 0x0015),
    (6, 0x0016),
    (6, 0x001a),
    (7, 0x003b),
    (7, 0x0044),
    (8, 0x0091),
    (8, 0x00a5),
    (8, 0x00be),
    (9, 0x0196),
    (9, 0x01ae),
    (9, 0x01b9),
    (10, 0x03a1),
    (10, 0x0391),
    (10, 0x03a5),
    (10, 0x03d5),
    (8, 0x0094),
    (8, 0x009a),
    (7, 0x0036),
    (7, 0x0038),
    (7, 0x003a),
    (7, 0x0041),
    (8, 0x008c),
    (8, 0x009b),
    (8, 0x00b0),
    (8, 0x00c3),
    (9, 0x019e),
    (9, 0x01ab),
    (9, 0x01bc),
    (10, 0x039f),
    (10, 0x038f),
    (10, 0x03a9),
    (10, 0x03cf),
    (8, 0x0093),
    (8, 0x00bf),
    (7, 0x003e),
    (7, 0x003f),
    (7, 0x0043),
    (7, 0x0045),
    (8, 0x009e),
    (8, 0x00a7),
    (8, 0x00b9),
    (9, 0x0194),
    (9, 0x01a2),
    (9, 0x01ba),
    (9, 0x01c3),
    (10, 0x03a6),
    (10, 0x03a7),
    (10, 0x03bb),
    (10, 0x03d4),
    (8, 0x009f),
    (9, 0x01a0),
    (8, 0x008f),
    (8, 0x008d),
    (8, 0x0090),
    (8, 0x0098),
    (8, 0x00a6),
    (8, 0x00b6),
    (8, 0x00c4),
    (9, 0x019f),
    (9, 0x01af),
    (9, 0x01bf),
    (10, 0x0399),
    (10, 0x03bf),
    (10, 0x03b4),
    (10, 0x03c9),
    (10, 0x03e7),
    (8, 0x00a8),
    (9, 0x01b6),
    (8, 0x00ab),
    (8, 0x00a4),
    (8, 0x00aa),
    (8, 0x00b2),
    (8, 0x00c2),
    (8, 0x00c5),
    (9, 0x0198),
    (9, 0x01a4),
    (9, 0x01b8),
    (10, 0x038c),
    (10, 0x03a4),
    (10, 0x03c4),
    (10, 0x03c6),
    (10, 0x03dd),
    (10, 0x03e8),
    (8, 0x00ad),
    (10, 0x03af),
    (9, 0x0192),
    (8, 0x00bd),
    (8, 0x00bc),
    (9, 0x018e),
    (9, 0x0197),
    (9, 0x019a),
    (9, 0x01a3),
    (9, 0x01b1),
    (10, 0x038d),
    (10, 0x0398),
    (10, 0x03b7),
    (10, 0x03d3),
    (10, 0x03d1),
    (10, 0x03db),
    (11, 0x07dd),
    (8, 0x00b4),
    (10, 0x03de),
    (9, 0x01a9),
    (9, 0x019b),
    (9, 0x019c),
    (9, 0x01a1),
    (9, 0x01aa),
    (9, 0x01ad),
    (9, 0x01b3),
    (10, 0x038b),
    (10, 0x03b2),
    (10, 0x03b8),
    (10, 0x03ce),
    (10, 0x03e1),
    (10, 0x03e0),
    (11, 0x07d2),
    (11, 0x07e5),
    (8, 0x00b7),
    (11, 0x07e3),
    (9, 0x01bb),
    (9, 0x01a8),
    (9, 0x01a6),
    (9, 0x01b0),
    (9, 0x01b2),
    (9, 0x01b7),
    (10, 0x039b),
    (10, 0x039a),
    (10, 0x03ba),
    (10, 0x03b5),
    (10, 0x03d6),
    (11, 0x07d7),
    (10, 0x03e4),
    (11, 0x07d8),
    (11, 0x07ea),
    (8, 0x00ba),
    (11, 0x07e8),
    (10, 0x03a0),
    (9, 0x01bd),
    (9, 0x01b4),
    (10, 0x038a),
    (9, 0x01c4),
    (10, 0x0392),
    (10, 0x03aa),
    (10, 0x03b0),
    (10, 0x03bc),
    (10, 0x03d7),
    (11, 0x07d4),
    (11, 0x07dc),
    (11, 0x07db),
    (11, 0x07d5),
    (11, 0x07f0),
    (8, 0x00c1),
    (11, 0x07fb),
    (10, 0x03c8),
    (10, 0x03a3),
    (10, 0x0395),
    (10, 0x039d),
    (10, 0x03ac),
    (10, 0x03ae),
    (10, 0x03c5),
    (10, 0x03d8),
    (10, 0x03e2),
    (10, 0x03e6),
    (11, 0x07e4),
    (11, 0x07e7),
    (11, 0x07e0),
    (11, 0x07e9),
    (11, 0x07f7),
    (9, 0x0190),
    (11, 0x07f2),
    (10, 0x0393),
    (9, 0x01be),
    (9, 0x01c0),
    (10, 0x0394),
    (10, 0x0397),
    (10, 0x03ad),
    (10, 0x03c3),
    (10, 0x03c1),
    (10, 0x03d2),
    (11, 0x07da),
    (11, 0x07d9),
    (11, 0x07df),
    (11, 0x07eb),
    (11, 0x07f4),
    (11, 0x07fa),
    (9, 0x0195),
    (11, 0x07f8),
    (10, 0x03bd),
    (10, 0x039c),
    (10, 0x03ab),
    (10, 0x03a8),
    (10, 0x03b3),
    (10, 0x03b9),
    (10, 0x03d0),
    (10, 0x03e3),
    (10, 0x03e5),
    (11, 0x07e2),
    (11, 0x07de),
    (11, 0x07ed),
    (11, 0x07f1),
    (11, 0x07f9),
    (11, 0x07fc),
    (9, 0x0193),
    (12, 0x0ffd),
    (10, 0x03dc),
    (10, 0x03b6),
    (10, 0x03c7),
    (10, 0x03cc),
    (10, 0x03cb),
    (10, 0x03d9),
    (10, 0x03da),
    (11, 0x07d3),
    (11, 0x07e1),
    (11, 0x07ee),
    (11, 0x07ef),
    (11, 0x07f5),
    (11, 0x07f6),
    (12, 0x0ffc),
    (12, 0x0fff),
    (9, 0x019d),
    (9, 0x01c2),
    (8, 0x00b5),
    (8, 0x00a1),
    (8, 0x0096),
    (8, 0x0097),
    (8, 0x0095),
    (8, 0x0099),
    (8, 0x00a0),
    (8, 0x00a2),
    (8, 0x00ac),
    (8, 0x00a9),
    (8, 0x00b1),
    (8, 0x00b3),
    (8, 0x00bb),
    (8, 0x00c0),
    (9, 0x018f),
    (5, 0x0004),
];

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/media/video_coding/aac.rs"]
mod tests;
