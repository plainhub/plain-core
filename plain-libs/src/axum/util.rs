pub(crate) use self::mutex::*;
use std::{ops::Deref, sync::Arc};
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PercentDecodedStr(Arc<str>);
impl PercentDecodedStr {
    pub(crate) fn new<S>(s: S) -> Option<Self>
    where
        S: AsRef<str>,
    {
        percent_encoding::percent_decode(s.as_ref().as_bytes())
            .decode_utf8()
            .ok()
            .map(|decoded| Self(decoded.as_ref().into()))
    }
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}
impl Deref for PercentDecodedStr {
    type Target = str;
    #[inline]
    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}
mod mutex {
    pub(crate) type AxumMutex<T> = std::sync::Mutex<T>;
}
