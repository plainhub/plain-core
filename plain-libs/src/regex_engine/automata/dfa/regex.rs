use crate::regex_engine::automata::{
    Anchored, Match, MatchError,
    dfa::{automaton::Automaton, dense},
    util::search::Input,
};
#[derive(Clone, Debug)]
pub struct Regex<A = dense::OwnedDFA> {
    forward: A,
    reverse: A,
}

impl<A: Automaton> Regex<A> {
    pub fn new(forward: A, reverse: A) -> Self {
        Self { forward, reverse }
    }

    #[inline]
    pub fn try_search(&self, input: &Input<'_>) -> Result<Option<Match>, MatchError> {
        let (fwd, rev) = (self.forward(), self.reverse());
        let end = match fwd.try_search_fwd(input)? {
            None => return Ok(None),
            Some(end) => end,
        };
        if input.start() == end.offset() {
            return Ok(Some(Match::new(end.pattern(), end.offset()..end.offset())));
        }
        if self.is_anchored(input) {
            return Ok(Some(Match::new(end.pattern(), input.start()..end.offset())));
        }
        let revsearch = input
            .clone()
            .span(input.start()..end.offset())
            .anchored(Anchored::Yes)
            .earliest(false);
        let start = rev
            .try_search_rev(&revsearch)?
            .expect("reverse search must match if forward search does");
        assert_eq!(
            start.pattern(),
            end.pattern(),
            "forward and reverse search must match same pattern",
        );
        assert!(start.offset() <= end.offset());
        Ok(Some(Match::new(
            end.pattern(),
            start.offset()..end.offset(),
        )))
    }
    fn is_anchored(&self, input: &Input<'_>) -> bool {
        match input.get_anchored() {
            Anchored::No => self.forward().is_always_start_anchored(),
            Anchored::Yes | Anchored::Pattern(_) => true,
        }
    }
}
impl<A: Automaton> Regex<A> {
    pub fn forward(&self) -> &A {
        &self.forward
    }
    pub fn reverse(&self) -> &A {
        &self.reverse
    }
}
