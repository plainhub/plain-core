use crate::regex_engine::automata::{
    Anchored, Match, MatchError,
    dfa::{automaton::Automaton, dense},
    util::search::Input,
};
use std::vec::Vec;
macro_rules ! define_regex_type { ($ (# [$ doc : meta]) *) => { $ (# [$ doc]) * pub struct Regex < A = dense :: OwnedDFA > { forward : A , reverse : A , } } ; }
define_regex_type ! (# [derive (Clone , Debug)]);

impl<A: Automaton> Regex<A> {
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
#[derive(Clone, Debug)]
pub struct Builder {
    dfa: dense::Builder,
}
impl Builder {
    pub fn new() -> Builder {
        Builder {
            dfa: dense::Builder::new(),
        }
    }

    pub fn build_from_dfas<A: Automaton>(&self, forward: A, reverse: A) -> Regex<A> {
        Regex { forward, reverse }
    }
}
impl Default for Builder {
    fn default() -> Builder {
        Builder::new()
    }
}
