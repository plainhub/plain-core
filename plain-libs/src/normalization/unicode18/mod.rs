// Copyright 2012-2018 The Rust Project Developers. See the COPYRIGHT
// file at the top-level directory of this distribution and at
// http://rust-lang.org/COPYRIGHT.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// http://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or http://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.

// Only mappings added after the Unicode 9 data used by search.
pub(super) fn decomposition(c: char) -> Option<&'static [char]> {
    match c {
        '\u{105c9}' => Some(&['\u{105d2}', '\u{307}']),
        '\u{105e4}' => Some(&['\u{105da}', '\u{307}']),
        '\u{11383}' => Some(&['\u{11382}', '\u{113c9}']),
        '\u{11385}' => Some(&['\u{11384}', '\u{113bb}']),
        '\u{1138e}' => Some(&['\u{1138b}', '\u{113c2}']),
        '\u{11391}' => Some(&['\u{11390}', '\u{113c9}']),
        '\u{113c5}' => Some(&['\u{113c2}', '\u{113c2}']),
        '\u{113c7}' => Some(&['\u{113c2}', '\u{113b8}']),
        '\u{113c8}' => Some(&['\u{113c2}', '\u{113c9}']),
        '\u{11938}' => Some(&['\u{11935}', '\u{11930}']),
        '\u{16121}' => Some(&['\u{1611e}', '\u{1611e}']),
        '\u{16122}' => Some(&['\u{1611e}', '\u{16129}']),
        '\u{16123}' => Some(&['\u{1611e}', '\u{1611f}']),
        '\u{16124}' => Some(&['\u{16129}', '\u{1611f}']),
        '\u{16125}' => Some(&['\u{1611e}', '\u{16120}']),
        '\u{16126}' => Some(&['\u{1611e}', '\u{1611e}', '\u{1611f}']),
        '\u{16127}' => Some(&['\u{1611e}', '\u{16129}', '\u{1611f}']),
        '\u{16128}' => Some(&['\u{1611e}', '\u{1611e}', '\u{16120}']),
        '\u{16d68}' => Some(&['\u{16d67}', '\u{16d67}']),
        '\u{16d69}' => Some(&['\u{16d63}', '\u{16d67}']),
        '\u{16d6a}' => Some(&['\u{16d63}', '\u{16d67}', '\u{16d67}']),
        _ => None,
    }
}

pub(super) fn composition(a: char, b: char) -> Option<char> {
    match (a, b) {
        ('\u{105d2}', '\u{307}') => Some('\u{105c9}'),
        ('\u{105da}', '\u{307}') => Some('\u{105e4}'),
        ('\u{11382}', '\u{113c9}') => Some('\u{11383}'),
        ('\u{11384}', '\u{113bb}') => Some('\u{11385}'),
        ('\u{1138b}', '\u{113c2}') => Some('\u{1138e}'),
        ('\u{11390}', '\u{113c9}') => Some('\u{11391}'),
        ('\u{113c2}', '\u{113b8}') => Some('\u{113c7}'),
        ('\u{113c2}', '\u{113c2}') => Some('\u{113c5}'),
        ('\u{113c2}', '\u{113c9}') => Some('\u{113c8}'),
        ('\u{11935}', '\u{11930}') => Some('\u{11938}'),
        ('\u{1611e}', '\u{1611e}') => Some('\u{16121}'),
        ('\u{1611e}', '\u{1611f}') => Some('\u{16123}'),
        ('\u{1611e}', '\u{16120}') => Some('\u{16125}'),
        ('\u{1611e}', '\u{16129}') => Some('\u{16122}'),
        ('\u{16121}', '\u{1611f}') => Some('\u{16126}'),
        ('\u{16121}', '\u{16120}') => Some('\u{16128}'),
        ('\u{16122}', '\u{1611f}') => Some('\u{16127}'),
        ('\u{16129}', '\u{1611f}') => Some('\u{16124}'),
        ('\u{16d63}', '\u{16d67}') => Some('\u{16d69}'),
        ('\u{16d67}', '\u{16d67}') => Some('\u{16d68}'),
        ('\u{16d69}', '\u{16d67}') => Some('\u{16d6a}'),
        _ => None,
    }
}
