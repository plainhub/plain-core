pub use crate::regex_engine::aho::{
    ahocorasick::{AhoCorasick, AhoCorasickBuilder, AhoCorasickKind},
    util::{
        primitives::PatternID,
        search::{Anchored, Input, Match, MatchKind, Span, StartKind},
    },
};
mod ahocorasick;
pub mod automaton;
pub mod dfa;
pub mod nfa;
pub mod packed;
pub(crate) mod util;
