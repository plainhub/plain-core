// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::bitreader::BitReader;

pub const MAX_GMC_WARPING_POINTS: usize = 3;

pub const MAX_STATIC_WARPING_POINTS: usize = 4;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum SpriteTrajectoryError {
    Truncated,
    MarkerBitMissing,
    LengthOverflow,
    TooManyPoints(u8),
}
impl core::fmt::Display for SpriteTrajectoryError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            SpriteTrajectoryError::Truncated => {
                write!(f, "sprite_trajectory truncated")
            }
            SpriteTrajectoryError::MarkerBitMissing => {
                write!(f, "warping_mv_code marker_bit was 0 (expected 1)")
            }
            SpriteTrajectoryError::LengthOverflow => {
                write!(f, "dmv_length exceeded the 14-bit Table B.34 maximum")
            }
            SpriteTrajectoryError::TooManyPoints(n) => {
                write!(
                    f,
                    "no_of_sprite_warping_points={n} exceeds the GMC maximum of {MAX_GMC_WARPING_POINTS}"
                )
            }
        }
    }
}
impl std::error::Error for SpriteTrajectoryError {}
const MAX_SSS: u32 = 14;

pub fn decode_warping_mv_code(br: &mut BitReader<'_>) -> Result<i32, SpriteTrajectoryError> {
    let two = br
        .read_bits(2)
        .map_err(|_| SpriteTrajectoryError::Truncated)?;
    let sss: u32 = match two {
        0b00 => 0,
        0b01 | 0b10 => {
            let low = br
                .read_bits(1)
                .map_err(|_| SpriteTrajectoryError::Truncated)?;
            (two - 1) * 2 + 1 + low
        }
        _ => {
            let mut extra = 0u32;
            loop {
                let bit = br
                    .read_bits(1)
                    .map_err(|_| SpriteTrajectoryError::Truncated)?;
                if bit == 0 {
                    break;
                }
                extra += 1;
                if 5 + extra > MAX_SSS {
                    return Err(SpriteTrajectoryError::LengthOverflow);
                }
            }
            if extra == 0 { 5 } else { 5 + extra }
        }
    };
    let dmv = if sss == 0 {
        0
    } else {
        let code = br
            .read_bits(sss as usize)
            .map_err(|_| SpriteTrajectoryError::Truncated)?;
        let span = (1i64 << sss) - 1; // 2^SSS - 1
        let top_bit_set = (code >> (sss - 1)) & 1 == 1;
        let value = if top_bit_set {
            i64::from(code)
        } else {
            i64::from(code) - span
        };
        value as i32
    };
    let marker = br
        .read_bits(1)
        .map_err(|_| SpriteTrajectoryError::Truncated)?;
    if marker != 1 {
        return Err(SpriteTrajectoryError::MarkerBitMissing);
    }
    Ok(dmv)
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]

pub struct SpriteTrajectory {
    pub count: u8,
    pub points: [[i32; 2]; MAX_GMC_WARPING_POINTS],
}
impl SpriteTrajectory {
    pub const fn stationary() -> Self {
        Self {
            count: 0,
            points: [[0, 0]; MAX_GMC_WARPING_POINTS],
        }
    }
}

pub fn decode_sprite_trajectory(
    br: &mut BitReader<'_>,
    no_of_sprite_warping_points: u8,
) -> Result<SpriteTrajectory, SpriteTrajectoryError> {
    if no_of_sprite_warping_points as usize > MAX_GMC_WARPING_POINTS {
        return Err(SpriteTrajectoryError::TooManyPoints(
            no_of_sprite_warping_points,
        ));
    }
    let mut traj = SpriteTrajectory::stationary();
    traj.count = no_of_sprite_warping_points;
    for i in 0..no_of_sprite_warping_points as usize {
        let du = decode_warping_mv_code(br)?;
        let dv = decode_warping_mv_code(br)?;
        traj.points[i] = [du, dv];
    }
    Ok(traj)
}

pub fn decode_sprite_trajectory_static(
    br: &mut BitReader<'_>,
    no_of_sprite_warping_points: u8,
) -> Result<(u8, [[i32; 2]; MAX_STATIC_WARPING_POINTS]), SpriteTrajectoryError> {
    if no_of_sprite_warping_points as usize > MAX_STATIC_WARPING_POINTS {
        return Err(SpriteTrajectoryError::TooManyPoints(
            no_of_sprite_warping_points,
        ));
    }
    let mut points = [[0i32; 2]; MAX_STATIC_WARPING_POINTS];
    for p in points.iter_mut().take(no_of_sprite_warping_points as usize) {
        let du = decode_warping_mv_code(br)?;
        let dv = decode_warping_mv_code(br)?;
        *p = [du, dv];
    }
    Ok((no_of_sprite_warping_points, points))
}
