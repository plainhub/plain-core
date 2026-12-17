use super::{FixedOffset, MappedLocalTime, Offset, TimeZone};
use crate::chrono::DateTime;
use crate::chrono::naive::NaiveDateTime;
use core::fmt;
#[derive(Copy, Clone, PartialEq, Eq, Hash)]
pub struct Utc;
impl Utc {
    pub fn try_now() -> std::io::Result<DateTime<Utc>> {
        let now = crate::utils::dbtime::checked_elapsed()?;
        DateTime::from_timestamp(now.as_secs() as i64, now.subsec_nanos())
            .ok_or_else(|| std::io::Error::other("system time exceeds UTC calendar"))
    }

    #[must_use]
    pub fn now() -> DateTime<Utc> {
        crate::utils::dbtime::clock()
            .max(std::time::UNIX_EPOCH)
            .into()
    }
}
impl TimeZone for Utc {
    type Offset = Utc;
    fn from_offset(_state: &Utc) -> Utc {
        Utc
    }
    fn offset_from_local_datetime(&self, _local: &NaiveDateTime) -> MappedLocalTime<Utc> {
        MappedLocalTime::Single(Utc)
    }
    fn offset_from_utc_datetime(&self, _utc: &NaiveDateTime) -> Utc {
        Utc
    }
}
impl Offset for Utc {
    fn fix(&self) -> FixedOffset {
        FixedOffset::east_opt(0).unwrap()
    }
}
impl fmt::Debug for Utc {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Z")
    }
}
impl fmt::Display for Utc {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "UTC")
    }
}
