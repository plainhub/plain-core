mod time_delta;
pub use time_delta::OutOfRangeError;
pub use time_delta::TimeDelta;
mod datetime;
pub use datetime::DateTime;
mod format;
pub use format::{ParseError, ParseResult};
pub mod naive;
pub use naive::{Days, NaiveDate, NaiveDateTime, NaiveTime};
pub mod offset;
pub use offset::LocalResult;
pub use offset::MappedLocalTime;
pub use offset::{FixedOffset, Offset, TimeZone, Utc};
#[derive(PartialEq, Eq, Copy, Clone, Debug, Hash)]
pub enum Weekday {
    Mon = 0,
    Tue = 1,
    Wed = 2,
    Thu = 3,
    Fri = 4,
    Sat = 5,
    Sun = 6,
}
mod traits;
pub use traits::{Datelike, Timelike};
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
