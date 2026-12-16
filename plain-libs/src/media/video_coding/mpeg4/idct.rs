// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
const N: usize = 8;
pub(crate) const COS_K_PI_16: [f64; 9] = [
    1.0,
    0.980_785_280_403_230_4,
    0.923_879_532_511_286_7,
    0.831_469_612_302_545_2,
    core::f64::consts::FRAC_1_SQRT_2,
    0.555_570_233_019_602_2,
    0.382_683_432_365_089_8,
    0.195_090_322_016_128_28,
    0.0,
];
pub(crate) fn cos_table() -> &'static [[f64; N]; N] {
    use std::sync::OnceLock;
    static TABLE: OnceLock<[[f64; N]; N]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [[0.0f64; N]; N];
        for (u, row) in table.iter_mut().enumerate() {
            for (x, cell) in row.iter_mut().enumerate() {
                let m = ((2 * x + 1) * u) % 32;
                *cell = match m {
                    0..=8 => COS_K_PI_16[m],
                    9..=16 => -COS_K_PI_16[16 - m],
                    17..=24 => -COS_K_PI_16[m - 16],
                    _ => COS_K_PI_16[32 - m],
                };
            }
        }
        table
    })
}
#[inline]
fn c(k: usize) -> f64 {
    if k == 0 {
        core::f64::consts::FRAC_1_SQRT_2
    } else {
        1.0
    }
}
#[inline]
pub fn idct_saturation_bounds(bits_per_pixel: u32) -> (i32, i32) {
    assert!(
        bits_per_pixel < 31,
        "bits_per_pixel = {bits_per_pixel} is out of range"
    );
    let mag = 1i32 << bits_per_pixel;
    (-mag, mag - 1)
}
#[inline]
fn idct_1d(input: &[f64; N]) -> [f64; N] {
    let cos = cos_table();
    let scale = (2.0_f64 / N as f64).sqrt();
    let mut output = [0.0f64; N];
    for u in 0..N {
        if input[u] == 0.0 {
            continue;
        }
        let term = c(u) * input[u];
        for x in 0..N {
            output[x] += term * cos[u][x];
        }
    }
    for value in &mut output {
        *value *= scale;
    }
    output
}
const HALF_INTEGER_TOLERANCE: f64 = 1e-8;
#[inline]
fn round_to_integer(value: f64) -> i32 {
    let below = value.floor();
    if (value - below - 0.5).abs() < HALF_INTEGER_TOLERANCE {
        let below = below as i32;
        return if below >= 0 { below + 1 } else { below };
    }
    value.round() as i32
}
pub fn idct_8x8(coefficients: &[[i32; 8]; 8], bits_per_pixel: u32) -> [[i32; 8]; 8] {
    let mut row_out = [[0.0f64; N]; N];
    let mut row_coded = [false; N];
    for v in 0..N {
        if coefficients[v] == [0i32; N] {
            continue;
        }
        row_coded[v] = true;
        let mut row_in = [0.0f64; N];
        for u in 0..N {
            row_in[u] = coefficients[v][u] as f64;
        }
        row_out[v] = idct_1d(&row_in);
    }
    let cos = cos_table();
    let scale = (2.0_f64 / N as f64).sqrt();
    let mut full = [[0.0f64; N]; N];
    for v in 0..N {
        if !row_coded[v] {
            continue;
        }
        let cv = c(v);
        let mut term = [0.0f64; N];
        for x in 0..N {
            term[x] = cv * row_out[v][x];
        }
        for y in 0..N {
            let k = cos[v][y];
            for x in 0..N {
                full[y][x] += term[x] * k;
            }
        }
    }
    for row in &mut full {
        for value in row {
            *value *= scale;
        }
    }
    let (lo, hi) = idct_saturation_bounds(bits_per_pixel);
    let mut out = [[0i32; 8]; 8];
    for y in 0..N {
        for x in 0..N {
            out[y][x] = round_to_integer(full[y][x]).clamp(lo, hi);
        }
    }
    out
}
