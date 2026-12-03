// Copyright 2019 The Rust Project Developers. See the COPYRIGHT
// file at the top-level directory of this distribution and at
// http://rust-lang.org/COPYRIGHT.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

use super::tables::*;

const WIDTH: usize = 64;

// Each populated page covers 64 consecutive scalars. Page zero supplies the default value.
pub(super) struct Pages<T, const INDEX: usize, const COUNT: usize> {
    index: [u8; INDEX],
    pages: [[T; WIDTH]; COUNT],
}

impl<T: Copy, const INDEX: usize, const COUNT: usize> Pages<T, INDEX, COUNT> {
    const fn new(empty: T) -> Self {
        Self {
            index: [0; INDEX],
            pages: [[empty; WIDTH]; COUNT],
        }
    }

    const fn insert(&mut self, key: usize, value: T, used: &mut usize) {
        let page = &mut self.index[key / WIDTH];
        if *page == 0 {
            *used += 1;
            assert!(*used <= u8::MAX as usize);
            *page = *used as u8;
        }
        self.pages[*page as usize][key % WIDTH] = value;
    }

    #[inline]
    fn get(&self, c: char) -> T {
        let key = c as usize;
        let page = self.index.get(key / WIDTH).copied().unwrap_or(0);
        self.pages[page as usize][key % WIDTH]
    }
}

#[derive(Clone, Copy)]
pub(super) struct Combining {
    class: u8,
    search_mark: bool,
}

impl<const INDEX: usize, const COUNT: usize> Pages<Combining, INDEX, COUNT> {
    pub(super) const fn combining(ranges: &[(usize, usize, u8, bool)]) -> Self {
        let mut result = Self::new(Combining {
            class: 0,
            search_mark: false,
        });
        let mut used = 0;
        let mut i = 0;
        while i < ranges.len() {
            let (mut start, end, class, search_mark) = ranges[i];
            while start <= end {
                result.insert(start, Combining { class, search_mark }, &mut used);
                start += 1;
            }
            i += 1;
        }
        assert!(used + 1 == COUNT);
        result
    }
}

#[inline]
pub(super) fn canonical_combining_class<const MODERN: bool>(c: char) -> u8 {
    if c < '\u{300}' {
        return 0;
    }
    let entry = COMBINING.get(c);
    // All nonzero Unicode 9 classes are marks. Later additions were unassigned in Unicode 9.
    if MODERN || entry.search_mark {
        entry.class
    } else {
        0
    }
}

#[cfg(feature = "ai-image-search")]
#[inline]
pub fn is_combining_mark(c: char) -> bool {
    COMBINING.get(c).search_mark
}

pub(super) enum Mapping {
    Map(usize, &'static [char]),
    Repeat(usize, usize, &'static [char]),
    Linear(usize, usize, char),
}

pub(super) struct Decompositions<const INDEX: usize, const COUNT: usize, const LEN: usize> {
    spans: Pages<(u16, u16), INDEX, COUNT>,
    chars: [char; LEN],
}

impl<const INDEX: usize, const COUNT: usize, const LEN: usize> Decompositions<INDEX, COUNT, LEN> {
    pub(super) const fn new(mappings: &[Mapping]) -> Self {
        let mut result = Self {
            spans: Pages::new((0, 0)),
            chars: ['\0'; LEN],
        };
        assert!(LEN <= u16::MAX as usize);
        let mut used = 0;
        let mut pos = 0;
        let mut i = 0;
        while i < mappings.len() {
            match mappings[i] {
                Mapping::Map(first, chars) | Mapping::Repeat(first, _, chars) => {
                    let start = pos;
                    let mut j = 0;
                    while j < chars.len() {
                        result.chars[pos] = chars[j];
                        pos += 1;
                        j += 1;
                    }
                    let last = if let Mapping::Repeat(_, last, _) = mappings[i] {
                        last
                    } else {
                        first
                    };
                    let mut key = first;
                    while key <= last {
                        result
                            .spans
                            .insert(key, (start as u16, pos as u16), &mut used);
                        key += 1;
                    }
                }
                Mapping::Linear(first, last, base) => {
                    let mut key = first;
                    while key <= last {
                        result.chars[pos] =
                            char::from_u32(base as u32 + (key - first) as u32).unwrap();
                        result
                            .spans
                            .insert(key, (pos as u16, pos as u16 + 1), &mut used);
                        pos += 1;
                        key += 1;
                    }
                }
            }
            i += 1;
        }
        assert!(pos == LEN && used + 1 == COUNT);
        result
    }

    #[inline]
    fn get(&'static self, c: char) -> Option<&'static [char]> {
        let (start, end) = self.spans.get(c);
        if start == end {
            None
        } else {
            Some(&self.chars[start as usize..end as usize])
        }
    }
}

#[inline]
pub(super) fn canonical_fully_decomposed<const MODERN: bool>(c: char) -> Option<&'static [char]> {
    #[cfg(feature = "document-nfc")]
    if MODERN
        && c >= '\u{105c9}'
        && let Some(extra) = super::unicode18::decomposition(c)
    {
        return Some(extra);
    }
    CANONICAL.get(c)
}

#[cfg(feature = "ai-image-search")]
#[inline]
pub(super) fn compatibility_fully_decomposed(c: char) -> Option<&'static [char]> {
    COMPATIBILITY.get(c)
}

#[inline]
fn hash(key: u32, salt: u32) -> usize {
    let y = key.wrapping_add(salt).wrapping_mul(2654435769) ^ key.wrapping_mul(0x31415926);
    ((y as u64 * COMPOSITION_TABLE_SALT.len() as u64) >> 32) as usize
}

#[inline]
pub(super) fn composition_table<const MODERN: bool>(a: char, b: char) -> Option<char> {
    if a as u32 | b as u32 > 0xffff {
        #[cfg(feature = "document-nfc")]
        if MODERN && let Some(composed) = super::unicode18::composition(a, b) {
            return Some(composed);
        }
        return composition_table_astral(a, b);
    }
    let key = (a as u32) << 16 | b as u32;
    let salt = COMPOSITION_TABLE_SALT[hash(key, 0)];
    let (found, value) = COMPOSITION_TABLE_KV[hash(key, salt as u32)];
    (found == key).then_some(value)
}
