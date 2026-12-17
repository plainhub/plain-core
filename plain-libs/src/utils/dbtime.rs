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

pub fn try_now_millis() -> Result<u64, std::time::SystemTimeError> {
    Ok(UNIX_EPOCH.elapsed()?.as_millis().min(u64::MAX as u128) as u64)
}

pub fn now_millis_or_zero() -> u64 {
    try_now_millis().unwrap_or_default()
}

pub fn now_millis() -> i64 {
    try_now_millis().expect("system time before Unix epoch") as i64
}

pub fn iso_from_system_time(time: SystemTime) -> String {
    let millis = time
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    unix_millis_to_iso8601(millis.min(i64::MAX as u128) as u64)
}

pub fn iso_from_unix_millis(millis: i64) -> String {
    unix_millis_to_iso8601(millis.max(0) as u64)
}

fn is_leap(y: u64) -> bool {
    y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400))
}

fn unix_millis_to_iso8601(millis: u64) -> String {
    format_utc(millis, 'T', "Z")
}

pub fn log_timestamp() -> String {
    format_utc(now_millis() as u64, ' ', "")
}

fn format_utc(millis: u64, separator: char, suffix: &str) -> String {
    let time = std::time::Duration::from_millis(millis);
    let ms = time.subsec_millis();
    let seconds = time.as_secs();
    let (hh, mm, ss) = (seconds / 3600 % 24, seconds / 60 % 60, seconds % 60);
    let mut days = seconds / 86_400;
    let mut year = 1970u64;
    loop {
        let dy = if is_leap(year) { 366u64 } else { 365u64 };
        if days < dy {
            break;
        }
        days -= dy;
        year += 1;
    }
    let md: [u64; 12] = if is_leap(year) {
        [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    } else {
        [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    };
    let mut month = 1u64;
    for &dm in md.iter() {
        if days < dm {
            break;
        }
        days -= dm;
        month += 1;
    }
    let day = days + 1;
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
