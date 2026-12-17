use super::*;
use std::cell::Cell;
use std::time::Duration;

thread_local! {
    static NOW: Cell<Option<SystemTime>> = const { Cell::new(None) };
}

pub(crate) fn clock() -> SystemTime {
    NOW.get().unwrap_or_else(SystemTime::now)
}

#[test]
fn invalid_clock_rejects_checked_reads_and_clamps_display_time() {
    NOW.set(Some(UNIX_EPOCH - Duration::from_millis(1)));
    assert!(try_now_millis().is_err());
    assert!(try_now_iso().is_err());
    assert_eq!(now_millis(), 0);
    assert_eq!(now_iso(), "1970-01-01T00:00:00.000Z");
    assert_eq!(log_timestamp(), "1970-01-01 00:00:00.000");
    if let Some(late) = UNIX_EPOCH.checked_add(Duration::from_millis(i64::MAX as u64 + 1)) {
        NOW.set(Some(late));
        assert!(try_now_millis().is_err());
        assert_eq!(now_millis(), i64::MAX);
    }
    NOW.set(None);
}

#[cfg(feature = "time")]
#[test]
fn utc_now_preserves_nanoseconds_and_bounds() {
    use crate::chrono::{DateTime, NaiveDateTime, Utc};
    NOW.set(Some(UNIX_EPOCH - Duration::from_millis(1)));
    assert!(Utc::try_now().is_err());
    assert_eq!(Utc::now(), DateTime::UNIX_EPOCH);
    assert_eq!(DateTime::<Utc>::from(clock()).timestamp_millis(), -1);
    NOW.set(Some(UNIX_EPOCH + Duration::from_nanos(123_456_700)));
    assert_eq!(try_now_iso().unwrap(), "1970-01-01T00:00:00.123Z");
    assert_eq!(Utc::try_now().unwrap(), Utc::now());
    assert_eq!(Utc::now().timestamp_nanos_opt(), Some(123_456_700));
    if let Some(late) = UNIX_EPOCH.checked_add(Duration::from_secs(9_000_000_000_000)) {
        NOW.set(Some(late));
        assert!(Utc::try_now().is_err());
        assert_eq!(Utc::now(), NaiveDateTime::MAX.and_utc());
    }
    NOW.set(None);
}

#[test]
fn database_timestamps_cover_leap_centuries_and_extreme_millis() {
    for (ms, iso) in [
        (-1, "1970-01-01T00:00:00.000Z"),
        (951_782_400_001, "2000-02-29T00:00:00.001Z"),
        (4_107_542_400_000, "2100-03-01T00:00:00.000Z"),
        (i64::MAX, "292278994-08-17T07:12:55.807Z"),
    ] {
        assert_eq!(iso_from_unix_millis(ms), iso);
    }
}
