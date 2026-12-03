pub mod age;
pub mod case_folding_simple;
pub mod general_category;
pub mod grapheme_cluster_break;
pub mod perl_word;
pub mod property_bool;
pub mod property_names;
pub mod property_values;
pub mod script;
pub mod script_extension;
pub mod sentence_break;
pub mod word_break;

// Rebuild the original regex-syntax property slices at compile time (see ../SOURCE.json).
type Ranges = &'static [(char, char)];

const fn union<const N: usize, const K: usize>(mut sets: [Ranges; K]) -> [(char, char); N] {
    let mut result = [('\0', '\0'); N];
    let mut len = 0;
    loop {
        let mut next = K;
        let mut i = 0;
        while i < K {
            if !sets[i].is_empty() && (next == K || sets[i][0].0 < sets[next][0].0) {
                next = i;
            }
            i += 1;
        }
        if next == K {
            break;
        }
        let ((start, end), rest) = sets[next].split_first().unwrap();
        sets[next] = rest;
        if len > 0 && *start as u32 <= result[len - 1].1 as u32 + 1 {
            if *end > result[len - 1].1 {
                result[len - 1].1 = *end;
            }
        } else {
            result[len] = (*start, *end);
            len += 1;
        }
    }
    assert!(len == N);
    result
}

const fn subtract<const N: usize>(set: Ranges, excluded: Ranges) -> [(char, char); N] {
    let mut result = [('\0', '\0'); N];
    let (mut i, mut j, mut len) = (0, 0, 0);
    while i < set.len() {
        let (first, last) = set[i];
        let mut start = first as u32;
        while j < excluded.len() && excluded[j].0 <= last {
            let (a, b) = excluded[j];
            if start < a as u32 {
                // The scalar immediately before U+E000 is U+D7FF.
                let end = if a == '\u{e000}' {
                    '\u{d7ff}'
                } else {
                    char::from_u32(a as u32 - 1).unwrap()
                };
                result[len] = (char::from_u32(start).unwrap(), end);
                len += 1;
            }
            if b as u32 >= start {
                start = b as u32 + 1;
            }
            if b >= last {
                break;
            }
            j += 1;
        }
        if start <= last as u32 {
            result[len] = (char::from_u32(start).unwrap(), last);
            len += 1;
        }
        i += 1;
    }
    assert!(len == N);
    result
}

const fn repeated<const N: usize>(runs: &[(char, char, u32, usize)]) -> [(char, char); N] {
    let mut result = [('\0', '\0'); N];
    let (mut i, mut len) = (0, 0);
    while i < runs.len() {
        let (start, end, step, count) = runs[i];
        let mut j = 0;
        while j < count {
            let offset = j as u32 * step;
            result[len] = (
                char::from_u32(start as u32 + offset).unwrap(),
                char::from_u32(end as u32 + offset).unwrap(),
            );
            len += 1;
            j += 1;
        }
        i += 1;
    }
    assert!(len == N);
    result
}

#[cfg(test)]
#[path = "../../../../../tests/plain-libs/unit/regex_engine/syntax/unicode_tables.rs"]
mod tests;
