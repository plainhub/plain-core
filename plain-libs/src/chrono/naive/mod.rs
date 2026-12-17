pub(crate) mod date;
pub(crate) mod datetime;
mod internals;
pub(crate) mod time;
pub use self::date::NaiveDate;
pub use self::datetime::NaiveDateTime;
pub use self::time::NaiveTime;
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, PartialOrd, Ord)]
pub struct Days(pub(crate) u64);
impl Days {
    pub const fn new(num: u64) -> Self {
        Self(num)
    }
}
