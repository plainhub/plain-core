use crate::chrono::naive::{NaiveDateTime, NaiveTime};
use crate::chrono::{Datelike, TimeDelta, Weekday};
use crate::chrono::{expect, try_opt};
use crate::calendar::days_in_month;
use crate::utils::dbtime::{civil_date, unix_days};
use core::fmt;

#[derive(PartialEq, Eq, Hash, PartialOrd, Ord, Copy, Clone, Default)]
pub struct NaiveDate {
    days: i32,
}
impl NaiveDate {
    pub const MIN: Self = Self {
        days: unix_days(-262_143, 1, 1) as i32,
    };
    pub const MAX: Self = Self {
        days: unix_days(262_142, 12, 31) as i32,
    };
    pub(crate) const BEFORE_MIN: Self = Self {
        days: Self::MIN.days - 1,
    };
    pub(crate) const AFTER_MAX: Self = Self {
        days: Self::MAX.days + 1,
    };

    pub(crate) const fn from_unix_days(days: i64) -> Option<Self> {
        if days < Self::MIN.unix_days() || days > Self::MAX.unix_days() {
            return None;
        }
        Some(Self { days: days as i32 })
    }

    pub(crate) const fn unix_days(self) -> i64 {
        self.days as i64
    }

    #[must_use]
    pub const fn from_ymd_opt(year: i32, month: u32, day: u32) -> Option<Self> {
        if day == 0 || day > days_in_month(year, month) {
            return None;
        }
        Self::from_unix_days(unix_days(year, month, day))
    }

    #[must_use]
    pub const fn from_weekday_of_month_opt(
        year: i32,
        month: u32,
        weekday: Weekday,
        n: u8,
    ) -> Option<NaiveDate> {
        if n == 0 {
            return None;
        }
        let first = try_opt!(NaiveDate::from_ymd_opt(year, month, 1)).weekday();
        let first_to_dow = (7 + weekday as u32 - first as u32) % 7;
        let day = (n - 1) as u32 * 7 + first_to_dow + 1;
        NaiveDate::from_ymd_opt(year, month, day)
    }

    #[inline]
    #[must_use]
    pub const fn and_time(&self, time: NaiveTime) -> NaiveDateTime {
        NaiveDateTime::new(*self, time)
    }
    #[inline]
    #[must_use]
    pub const fn and_hms_opt(&self, hour: u32, min: u32, sec: u32) -> Option<NaiveDateTime> {
        let time = try_opt!(NaiveTime::from_hms_opt(hour, min, sec));
        Some(self.and_time(time))
    }
    #[inline]
    #[must_use]
    pub const fn and_hms_nano_opt(
        &self,
        hour: u32,
        min: u32,
        sec: u32,
        nano: u32,
    ) -> Option<NaiveDateTime> {
        let time = try_opt!(NaiveTime::from_hms_nano_opt(hour, min, sec, nano));
        Some(self.and_time(time))
    }

    #[must_use]
    pub const fn succ_opt(&self) -> Option<Self> {
        Self::from_unix_days(self.unix_days() + 1)
    }
    #[must_use]
    pub const fn pred_opt(&self) -> Option<Self> {
        Self::from_unix_days(self.unix_days() - 1)
    }
    #[must_use]
    pub const fn checked_add_signed(self, rhs: TimeDelta) -> Option<Self> {
        Self::from_unix_days(self.unix_days() + rhs.num_days())
    }
    #[must_use]
    pub const fn checked_sub_signed(self, rhs: TimeDelta) -> Option<Self> {
        Self::from_unix_days(self.unix_days() - rhs.num_days())
    }
    #[must_use]
    pub const fn signed_duration_since(self, rhs: Self) -> TimeDelta {
        expect(
            TimeDelta::try_days(self.unix_days() - rhs.unix_days()),
            "always in range",
        )
    }
    pub(super) const fn weekday(&self) -> Weekday {
        match (self.days + 3).rem_euclid(7) {
            0 => Weekday::Mon,
            1 => Weekday::Tue,
            2 => Weekday::Wed,
            3 => Weekday::Thu,
            4 => Weekday::Fri,
            5 => Weekday::Sat,
            _ => Weekday::Sun,
        }
    }
}
impl Datelike for NaiveDate {
    fn year(&self) -> i32 {
        civil_date(self.unix_days()).0 as i32
    }
    fn month(&self) -> u32 {
        civil_date(self.unix_days()).1
    }
    fn day(&self) -> u32 {
        civil_date(self.unix_days()).2
    }
    fn weekday(&self) -> Weekday {
        self.weekday()
    }
}
impl fmt::Debug for NaiveDate {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let (year, month, day) = civil_date(self.unix_days());
        if (0..=9999).contains(&year) {
            write!(f, "{year:04}-{month:02}-{day:02}")
        } else {
            write!(f, "{year:+05}-{month:02}-{day:02}")
        }
    }
}
impl fmt::Display for NaiveDate {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}
