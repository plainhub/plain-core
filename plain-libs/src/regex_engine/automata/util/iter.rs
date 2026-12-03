use crate::regex_engine::automata::util::search::{HalfMatch, Input};
#[derive(Clone, Debug)]
pub struct Searcher<'h> {
    input: Input<'h>,
    last_match_end: Option<usize>,
}
impl<'h> Searcher<'h> {
    pub fn new(input: Input<'h>) -> Searcher<'h> {
        Searcher {
            input,
            last_match_end: None,
        }
    }
    pub fn input<'s>(&'s self) -> &'s Input<'h> {
        &self.input
    }

    #[inline]
    pub fn advance<M>(
        &mut self,
        mut find: impl FnMut(&Input<'_>) -> Option<M>,
        end: impl Fn(&M) -> usize,
    ) -> Option<M> {
        let mut found = find(&self.input)?;
        // The next search starts at the last end, so only an empty match can repeat it.
        if self.last_match_end == Some(end(&found)) {
            self.input
                .set_start(self.input.start().checked_add(1).unwrap());
            found = find(&self.input)?;
        }
        let offset = end(&found);
        self.input.set_start(offset);
        self.last_match_end = Some(offset);
        Some(found)
    }

    #[inline]
    pub fn count(mut self, mut find: impl FnMut(&Input<'_>) -> Option<HalfMatch>) -> usize {
        let mut count = 0;
        while self.advance(&mut find, HalfMatch::offset).is_some() {
            count += 1;
        }
        count
    }
}
