#[derive(Clone, Copy)]
pub struct Bytes<'a> {
    pub(super) rest: &'a [u8],
}

impl<'a> Bytes<'a> {
    pub fn new(source: &'a [u8]) -> Self {
        Self { rest: source }
    }
    pub fn peek(&self) -> Option<u8> {
        self.rest.first().copied()
    }
    pub fn advance(&mut self, n: usize) {
        self.rest = &self.rest[n..];
    }
    pub fn len(&self) -> usize {
        self.rest.len()
    }
    pub fn until(self, end: &Self) -> &'a [u8] {
        &self.rest[..self.len() - end.len()]
    }
}
impl AsRef<[u8]> for Bytes<'_> {
    fn as_ref(&self) -> &[u8] {
        self.rest
    }
}
impl Iterator for Bytes<'_> {
    type Item = u8;
    fn next(&mut self) -> Option<u8> {
        let (&b, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(b)
    }
}
