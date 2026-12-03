use crate::regex_engine::automata::{meta::regex::RegexInfo, util::search::MatchKind};
use crate::regex_engine::syntax::hir::Hir;
pub(crate) fn alternation_literals<'a>(
    info: &RegexInfo,
    hirs: &[&'a Hir],
) -> Option<impl ExactSizeIterator<Item = &'a [u8]> + use<'a>> {
    use crate::regex_engine::syntax::hir::{HirKind, Literal};
    if hirs.len() != 1
        || !info.props_union().look_set().is_empty()
        || info.props_union().explicit_captures_len() > 0
        || !info.props_union().is_alternation_literal()
        || info.config().get_match_kind() != MatchKind::LeftmostFirst
    {
        return None;
    }
    let hir = &hirs[0];
    let alts = match *hir.kind() {
        HirKind::Alternation(ref alts) if alts.len() >= 3000 => alts,
        _ => return None,
    };
    #[cfg(test)]
    LITERAL_COUNT.set(LITERAL_COUNT.get() + alts.len());
    // Hir::concat coalesces adjacent literals before building the alternation.
    Some(alts.iter().map(|alt| match alt.kind() {
        HirKind::Literal(Literal(bytes)) => bytes.as_ref(),
        _ => unreachable!("expected a literal alternative"),
    }))
}

#[cfg(test)]
thread_local! {
    static LITERAL_COUNT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
#[path = "../../../../../tests/plain-libs/unit/regex_engine/automata/meta/literal.rs"]
mod tests;
