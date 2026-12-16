// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
pub use crate::media::video_coding::mpeg4::scan::DcPredictionDirection;
use crate::media::video_coding::mpeg4::texture::DcComponent;
pub fn default_neighbour_dc(bits_per_pixel: u32) -> i32 {
    assert!(
        bits_per_pixel < 30,
        "bits_per_pixel = {bits_per_pixel} is out of range"
    );
    1i32 << (bits_per_pixel + 2)
}
pub fn dc_scaler(component: DcComponent, quantiser_scale: u32) -> u32 {
    assert!(quantiser_scale > 0, "quantiser_scale must be > 0");
    match component {
        DcComponent::Luminance => match quantiser_scale {
            1..=4 => 8,
            5..=8 => 2 * quantiser_scale,
            9..=24 => quantiser_scale + 8,
            _ => 2 * quantiser_scale - 16,
        },
        DcComponent::Chrominance => match quantiser_scale {
            1..=4 => 8,
            5..=24 => (quantiser_scale + 13) / 2,
            _ => quantiser_scale - 6,
        },
    }
}
pub fn select_dc_direction(fa: i32, fb: i32, fc: i32) -> DcPredictionDirection {
    let d_ab = (fa - fb).unsigned_abs();
    let d_bc = (fb - fc).unsigned_abs();
    if d_ab < d_bc {
        DcPredictionDirection::FromAbove
    } else {
        DcPredictionDirection::FromLeft
    }
}
pub fn predict_intra_dc(
    pqfx_dc: i32,
    direction: DcPredictionDirection,
    fa_dc: i32,
    fc_dc: i32,
    dc_scaler_x: u32,
) -> i32 {
    assert!(dc_scaler_x > 0, "dc_scaler_x must be > 0");
    let chosen = match direction {
        DcPredictionDirection::FromAbove => fc_dc,
        DcPredictionDirection::FromLeft => fa_dc,
    };
    pqfx_dc + div_round_half_away(chosen, dc_scaler_x as i32)
}
#[inline]
fn div_round_half_away(n: i32, d: i32) -> i32 {
    debug_assert!(d > 0);
    if n >= 0 {
        (n + d / 2) / d
    } else {
        -((-n + d / 2) / d)
    }
}
pub fn predict_intra_ac_column(
    pqfx_col: [i32; 7],
    qfa_col: Option<[i32; 7]>,
    qp_a: u32,
    qp_x: u32,
) -> [i32; 7] {
    assert!(qp_x > 0, "qp_x must be > 0");
    let Some(qfa) = qfa_col else {
        return pqfx_col;
    };
    let qp_a = qp_a as i32;
    let qp_x = qp_x as i32;
    let mut out = [0i32; 7];
    for v in 0..7 {
        out[v] = pqfx_col[v] + div_round_half_away(qfa[v] * qp_a, qp_x);
    }
    out
}
pub fn predict_intra_ac_row(
    pqfx_row: [i32; 7],
    qfc_row: Option<[i32; 7]>,
    qp_c: u32,
    qp_x: u32,
) -> [i32; 7] {
    assert!(qp_x > 0, "qp_x must be > 0");
    let Some(qfc) = qfc_row else {
        return pqfx_row;
    };
    let qp_c = qp_c as i32;
    let qp_x = qp_x as i32;
    let mut out = [0i32; 7];
    for u in 0..7 {
        out[u] = pqfx_row[u] + div_round_half_away(qfc[u] * qp_c, qp_x);
    }
    out
}
pub fn saturate_qf(value: i32) -> i32 {
    value.clamp(-2048, 2047)
}
pub fn saturate_block(block: &mut [[i32; 8]; 8]) {
    for row in block.iter_mut() {
        for cell in row.iter_mut() {
            *cell = saturate_qf(*cell);
        }
    }
}
