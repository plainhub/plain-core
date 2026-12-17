use std::time::{SystemTime, UNIX_EPOCH};

pub fn unix_parts(time: SystemTime) -> (i64, u32) {
    let nanos = match time.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i128,
        Err(error) => -(error.duration().as_nanos() as i128),
    };
    (
        nanos.div_euclid(1_000_000_000) as i64,
        nanos.rem_euclid(1_000_000_000) as u32,
    )
}

pub fn now_iso() -> String {
    unix_millis_to_iso8601(now_millis_or_zero())
}

pub fn try_now_iso() -> std::io::Result<String> {
    try_now_millis().map(unix_millis_to_iso8601)
}

pub(crate) fn checked_elapsed() -> std::io::Result<std::time::Duration> {
    let elapsed = clock()
        .duration_since(UNIX_EPOCH)
        .map_err(std::io::Error::other)?;
    if elapsed.as_millis() > i64::MAX as u128 {
        return Err(std::io::Error::other(
            "system time exceeds signed milliseconds",
        ));
    }
    Ok(elapsed)
}

pub fn try_now_millis() -> std::io::Result<u64> {
    Ok(checked_elapsed()?.as_millis() as u64)
}

fn clamped_millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(i64::MAX as u128) as u64
}

pub fn now_millis_or_zero() -> u64 {
    clamped_millis(clock())
}

pub fn now_millis() -> i64 {
    now_millis_or_zero() as i64
}

pub fn iso_from_system_time(time: SystemTime) -> String {
    unix_millis_to_iso8601(clamped_millis(time))
}

pub fn iso_from_unix_millis(millis: i64) -> String {
    unix_millis_to_iso8601(millis.max(0) as u64)
}

// March 1 of year zero starts a 400-year cycle with leap days at the end of February.
const UNIX_EPOCH_DAYS: i64 = 719_468;

pub(crate) const fn civil_date(days: i64) -> (i64, u32, u32) {
    let days = days + UNIX_EPOCH_DAYS;
    let cycle = days.div_euclid(146_097);
    let day = days.rem_euclid(146_097);
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let ordinal = day - (365 * year + year / 4 - year / 100);
    let month = (5 * ordinal + 2) / 153;
    let day = ordinal - (153 * month + 2) / 5 + 1;
    let month = if month < 10 { month + 3 } else { month - 9 };
    (
        400 * cycle + year + (month <= 2) as i64,
        month as u32,
        day as u32,
    )
}

#[cfg(feature = "time")]
pub(crate) const fn unix_days(year: i32, month: u32, day: u32) -> i64 {
    let year = year as i64 - (month <= 2) as i64;
    let month = if month <= 2 { month + 9 } else { month - 3 } as i64;
    365 * year + year.div_euclid(4) - year.div_euclid(100)
        + year.div_euclid(400)
        + (153 * month + 2) / 5
        + day as i64
        - 1
        - UNIX_EPOCH_DAYS
}

#[cfg(feature = "time")]
pub(crate) const fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 0,
    }
}

fn unix_millis_to_iso8601(millis: u64) -> String {
    format_utc(millis, 'T', "Z")
}

pub fn log_timestamp() -> String {
    format_utc(now_millis_or_zero(), ' ', "")
}

fn format_utc(millis: u64, separator: char, suffix: &str) -> String {
    let time = std::time::Duration::from_millis(millis);
    let ms = time.subsec_millis();
    let seconds = time.as_secs();
    let (hh, mm, ss) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    let (year, month, day) = civil_date((seconds / 86_400) as i64);
    format!("{year:04}-{month:02}-{day:02}{separator}{hh:02}:{mm:02}:{ss:02}.{ms:03}{suffix}")
}

#[cfg(feature = "sqlite")]
pub fn normalize(value: &str) -> crate::rusqlite::Result<String> {
    crate::chrono::DateTime::parse_from_rfc3339(value)
        .map(|instant| {
            instant
                .with_timezone(&crate::chrono::Utc)
                .to_rfc3339_millis()
        })
        .map_err(|error| crate::rusqlite::Error::ToSqlConversionFailure(Box::new(error)))
}

#[cfg(not(test))]
pub(crate) fn clock() -> SystemTime {
    SystemTime::now()
}

#[cfg(test)]
pub(crate) use tests::clock;
#[cfg(test)]
#[path = "../../../tests/plain-libs/unit/utils/dbtime.rs"]
mod tests;
