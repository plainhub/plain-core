//! Cache horizontally expanded chroma rows across the entire conversion.

use crate::color::source::Source;
use crate::upsample;

/// Two neighbouring chroma rows plus the next one for 4:2:0 interpolation.
const SLOTS: usize = 3;

/// Expanded chroma rows, Cb then Cr in each slot, keyed by chroma row index.
pub(crate) struct Ring<'s> {
    keys: [Option<usize>; SLOTS],
    rows: &'s mut [u16],
    columns: core::ops::Range<usize>,
}

impl<'s> Ring<'s> {
    /// Samples a ring for rows `width` wide needs.
    pub const fn len(width: usize) -> usize {
        SLOTS * 2 * width
    }

    /// A ring over `rows`, which is [`Ring::len`] samples long.
    pub fn new(rows: &'s mut [u16], columns: core::ops::Range<usize>) -> Ring<'s> {
        Ring {
            keys: [None; SLOTS],
            rows,
            columns,
        }
    }

    /// The slot holding chroma row `r` expanded, filling one from `src` if
    /// none does. `tmp` is the row-assembly scratch `src` may need.
    pub fn slot(
        &mut self,
        src: &Source<'_>,
        r: usize,
        x_shift: u32,
        tmp: &mut [u16],
    ) -> Option<usize> {
        if let Some(s) = self.keys.iter().position(|k| *k == Some(r)) {
            return Some(s);
        }
        // Evict an empty slot, else the row furthest from this one.
        let s = self
            .keys
            .iter()
            .enumerate()
            .max_by_key(|(_, k)| k.map_or(usize::MAX, |k| k.abs_diff(r)))
            .map(|(s, _)| s)?;
        let w = self.columns.len();
        let slot = self.rows.get_mut(s * 2 * w..(s + 1) * 2 * w)?;
        let (cb, cr) = slot.split_at_mut(w);
        #[cfg(test)]
        {
            super::tests::EXPANDED_WIDTH.set(cb.len());
            super::tests::EXPANDED_ROWS.set(super::tests::EXPANDED_ROWS.get() + 1);
        }
        upsample::horizontal_region(
            cb,
            src.chroma_row(false, r, tmp)?,
            x_shift,
            self.columns.start,
        );
        upsample::horizontal_region(
            cr,
            src.chroma_row(true, r, tmp)?,
            x_shift,
            self.columns.start,
        );
        self.keys[s] = Some(r);
        Some(s)
    }

    /// The expanded Cb and Cr rows in slot `s`.
    pub fn get(&self, s: usize) -> Option<(&[u16], &[u16])> {
        let w = self.columns.len();
        let slot = self.rows.get(s * 2 * w..(s + 1) * 2 * w)?;
        Some(slot.split_at(w))
    }
}
