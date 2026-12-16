// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::vol::SpriteWarpingAccuracy;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerspectiveWarpError {
    DegenerateDenominator(i64, i64),
}
impl core::fmt::Display for PerspectiveWarpError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            PerspectiveWarpError::DegenerateDenominator(i, j) => {
                write!(
                    f,
                    "perspective warp denominator is zero at pixel ({i}, {j})"
                )
            }
        }
    }
}
impl std::error::Error for PerspectiveWarpError {}
#[inline]
fn div_sdr_i128(n: i128, d: i128) -> i128 {
    debug_assert!(d != 0);
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    if n >= 0 {
        (n + d / 2) / d
    } else {
        -((-n + (d - 1) / 2) / d)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PerspectiveWarp {
    pub s: i64,
    pub w: i64,
    pub h: i64,
    pub g: i128,
    pub h_coef: i128,
    pub cap_d: i128,
    pub a: i128,
    pub b: i128,
    pub c: i128,
    pub d: i128,
    pub e: i128,
    pub f: i128,
}
impl PerspectiveWarp {
    pub fn decode(
        trajectory: &[[i32; 2]; 4],
        w: u32,
        h: u32,
        accuracy: SpriteWarpingAccuracy,
    ) -> Self {
        let s = accuracy.s();
        let w = w as i64;
        let h = h as i64;
        let half = (s / 2) as i128;
        let du = |k: usize| i128::from(trajectory[k][0]);
        let dv = |k: usize| i128::from(trajectory[k][1]);
        let wi = w as i128;
        let hi = h as i128;
        let i0p = half * du(0);
        let j0p = half * dv(0);
        let i1p = half * (2 * wi + du(1) + du(0));
        let j1p = half * (dv(1) + dv(0));
        let i2p = half * (du(2) + du(0));
        let j2p = half * (2 * hi + dv(2) + dv(0));
        let i3p = half * (2 * wi + du(3) + du(2) + du(1) + du(0));
        let j3p = half * (2 * hi + dv(3) + dv(2) + dv(1) + dv(0));
        let g =
            ((i0p - i1p - i2p + i3p) * (j2p - j3p) - (i2p - i3p) * (j0p - j1p - j2p + j3p)) * hi;
        let h_coef =
            ((i1p - i3p) * (j0p - j1p - j2p + j3p) - (i0p - i1p - i2p + i3p) * (j1p - j3p)) * wi;
        let cap_d = (i1p - i3p) * (j2p - j3p) - (i2p - i3p) * (j1p - j3p);
        let a = cap_d * (i1p - i0p) * hi + g * i1p;
        let b = cap_d * (i2p - i0p) * wi + h_coef * i2p;
        let c = cap_d * i0p * wi * hi;
        let d = cap_d * (j1p - j0p) * hi + g * j1p;
        let e = cap_d * (j2p - j0p) * wi + h_coef * j2p;
        let f = cap_d * j0p * wi * hi;
        PerspectiveWarp {
            s,
            w,
            h,
            g,
            h_coef,
            cap_d,
            a,
            b,
            c,
            d,
            e,
            f,
        }
    }
    #[inline]
    fn luma_denominator(&self, cap_i: i128, cap_j: i128) -> i128 {
        self.g * cap_i + self.h_coef * cap_j + self.cap_d * i128::from(self.w) * i128::from(self.h)
    }
    pub fn luma_fg(&self, i: i64, j: i64) -> Result<[i64; 2], PerspectiveWarpError> {
        let cap_i = i128::from(i);
        let cap_j = i128::from(j);
        let den = self.luma_denominator(cap_i, cap_j);
        if den == 0 {
            return Err(PerspectiveWarpError::DegenerateDenominator(i, j));
        }
        let f = div_sdr_i128(self.a * cap_i + self.b * cap_j + self.c, den);
        let g = div_sdr_i128(self.d * cap_i + self.e * cap_j + self.f, den);
        Ok([f as i64, g as i64])
    }
    pub fn chroma_fg(&self, ic: i64, jc: i64) -> Result<[i64; 2], PerspectiveWarpError> {
        let cap_ic = i128::from(4 * ic + 1);
        let cap_jc = i128::from(4 * jc + 1);
        let s = i128::from(self.s);
        let dwh = self.cap_d * i128::from(self.w) * i128::from(self.h);
        let den = 4 * self.g * cap_ic + 4 * self.h_coef * cap_jc + 8 * dwh;
        if den == 0 {
            return Err(PerspectiveWarpError::DegenerateDenominator(ic, jc));
        }
        let bracket = (self.g * cap_ic + self.h_coef * cap_jc + 2 * dwh) * s;
        let fc = div_sdr_i128(
            2 * self.a * cap_ic + 2 * self.b * cap_jc + 4 * self.c - bracket,
            den,
        );
        let gc = div_sdr_i128(
            2 * self.d * cap_ic + 2 * self.e * cap_jc + 4 * self.f - bracket,
            den,
        );
        Ok([fc as i64, gc as i64])
    }
}
