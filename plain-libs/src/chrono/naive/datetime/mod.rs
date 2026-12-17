use crate::chrono::naive::{Days, NaiveDate, NaiveTime};
use crate::chrono::offset::Utc;
use crate::chrono::{
    DateTime, Datelike, FixedOffset, MappedLocalTime, TimeDelta, TimeZone, Timelike, Weekday,
    expect, try_opt,
};
use core::fmt;
use core::fmt::Write;
use core::ops::Sub;
#[derive(PartialEq, Eq, Hash, PartialOrd, Ord, Copy, Clone)]
pub struct NaiveDateTime {
    date: NaiveDate,
    time: NaiveTime,
}
impl NaiveDateTime {
    #[inline]
    pub const fn new(date: NaiveDate, time: NaiveTime) -> NaiveDateTime {
        NaiveDateTime { date, time }
    }

    #[inline]
    pub const fn date(&self) -> NaiveDate {
        self.date
    }
    #[inline]
    pub const fn time(&self) -> NaiveTime {
        self.time
    }
    #[must_use]
    pub const fn checked_add_signed(self, rhs: TimeDelta) -> Option<NaiveDateTime> {
        let (time, remainder) = self.time.overflowing_add_signed(rhs);
        let remainder = try_opt!(TimeDelta::try_seconds(remainder));
        let date = try_opt!(self.date.checked_add_signed(remainder));
        Some(NaiveDateTime { date, time })
    }
    #[must_use]
    pub const fn checked_add_offset(self, rhs: FixedOffset) -> Option<NaiveDateTime> {
        let (time, days) = self.time.overflowing_add_offset(rhs);
        let date = match days {
            -1 => try_opt!(self.date.pred_opt()),
            1 => try_opt!(self.date.succ_opt()),
            _ => self.date,
        };
        Some(NaiveDateTime { date, time })
    }
    pub const fn checked_sub_offset(self, rhs: FixedOffset) -> Option<NaiveDateTime> {
        let (time, days) = self.time.overflowing_sub_offset(rhs);
        let date = match days {
            -1 => try_opt!(self.date.pred_opt()),
            1 => try_opt!(self.date.succ_opt()),
            _ => self.date,
        };
        Some(NaiveDateTime { date, time })
    }
    #[must_use]
    pub(crate) fn overflowing_add_offset(self, rhs: FixedOffset) -> NaiveDateTime {
        let (time, days) = self.time.overflowing_add_offset(rhs);
        let date = match days {
            -1 => self.date.pred_opt().unwrap_or(NaiveDate::BEFORE_MIN),
            1 => self.date.succ_opt().unwrap_or(NaiveDate::AFTER_MAX),
            _ => self.date,
        };
        NaiveDateTime { date, time }
    }
    #[must_use]
    pub const fn checked_sub_signed(self, rhs: TimeDelta) -> Option<NaiveDateTime> {
        let (time, remainder) = self.time.overflowing_sub_signed(rhs);
        let remainder = try_opt!(TimeDelta::try_seconds(remainder));
        let date = try_opt!(self.date.checked_sub_signed(remainder));
        Some(NaiveDateTime { date, time })
    }
    #[must_use]
    pub const fn checked_add_days(self, days: Days) -> Option<Self> {
        Some(Self {
            date: try_opt!(self.date.checked_add_days(days)),
            ..self
        })
    }
    #[must_use]
    pub const fn checked_sub_days(self, days: Days) -> Option<Self> {
        Some(Self {
            date: try_opt!(self.date.checked_sub_days(days)),
            ..self
        })
    }
    #[must_use]
    pub const fn signed_duration_since(self, rhs: NaiveDateTime) -> TimeDelta {
        expect(
            self.date
                .signed_duration_since(rhs.date)
                .checked_add(&self.time.signed_duration_since(rhs.time)),
            "always in range",
        )
    }
    #[must_use]
    pub fn and_local_timezone<Tz: TimeZone>(&self, tz: Tz) -> MappedLocalTime<DateTime<Tz>> {
        tz.from_local_datetime(self)
    }
    #[must_use]
    pub const fn and_utc(&self) -> DateTime<Utc> {
        DateTime::from_naive_utc_and_offset(*self, Utc)
    }
    pub const MIN: Self = Self {
        date: NaiveDate::MIN,
        time: NaiveTime::MIN,
    };
    pub const MAX: Self = Self {
        date: NaiveDate::MAX,
        time: NaiveTime::MAX,
    };
    pub const UNIX_EPOCH: Self = DateTime::UNIX_EPOCH.naive_utc();
}
impl Datelike for NaiveDateTime {
    #[inline]
    fn year(&self) -> i32 {
        self.date.year()
    }
    #[inline]
    fn month(&self) -> u32 {
        self.date.month()
    }
    #[inline]
    fn day(&self) -> u32 {
        self.date.day()
    }
    #[inline]
    fn ordinal(&self) -> u32 {
        self.date.ordinal()
    }
    #[inline]
    fn weekday(&self) -> Weekday {
        self.date.weekday()
    }
}
impl Timelike for NaiveDateTime {
    #[inline]
    fn hour(&self) -> u32 {
        self.time.hour()
    }
    #[inline]
    fn minute(&self) -> u32 {
        self.time.minute()
    }
    #[inline]
    fn second(&self) -> u32 {
        self.time.second()
    }
    #[inline]
    fn nanosecond(&self) -> u32 {
        self.time.nanosecond()
    }
}
impl Sub<TimeDelta> for NaiveDateTime {
    type Output = NaiveDateTime;
    #[inline]
    #[track_caller]
    fn sub(self, rhs: TimeDelta) -> NaiveDateTime {
        self.checked_sub_signed(rhs)
            .expect("`NaiveDateTime - TimeDelta` overflowed")
    }
}
impl fmt::Debug for NaiveDateTime {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.date.fmt(f)?;
        f.write_char('T')?;
        self.time.fmt(f)
    }
}
impl fmt::Display for NaiveDateTime {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        self.date.fmt(f)?;
        f.write_char(' ')?;
        self.time.fmt(f)
    }
}
impl Default for NaiveDateTime {
    fn default() -> Self {
        DateTime::UNIX_EPOCH.naive_local()
    }
}
