mod time_delta;
pub use time_delta::OutOfRangeError;
pub use time_delta::TimeDelta;
pub type Duration = TimeDelta;
use core::fmt;
mod datetime;
pub use datetime::DateTime;
pub use datetime::{MAX_DATETIME, MIN_DATETIME};
pub mod format;
pub use format::{ParseError, ParseResult, SecondsFormat};
pub mod naive;
pub use naive::{Days, NaiveDate, NaiveDateTime, NaiveTime};
pub use naive::IsoWeek;
pub mod offset;
pub use offset::LocalResult;
pub use offset::MappedLocalTime;
pub use offset::{FixedOffset, Offset, TimeZone, Utc};
mod weekday;
pub use weekday::ParseWeekdayError;
pub use weekday::Weekday;
mod traits;
pub use traits::{Datelike, Timelike};
#[derive(Clone, Copy, Hash, PartialEq, Eq)]
pub struct OutOfRange {
    _private: (),
}
impl OutOfRange {
    const fn new() -> OutOfRange {
        OutOfRange { _private: () }
    }
}
impl fmt::Display for OutOfRange {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "out of range")
    }
}
impl fmt::Debug for OutOfRange {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "out of range")
    }
}
impl std::error::Error for OutOfRange {}
macro_rules! try_opt {
    ($ e : expr) => {
        match $e {
            Some(v) => v,
            None => return None,
        }
    };
}
pub(crate) const fn expect<T: Copy>(opt: Option<T>, msg: &str) -> T {
    match opt {
        Some(val) => val,
        None => panic!("{}", msg),
    }
}

#[cfg(test)]
#[path = "../../../tests/plain-libs/unit/chrono.rs"]
mod tests;

pub(crate) use try_opt;
