use crate::chrono::{FixedOffset, NaiveDateTime, NaiveTime};
use core::fmt::{self, Write};
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum SecondsFormat {
    Secs,
    Millis,
    AutoSi,
}
#[inline]
pub(crate) fn write_rfc3339(
    w: &mut (impl Write + ?Sized),
    dt: NaiveDateTime,
    off: FixedOffset,
    secform: SecondsFormat,
    use_z: bool,
) -> fmt::Result {
    write!(w, "{}T", dt.date())?;
    write_time(w, dt.time(), secform)?;
    let seconds = off.local_minus_utc();
    if use_z && seconds == 0 {
        return w.write_char('Z');
    }
    let minutes = (seconds.unsigned_abs() + 30) / 60;
    w.write_char(if seconds < 0 { '-' } else { '+' })?;
    write!(w, "{:02}:{:02}", minutes / 60, minutes % 60)
}

pub(crate) fn write_time(
    w: &mut (impl Write + ?Sized),
    time: NaiveTime,
    secform: SecondsFormat,
) -> fmt::Result {
    let (hour, min, mut sec) = time.hms();
    let mut nano = time.nanosecond();
    if nano >= 1_000_000_000 {
        sec += 1;
        nano -= 1_000_000_000;
    }
    write!(w, "{hour:02}:{min:02}:{sec:02}")?;
    match secform {
        SecondsFormat::Secs => Ok(()),
        SecondsFormat::Millis => write!(w, ".{:03}", nano / 1_000_000),
        SecondsFormat::AutoSi if nano == 0 => Ok(()),
        SecondsFormat::AutoSi if nano % 1_000_000 == 0 => write!(w, ".{:03}", nano / 1_000_000),
        SecondsFormat::AutoSi if nano % 1_000 == 0 => write!(w, ".{:06}", nano / 1_000),
        SecondsFormat::AutoSi => write!(w, ".{nano:09}"),
    }
}
