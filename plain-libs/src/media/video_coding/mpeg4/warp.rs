// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::sprite::SpriteTrajectory;
use crate::media::video_coding::mpeg4::vol::SpriteWarpingAccuracy;
pub fn div_sdr(n: i64, d: i64) -> i64 {
    debug_assert!(d > 0, "/// denominator must be positive");
    if n >= 0 {
        (n + d / 2) / d
    } else {
        -((-n + (d - 1) / 2) / d)
    }
}
fn r_and_rho(s: i64) -> (i64, u32) {
    let r = 16 / s;
    let rho = r.trailing_zeros();
    (r, rho)
}
fn next_pow2(n: i64) -> (i64, u32) {
    debug_assert!(n >= 1);
    let mut exp = 0u32;
    let mut val = 1i64;
    while val < n {
        val <<= 1;
        exp += 1;
    }
    (val, exp)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WarpGeometry {
    pub points: u8,
    pub s: i64,
    pub w: i64,
    pub h: i64,
    pub p0: [i64; 2],
    pub p1: [i64; 2],
    pub p2: [i64; 2],
    pub v1: [i64; 2],
    pub v2: [i64; 2],
    pub r: i64,
    pub rho: u32,
    pub w_prime: i64,
    pub alpha: u32,
    pub h_prime: i64,
    pub beta: u32,
}
impl WarpGeometry {
    pub fn decode(
        trajectory: &SpriteTrajectory,
        w: u32,
        h: u32,
        accuracy: SpriteWarpingAccuracy,
    ) -> Self {
        let s = accuracy.s();
        let w = w as i64;
        let h = h as i64;
        let points = trajectory.count;
        let du = |k: usize| i64::from(trajectory.points[k][0]);
        let dv = |k: usize| i64::from(trajectory.points[k][1]);
        let half = s / 2;
        let p0 = if points >= 1 {
            [half * du(0), half * dv(0)]
        } else {
            [0, 0]
        };
        let p1 = if points >= 2 {
            [half * (2 * w + du(1) + du(0)), half * (dv(1) + dv(0))]
        } else {
            [0, 0]
        };
        let p2 = if points >= 3 {
            [half * (du(2) + du(0)), half * (2 * h + dv(2) + dv(0))]
        } else {
            [0, 0]
        };
        let (r, rho) = r_and_rho(s);
        let (w_prime, alpha) = next_pow2(w);
        let (h_prime, beta) = next_pow2(h);
        let mut v1 = [0i64, 0i64];
        let mut v2 = [0i64, 0i64];
        if points >= 2 {
            let i1pp = 16 * w_prime
                + div_half(
                    (w - w_prime) * (r * p0[0]) + w_prime * (r * p1[0] - 16 * w),
                    w,
                );
            let j1pp = div_half((w - w_prime) * (r * p0[1]) + w_prime * (r * p1[1]), w);
            v1 = [i1pp, j1pp];
        }
        if points >= 3 {
            let i2pp = div_half((h - h_prime) * (r * p0[0]) + h_prime * (r * p2[0]), h);
            let j2pp = 16 * h_prime
                + div_half(
                    (h - h_prime) * (r * p0[1]) + h_prime * (r * p2[1] - 16 * h),
                    h,
                );
            v2 = [i2pp, j2pp];
        }
        WarpGeometry {
            points,
            s,
            w,
            h,
            p0,
            p1,
            p2,
            v1,
            v2,
            r,
            rho,
            w_prime,
            alpha,
            h_prime,
            beta,
        }
    }
    pub fn is_translation(&self) -> bool {
        let [x, y] = [self.r * self.p0[0], self.r * self.p0[1]];
        match self.points {
            0 | 1 => true,
            2 => self.v1 == [x + 16 * self.w_prime, y],
            _ => self.v1 == [x + 16 * self.w_prime, y] && self.v2 == [x, y + 16 * self.h_prime],
        }
    }
    pub fn luma_fg(&self, i: i64, j: i64) -> [i64; 2] {
        let cap_i = i; // I = i - i0, i0 = 0
        let cap_j = j; // J = j - j0, j0 = 0
        match self.points {
            0 => [self.s * i, self.s * j],
            1 => [self.p0[0] + self.s * cap_i, self.p0[1] + self.s * cap_j],
            2 => {
                let den = self.w_prime * self.r;
                let a = -self.r * self.p0[0] + self.v1[0];
                let b = self.r * self.p0[1] - self.v1[1];
                let c = -self.r * self.p0[1] + self.v1[1];
                let f = self.p0[0] + div_sdr(a * cap_i + b * cap_j, den);
                let g = self.p0[1] + div_sdr(c * cap_i + a * cap_j, den);
                [f, g]
            }
            _ => {
                let den = self.w_prime * self.h_prime * self.r;
                let f = self.p0[0]
                    + div_sdr(
                        (-self.r * self.p0[0] + self.v1[0]) * self.h_prime * cap_i
                            + (-self.r * self.p0[0] + self.v2[0]) * self.w_prime * cap_j,
                        den,
                    );
                let g = self.p0[1]
                    + div_sdr(
                        (-self.r * self.p0[1] + self.v1[1]) * self.h_prime * cap_i
                            + (-self.r * self.p0[1] + self.v2[1]) * self.w_prime * cap_j,
                        den,
                    );
                [f, g]
            }
        }
    }
    pub fn chroma_fg(&self, ic: i64, jc: i64) -> [i64; 2] {
        let cap_ic = 4 * ic + 1; // Ic, i0 = 0
        let cap_jc = 4 * jc + 1; // Jc, j0 = 0
        match self.points {
            0 => [self.s * ic, self.s * jc],
            1 => {
                let cx = (self.p0[0] >> 1) | (self.p0[0] & 1);
                let cy = (self.p0[1] >> 1) | (self.p0[1] & 1);
                [cx + self.s * ic, cy + self.s * jc]
            }
            2 => {
                let den = 4 * self.w_prime * self.r;
                let a = -self.r * self.p0[0] + self.v1[0];
                let b = self.r * self.p0[1] - self.v1[1];
                let c = -self.r * self.p0[1] + self.v1[1];
                let fc = div_sdr(
                    a * cap_ic + b * cap_jc + 2 * self.w_prime * self.r * self.p0[0]
                        - 16 * self.w_prime,
                    den,
                );
                let gc = div_sdr(
                    c * cap_ic + a * cap_jc + 2 * self.w_prime * self.r * self.p0[1]
                        - 16 * self.w_prime,
                    den,
                );
                [fc, gc]
            }
            _ => {
                let den = 4 * self.w_prime * self.h_prime * self.r;
                let fc = div_sdr(
                    (-self.r * self.p0[0] + self.v1[0]) * self.h_prime * cap_ic
                        + (-self.r * self.p0[0] + self.v2[0]) * self.w_prime * cap_jc
                        + 2 * self.w_prime * self.h_prime * self.r * self.p0[0]
                        - 16 * self.w_prime * self.h_prime,
                    den,
                );
                let gc = div_sdr(
                    (-self.r * self.p0[1] + self.v1[1]) * self.h_prime * cap_ic
                        + (-self.r * self.p0[1] + self.v2[1]) * self.w_prime * cap_jc
                        + 2 * self.w_prime * self.h_prime * self.r * self.p0[1]
                        - 16 * self.w_prime * self.h_prime,
                    den,
                );
                [fc, gc]
            }
        }
    }
}
fn div_half(n: i64, d: i64) -> i64 {
    debug_assert!(d > 0);
    if n >= 0 {
        (n + d / 2) / d
    } else {
        -((-n + d / 2) / d)
    }
}
