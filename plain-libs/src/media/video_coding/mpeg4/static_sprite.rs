// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::vol::SpriteWarpingAccuracy;
use crate::media::video_coding::mpeg4::warp::WarpGeometry;
#[inline]
fn div_floor(n: i64, d: i64) -> i64 {
    debug_assert!(d > 0);
    let q = n / d;
    let r = n % d;
    if r < 0 { q - 1 } else { q }
}
#[inline]
fn div_half(n: i64, d: i64) -> i64 {
    debug_assert!(d > 0);
    if n >= 0 {
        (n + d / 2) / d
    } else {
        -((-n + d / 2) / d)
    }
}
#[derive(Debug)]
pub struct SpriteMemory<'a> {
    samples: &'a [u8],
    width: usize,
    height: usize,
    left: i64,
    top: i64,
}
impl<'a> SpriteMemory<'a> {
    pub fn new(
        samples: &'a [u8],
        width: usize,
        height: usize,
        left: i64,
        top: i64,
    ) -> Option<Self> {
        if width == 0 || height == 0 || samples.len() < width * height {
            return None;
        }
        Some(SpriteMemory {
            samples,
            width,
            height,
            left,
            top,
        })
    }
    #[inline]
    pub fn fetch(&self, ax: i64, ay: i64) -> u8 {
        let cx = (ax - self.left).clamp(0, self.width as i64 - 1) as usize;
        let cy = (ay - self.top).clamp(0, self.height as i64 - 1) as usize;
        self.samples[cy * self.width + cx]
    }
}
#[derive(Debug, Clone, Copy)]
pub struct StaticSpriteParams {
    pub s: i64,
    pub bits_per_pixel: u32,
    pub brightness_change_factor: Option<i32>,
}
impl StaticSpriteParams {
    pub fn new(accuracy: SpriteWarpingAccuracy, bits_per_pixel: u32) -> Self {
        StaticSpriteParams {
            s: accuracy.s(),
            bits_per_pixel,
            brightness_change_factor: None,
        }
    }
    #[inline]
    fn apply_brightness(&self, value: i64) -> i64 {
        let max = (1i64 << self.bits_per_pixel) - 1;
        match self.brightness_change_factor {
            Some(factor) => {
                let adjusted = div_half(value * (i64::from(factor) + 100), 100);
                adjusted.clamp(0, max)
            }
            None => value.clamp(0, max),
        }
    }
}
#[inline]
fn reconstruct_static_sample(
    sprite: &SpriteMemory<'_>,
    cap_f: i64,
    cap_g: i64,
    params: &StaticSpriteParams,
) -> u8 {
    let s = params.s;
    let fx = div_floor(cap_f, s);
    let fy = div_floor(cap_g, s);
    let ri = cap_f - fx * s;
    let rj = cap_g - fy * s;
    let y00 = i64::from(sprite.fetch(fx, fy));
    let y01 = i64::from(sprite.fetch(fx + 1, fy));
    let y10 = i64::from(sprite.fetch(fx, fy + 1));
    let y11 = i64::from(sprite.fetch(fx + 1, fy + 1));
    let numer = (s - rj) * ((s - ri) * y00 + ri * y01) + rj * ((s - ri) * y10 + ri * y11);
    let value = div_half(numer, s * s);
    params.apply_brightness(value) as u8
}
#[derive(Debug, Clone, PartialEq, Eq)]

pub struct SpritePlanes {
    pub luma: Vec<u8>,
    pub cb: Vec<u8>,
    pub cr: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub left: i64,
    pub top: i64,
}
impl SpritePlanes {
    pub fn from_aligned(
        luma: &[u8],
        cb: &[u8],
        cr: &[u8],
        stride: usize,
        width: usize,
        height: usize,
        left: i64,
        top: i64,
    ) -> Option<Self> {
        let (cw, ch) = (width.div_ceil(2), height.div_ceil(2));
        let cstride = stride / 2;
        if width == 0
            || height == 0
            || stride < width
            || cstride < cw
            || luma.len() < stride * height
            || cb.len() < cstride * ch
            || cr.len() < cstride * ch
        {
            return None;
        }
        let crop = |plane: &[u8], stride: usize, pw: usize, ph: usize| -> Vec<u8> {
            let mut tight = Vec::with_capacity(pw * ph);
            for row in plane.chunks_exact(stride).take(ph) {
                tight.extend_from_slice(&row[..pw]);
            }
            tight
        };
        Some(SpritePlanes {
            luma: crop(luma, stride, width, height),
            cb: crop(cb, cstride, cw, ch),
            cr: crop(cr, cstride, cw, ch),
            width,
            height,
            left,
            top,
        })
    }
    pub fn luma_memory(&self) -> Option<SpriteMemory<'_>> {
        SpriteMemory::new(&self.luma, self.width, self.height, self.left, self.top)
    }
    pub fn chroma_memories(&self) -> Option<(SpriteMemory<'_>, SpriteMemory<'_>)> {
        let (cw, ch) = (self.width.div_ceil(2), self.height.div_ceil(2));
        Some((
            SpriteMemory::new(&self.cb, cw, ch, self.left / 2, self.top / 2)?,
            SpriteMemory::new(&self.cr, cw, ch, self.left / 2, self.top / 2)?,
        ))
    }
}
#[derive(Debug, Clone, Copy)]

pub enum StaticWarp {
    Affine(WarpGeometry),
    Perspective(crate::media::video_coding::mpeg4::perspective_warp::PerspectiveWarp),
}
impl StaticWarp {
    pub fn decode(
        points: u8,
        trajectory: &[[i32; 2]; 4],
        w: u32,
        h: u32,
        accuracy: SpriteWarpingAccuracy,
    ) -> Self {
        if points >= 4 {
            StaticWarp::Perspective(
                crate::media::video_coding::mpeg4::perspective_warp::PerspectiveWarp::decode(
                    trajectory, w, h, accuracy,
                ),
            )
        } else {
            let mut head = [[0i32; 2]; 3];
            head.copy_from_slice(&trajectory[..3]);
            let trajectory = crate::media::video_coding::mpeg4::sprite::SpriteTrajectory {
                count: points,
                points: head,
            };
            StaticWarp::Affine(WarpGeometry::decode(&trajectory, w, h, accuracy))
        }
    }
    #[inline]
    pub fn luma_fg(&self, i: i64, j: i64) -> Option<[i64; 2]> {
        match self {
            StaticWarp::Affine(g) => Some(g.luma_fg(i, j)),
            StaticWarp::Perspective(p) => p.luma_fg(i, j).ok(),
        }
    }
    #[inline]
    pub fn chroma_fg(&self, ic: i64, jc: i64) -> Option<[i64; 2]> {
        match self {
            StaticWarp::Affine(g) => Some(g.chroma_fg(ic, jc)),
            StaticWarp::Perspective(p) => p.chroma_fg(ic, jc).ok(),
        }
    }
}
#[inline]

pub fn static_sample(sprite: &SpriteMemory<'_>, fg: [i64; 2], params: &StaticSpriteParams) -> u8 {
    reconstruct_static_sample(sprite, fg[0], fg[1], params)
}

pub fn warp_static_sprite_vop(
    sprite: &SpritePlanes,
    vop_w: u32,
    vop_h: u32,
    frame_w: usize,
    frame_h: usize,
    accuracy: SpriteWarpingAccuracy,
    bits_per_pixel: u32,
    points: u8,
    trajectory: &[[i32; 2]; 4],
    brightness_change: Option<i32>,
) -> Option<(Vec<u8>, Vec<u8>, Vec<u8>)> {
    let warp = StaticWarp::decode(points, trajectory, vop_w, vop_h, accuracy);
    let luma_params = StaticSpriteParams {
        brightness_change_factor: brightness_change,
        ..StaticSpriteParams::new(accuracy, bits_per_pixel)
    };
    let chroma_params = StaticSpriteParams::new(accuracy, bits_per_pixel);
    let luma_mem = sprite.luma_memory()?;
    let (cb_mem, cr_mem) = sprite.chroma_memories()?;
    let mut luma = vec![0u8; frame_w * frame_h];
    for (j, row) in luma.chunks_exact_mut(frame_w).enumerate() {
        for (i, px) in row.iter_mut().enumerate() {
            *px = static_sample(&luma_mem, warp.luma_fg(i as i64, j as i64)?, &luma_params);
        }
    }
    let (cw, ch) = (frame_w / 2, frame_h / 2);
    let mut cb = vec![0u8; cw * ch];
    let mut cr = vec![0u8; cw * ch];
    for jc in 0..ch {
        for ic in 0..cw {
            let fg = warp.chroma_fg(ic as i64, jc as i64)?;
            cb[jc * cw + ic] = static_sample(&cb_mem, fg, &chroma_params);
            cr[jc * cw + ic] = static_sample(&cr_mem, fg, &chroma_params);
        }
    }
    Some((luma, cb, cr))
}
