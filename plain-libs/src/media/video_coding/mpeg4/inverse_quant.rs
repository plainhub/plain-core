// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::predictor::dc_scaler;
use crate::media::video_coding::mpeg4::texture::DcComponent;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InverseQuantContext {
    pub macroblock_intra: bool,
    pub component: DcComponent,
    pub quantiser_scale: u32,
    pub bits_per_pixel: u32,
    pub short_video_header: bool,
}
#[inline]
pub fn saturation_bounds(bits_per_pixel: u32) -> (i32, i32) {
    assert!(
        bits_per_pixel < 29,
        "bits_per_pixel = {bits_per_pixel} is out of range"
    );
    let mag = 1i32 << (bits_per_pixel + 3);
    (-mag, mag - 1)
}
#[inline]
pub fn inverse_quant_intra_dc(
    qf00: i32,
    component: DcComponent,
    quantiser_scale: u32,
    short_video_header: bool,
) -> i32 {
    let scaler = if short_video_header {
        8
    } else {
        dc_scaler(component, quantiser_scale) as i32
    };
    scaler * qf00
}
pub fn inverse_quant_method2(qf: &[[i32; 8]; 8], ctx: InverseQuantContext) -> [[i32; 8]; 8] {
    assert!(ctx.quantiser_scale > 0, "quantiser_scale must be > 0");
    let (lo, hi) = saturation_bounds(ctx.bits_per_pixel);
    let mut out = [[0i32; 8]; 8];
    let qs = ctx.quantiser_scale as i32;
    let even = i32::from(qs % 2 == 0);
    for v in 0..8 {
        if qf[v] == [0i32; 8] {
            continue;
        }
        for u in 0..8 {
            let q = qf[v][u];
            if q != 0 {
                let magnitude = (2 * q.abs() + 1) * qs - even;
                out[v][u] = (if q < 0 { -magnitude } else { magnitude }).clamp(lo, hi);
            }
        }
    }
    if ctx.macroblock_intra {
        out[0][0] = inverse_quant_intra_dc(
            qf[0][0],
            ctx.component,
            ctx.quantiser_scale,
            ctx.short_video_header,
        )
        .clamp(lo, hi);
    }
    out
}
#[inline]
pub fn inverse_quant_method1_coef(
    qf: i32,
    w: u8,
    quantiser_scale: u32,
    macroblock_intra: bool,
) -> i32 {
    assert!(quantiser_scale > 0, "quantiser_scale must be > 0");
    if qf == 0 {
        return 0;
    }
    let w = w as i32;
    let qs = quantiser_scale as i32;
    if macroblock_intra {
        (qf * w * qs * 2) / 16
    } else {
        let sign = if qf < 0 { -1 } else { 1 };
        ((2 * qf + sign) * w * qs) / 16
    }
}
pub fn inverse_quant_method1(
    qf: &[[i32; 8]; 8],
    w: &[[u8; 8]; 8],
    ctx: InverseQuantContext,
) -> [[i32; 8]; 8] {
    inverse_quant_method1_impl(qf, w, ctx, true)
}
fn inverse_quant_method1_impl(
    qf: &[[i32; 8]; 8],
    w: &[[u8; 8]; 8],
    ctx: InverseQuantContext,
    mismatch_control: bool,
) -> [[i32; 8]; 8] {
    assert!(ctx.quantiser_scale > 0, "quantiser_scale must be > 0");
    let (lo, hi) = saturation_bounds(ctx.bits_per_pixel);
    let mut f_prime = [[0i32; 8]; 8];
    let mut sum: i64 = 0;
    for v in 0..8 {
        for u in 0..8 {
            let f_pp = if ctx.macroblock_intra && u == 0 && v == 0 {
                inverse_quant_intra_dc(
                    qf[0][0],
                    ctx.component,
                    ctx.quantiser_scale,
                    ctx.short_video_header,
                )
            } else {
                inverse_quant_method1_coef(
                    qf[v][u],
                    w[v][u],
                    ctx.quantiser_scale,
                    ctx.macroblock_intra,
                )
            };
            let f_p = f_pp.clamp(lo, hi);
            f_prime[v][u] = f_p;
            sum += f_p as i64;
        }
    }
    if mismatch_control && sum & 1 == 0 {
        f_prime[7][7] ^= 1;
    }
    f_prime
}
