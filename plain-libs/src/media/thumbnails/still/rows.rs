use super::super::scale::{Bitmap, BoxRowFilter, MAX_BOX_FACTOR, rebuild_kind};

pub(in crate::media::thumbnails) struct Rows<const CHANNELS: usize, T = u16> {
    width: u32,
    height: u32,
    factor: u32,
    seen: u32,
    buffered: u32,
    vertical: Vec<T>,
    filter: BoxRowFilter,
    output: Vec<u8>,
}

impl<const CHANNELS: usize> Rows<CHANNELS> {
    pub(in crate::media::thumbnails) fn downscale(
        src: &[u8],
        w: u32,
        h: u32,
        factor: u32,
    ) -> Vec<u8> {
        if src.is_empty() {
            return Vec::new();
        }
        // Thumbnail factors fit in u16 (64 * 255), but the public box filter accepts larger factors.
        if factor <= MAX_BOX_FACTOR {
            Self::filter(src, w, h, factor)
        } else {
            Rows::<CHANNELS, u32>::filter(src, w, h, factor)
        }
    }

    pub(in crate::media::thumbnails) fn new(width: u32, height: u32, tw: u32, th: u32) -> Self {
        Self::with_factor(
            width,
            height,
            (width / tw).min(height / th).clamp(1, MAX_BOX_FACTOR),
        )
    }
}

impl<const CHANNELS: usize, T> Rows<CHANNELS, T>
where
    T: Copy + From<u8> + Into<u32> + std::ops::AddAssign,
{
    fn with_factor(width: u32, height: u32, factor: u32) -> Self {
        Self {
            width,
            height,
            factor,
            seen: 0,
            buffered: 0,
            vertical: if factor == 1 {
                Vec::new()
            } else {
                vec![T::from(0); width as usize * CHANNELS]
            },
            filter: BoxRowFilter::new(width, factor),
            output: Vec::with_capacity(
                width.div_ceil(factor) as usize * height.div_ceil(factor) as usize * CHANNELS,
            ),
        }
    }

    fn filter(src: &[u8], width: u32, height: u32, factor: u32) -> Vec<u8> {
        let mut rows = Self::with_factor(width, height, factor);
        #[cfg(test)]
        tests::SCRATCH_BYTES.set(std::mem::size_of_val(rows.vertical.as_slice()));
        for row in src.chunks_exact(width as usize * CHANNELS) {
            rows.push(row);
        }
        rows.output
    }

    pub(in crate::media::thumbnails) fn push(&mut self, row: &[u8]) {
        if self.factor == 1 {
            self.output.extend_from_slice(row);
            return;
        }
        self.accumulate(1, |vertical, add| {
            if add {
                for (sum, value) in vertical.iter_mut().zip(row) {
                    *sum += T::from(*value);
                }
            } else {
                for (sum, value) in vertical.iter_mut().zip(row) {
                    *sum = T::from(*value);
                }
            }
        });
    }

    pub(in crate::media::thumbnails) fn remaining(&self) -> u32 {
        (self.factor - self.buffered).min(self.height - self.seen)
    }

    pub(in crate::media::thumbnails) fn accumulate(
        &mut self,
        count: u32,
        write: impl FnOnce(&mut [T], bool),
    ) {
        write(&mut self.vertical, self.buffered != 0);
        self.seen += count;
        self.buffered += count;
        if self.buffered == self.factor || self.seen == self.height {
            self.filter
                .append::<CHANNELS>(&mut self.vertical, self.buffered, &mut self.output);
            self.buffered = 0;
        }
    }

    pub(in crate::media::thumbnails) fn finish(self) -> Bitmap {
        rebuild_kind(
            CHANNELS,
            self.output,
            self.width.div_ceil(self.factor),
            self.height.div_ceil(self.factor),
        )
    }
}

#[cfg(test)]
#[path = "../../../../../tests/plain-libs/unit/media/thumbnails/still/rows.rs"]
mod tests;
