#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StartKind {
    Both,
    Unanchored,
    Anchored,
}
impl StartKind {
    #[cfg_attr(all(), inline(always))]
    pub(crate) fn has_unanchored(&self) -> bool {
        matches!(*self, StartKind::Both | StartKind::Unanchored)
    }
    #[cfg_attr(all(), inline(always))]
    pub(crate) fn has_anchored(&self) -> bool {
        matches!(*self, StartKind::Both | StartKind::Anchored)
    }
}
