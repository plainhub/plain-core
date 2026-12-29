use crate::image_codecs::png::BytesPerPixel;
fn filter_paeth(a: u8, b: u8, c: u8) -> u8 {
    let pa = (i16::from(b) - i16::from(c)).abs();
    let pb = (i16::from(a) - i16::from(c)).abs();
    let pc = ((i16::from(a) - i16::from(c)) + (i16::from(b) - i16::from(c))).abs();
    let mut out = a;
    let mut min = pa;
    if pb < min {
        min = pb;
        out = b;
    }
    if pc < min {
        out = c;
    }
    out
}
fn filter_paeth_stbi(a: i16, b: i16, c: i16) -> u8 {
    let thresh = c * 3 - (a + b);
    let lo = a.min(b);
    let hi = a.max(b);
    let t0 = if hi <= thresh { lo } else { c };
    let t1 = if thresh <= lo { hi } else { t0 };
    t1 as u8
}
pub(super) fn filter_paeth_fpnge(a: u8, b: u8, c: u8) -> u8 {
    let pa = b.max(c) - c.min(b);
    let pb = a.max(c) - c.min(a);
    let pc = if (a < c) == (c < b) {
        pa.max(pb) - pa.min(pb)
    } else {
        255
    };
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}
pub(super) fn unfilter(tbpp: BytesPerPixel, previous: &[u8], current: &mut [u8]) {
    match tbpp {
        BytesPerPixel::One => unfilter_pixels::<1>(previous, current),
        BytesPerPixel::Two => unfilter_pixels::<2>(previous, current),
        BytesPerPixel::Three => unfilter_pixels::<3>(previous, current),
        BytesPerPixel::Four => unfilter_pixels::<4>(previous, current),
        BytesPerPixel::Six => unfilter_pixels::<6>(previous, current),
        BytesPerPixel::Eight => unfilter_pixels::<8>(previous, current),
    }
}

fn unfilter_pixels<const N: usize>(previous: &[u8], current: &mut [u8]) {
    let mut left = [0; N];
    let mut upper_left = [0; N];
    for (pixel, above) in current
        .as_chunks_mut::<N>()
        .0
        .iter_mut()
        .zip(previous.as_chunks::<N>().0)
    {
        // Equal upper neighbours give the left predictor zero distance.
        if *above == upper_left {
            for i in 0..N {
                left[i] = pixel[i].wrapping_add(left[i]);
            }
        } else {
            #[cfg(test)]
            tests::PREDICTED.set(tests::PREDICTED.get() + 1);
            for i in 0..N {
                let predictor = if N == 3 || cfg!(target_arch = "x86_64") {
                    filter_paeth_stbi(left[i].into(), above[i].into(), upper_left[i].into())
                } else {
                    filter_paeth(left[i], above[i], upper_left[i])
                };
                left[i] = pixel[i].wrapping_add(predictor);
            }
        }
        *pixel = left;
        upper_left = *above;
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-libs/unit/image_codecs/png/filter/paeth.rs"]
mod tests;
