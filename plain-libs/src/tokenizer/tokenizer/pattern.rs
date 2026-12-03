use crate::regex::Regex;
use crate::tokenizer::utils::SysRegex;
use crate::tokenizer::{Offsets, Result};

pub trait Pattern {
    fn find_matches(&self, inside: &str) -> Result<Vec<(Offsets, bool)>>;
}

impl Pattern for char {
    fn find_matches(&self, inside: &str) -> Result<Vec<(Offsets, bool)>> {
        let matches = inside
            .match_indices(*self)
            .map(|(at, text)| (at, at + text.len()));
        Ok(matches_and_gaps(inside, matches))
    }
}

impl Pattern for &str {
    fn find_matches(&self, inside: &str) -> Result<Vec<(Offsets, bool)>> {
        if self.is_empty() {
            // If we try to find the matches with an empty string, just don't match anything
            return Ok(vec![((0, inside.chars().count()), false)]);
        }

        let matches = crate::memchr::memmem::find_iter(inside.as_bytes(), self.as_bytes())
            .map(|at| (at, at + self.len()));
        Ok(matches_and_gaps(inside, matches))
    }
}

impl Pattern for &String {
    fn find_matches(&self, inside: &str) -> Result<Vec<(Offsets, bool)>> {
        let s: &str = self;
        s.find_matches(inside)
    }
}

impl Pattern for &Regex {
    fn find_matches(&self, inside: &str) -> Result<Vec<(Offsets, bool)>> {
        Ok(matches_and_gaps(
            inside,
            self.find_iter(inside).map(|m| (m.start(), m.end())),
        ))
    }
}

impl Pattern for &SysRegex {
    fn find_matches(&self, inside: &str) -> Result<Vec<(Offsets, bool)>> {
        Ok(matches_and_gaps(inside, self.find_iter(inside)))
    }
}

#[inline]
fn matches_and_gaps(
    inside: &str,
    mut matches: impl Iterator<Item = Offsets>,
) -> Vec<(Offsets, bool)> {
    if inside.is_empty() {
        return vec![((0, 0), false)];
    }

    let Some(first) = matches.next() else {
        return vec![((0, inside.len()), false)];
    };
    let first_parts = 1 + usize::from(first.0 != 0);
    let second = matches.next();
    let capacity = match second {
        None => first_parts + usize::from(first.1 != inside.len()),
        Some((start, end)) => {
            // Estimate split density from the first two matches without rescanning the input.
            let parts = first_parts + 1 + usize::from(first.1 != start);
            inside
                .len()
                .div_ceil(end.max(1))
                .saturating_mul(parts)
                .min(inside.len())
        }
    };
    let mut splits = Vec::with_capacity(capacity);
    let mut prev = 0;
    let mut push = |(start, end)| {
        if prev != start {
            splits.push(((prev, start), false));
        }
        splits.push(((start, end), true));
        prev = end;
    };
    push(first);
    if let Some(second) = second {
        push(second);
        matches.for_each(push);
    }
    if prev != inside.len() {
        splits.push(((prev, inside.len()), false));
    }
    splits
}

impl<F> Pattern for F
where
    F: Fn(char) -> bool,
{
    fn find_matches(&self, inside: &str) -> Result<Vec<(Offsets, bool)>> {
        let matches = inside
            .match_indices(self)
            .map(|(at, text)| (at, at + text.len()));
        Ok(matches_and_gaps(inside, matches))
    }
}

pub struct Invert<P: Pattern>(pub P);
impl<P: Pattern> Pattern for Invert<P> {
    fn find_matches(&self, inside: &str) -> Result<Vec<(Offsets, bool)>> {
        Ok(self
            .0
            .find_matches(inside)?
            .into_iter()
            .map(|(offsets, flag)| (offsets, !flag))
            .collect())
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/tokenizer/tokenizer/pattern/tests.rs"]
mod tests;
