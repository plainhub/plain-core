// Copyright 2012-2015 The Rust Project Developers. See the COPYRIGHT
// file at the top-level directory of this distribution and at
// http://rust-lang.org/COPYRIGHT.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.
use super::Character;
use smallvec::SmallVec;
use std::iter::Fuse;
use std::ops::Range;

#[derive(Clone, Copy)]
enum DecompositionType {
    Canonical,
    #[cfg(feature = "ai-image-search")]
    Compatible,
}

/// External iterator for a string decomposition's characters.
pub(super) struct Decompositions<I, A: Character, const MODERN: bool> {
    kind: DecompositionType,
    iter: Fuse<I>,

    // It's divided into up to three sections:
    // 1) A prefix that is free space;
    // 2) "Ready" characters which are sorted and ready to emit on demand;
    // 3) A "pending" block which stills needs more characters for us to be able
    //    to sort in canonical order and is not safe to emit.
    buffer: SmallVec<[A::Entry; 4]>,
    ready: Range<usize>,
}

#[inline]
pub(super) fn new_canonical<I: Iterator<Item = char>, A: Character, const MODERN: bool>(
    iter: I,
) -> Decompositions<I, A, MODERN> {
    Decompositions {
        kind: self::DecompositionType::Canonical,
        iter: iter.fuse(),
        buffer: SmallVec::new(),
        ready: 0..0,
    }
}

#[inline]
#[cfg(feature = "ai-image-search")]
pub(super) fn new_compatible<I: Iterator<Item = char>>(
    iter: I,
) -> Decompositions<I, (char, isize), false> {
    Decompositions {
        kind: self::DecompositionType::Compatible,
        iter: iter.fuse(),
        buffer: SmallVec::new(),
        ready: 0..0,
    }
}

impl<I, A: Character, const MODERN: bool> Decompositions<I, A, MODERN> {
    #[inline]
    fn push_back(&mut self, ch: char, first: bool, direct: &mut Option<A::Entry>) {
        let class = super::lookups::canonical_combining_class::<MODERN>(ch);
        let entry = A::entry(class, ch, first);
        if class != 0 {
            self.buffer.push(entry);
            return;
        }

        // A starter cannot be reordered behind later combining marks.
        if self.buffer.is_empty() && direct.is_none() {
            *direct = Some(entry);
            return;
        }
        self.sort_pending();
        self.buffer.push(entry);
        self.ready.end = self.buffer.len();
    }

    #[inline]
    fn sort_pending(&mut self) {
        // NB: `sort_by_key` is stable, so it will preserve the original text's
        // order within a combining class.
        if self.buffer.len() > self.ready.end + 1 {
            self.buffer[self.ready.end..].sort_by_key(A::class);
        }
        self.ready.end = self.buffer.len();
    }
}

impl<I: Iterator<Item = char>, A: Character, const MODERN: bool> Iterator
    for Decompositions<I, A, MODERN>
{
    type Item = A::Entry;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        while self.ready.end == 0 {
            let Some(ch) = self.iter.next() else {
                if self.buffer.is_empty() {
                    return None;
                }
                self.sort_pending();
                break;
            };
            if super::normalize::is_hangul_syllable(ch) {
                // All decomposed Hangul Jamo are starters, so the entire syllable is ready.
                self.sort_pending();
                let mut first = true;
                super::normalize::decompose_hangul(ch, |d| {
                    self.buffer.push(A::entry(0, d, first));
                    first = false;
                });
                self.ready.end = self.buffer.len();
                break;
            }
            let mut direct = None;
            let mut first = true;
            let kind = self.kind;
            let emit = |d| {
                self.push_back(d, first, &mut direct);
                first = false;
            };
            match kind {
                DecompositionType::Canonical => {
                    super::normalize::decompose_canonical::<_, MODERN>(ch, emit)
                }
                #[cfg(feature = "ai-image-search")]
                DecompositionType::Compatible => super::normalize::decompose_compatible(ch, emit),
            }
            if direct.is_some() {
                return direct;
            }
        }

        let item = self.buffer[self.ready.start];
        self.ready.start += 1;
        if self.ready.start == self.ready.end {
            let pending = self.buffer.len() - self.ready.end;
            if pending != 0 {
                self.buffer.copy_within(self.ready.end.., 0);
            }
            self.buffer.truncate(pending);
            self.ready = 0..0;
        }
        Some(item)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let (lower, _) = self.iter.size_hint();
        (lower, None)
    }
}
