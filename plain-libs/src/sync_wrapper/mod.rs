use core::fmt::{self, Debug, Formatter};
#[repr(transparent)]
pub struct SyncWrapper<T>(T);
impl<T> SyncWrapper<T> {
    pub const fn new(value: T) -> Self {
        Self(value)
    }
    pub fn get_mut(&mut self) -> &mut T {
        &mut self.0
    }
    pub fn into_inner(self) -> T {
        self.0
    }
}
unsafe impl<T: Send> Sync for SyncWrapper<T> {}
impl<T> Debug for SyncWrapper<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.pad("SyncWrapper")
    }
}
impl<T: Default> Default for SyncWrapper<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}
impl<T> From<T> for SyncWrapper<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

#[cfg(test)]
#[path = "../../../tests/plain-libs/unit/sync_wrapper.rs"]
mod tests;
