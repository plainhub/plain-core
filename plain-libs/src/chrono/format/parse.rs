use super::{
    IMPOSSIBLE, INVALID, OUT_OF_RANGE, ParseError, ParseResult, TOO_LONG, TOO_SHORT, scan,
};
use crate::chrono::{DateTime, Datelike, FixedOffset, NaiveDate, NaiveDateTime};
use core::str::FromStr;

fn zoned(local: NaiveDateTime, seconds: i32) -> ParseResult<DateTime<FixedOffset>> {
    let offset = FixedOffset::east_opt(seconds).ok_or(OUT_OF_RANGE)?;
    local.and_local_timezone(offset).single().ok_or(IMPOSSIBLE)
}

fn with_time(
    date: NaiveDate,
    hour: u32,
    minute: u32,
    second: u32,
    nano: u32,
) -> ParseResult<NaiveDateTime> {
    let (second, nano) = if second == 60 {
        (59, nano + 1_000_000_000)
    } else {
        (second, nano)
    };
    date.and_hms_nano_opt(hour, minute, second, nano)
        .ok_or(OUT_OF_RANGE)
}

#[derive(Clone, Copy, PartialEq)]
enum Layout {
    Feed,
    Exif,
    Video,
    CompactVideo,
    Serde,
}

fn component<'a>(s: &mut &'a str, separator: Option<u8>, relaxed: bool) -> ParseResult<u32> {
    if let Some(ch) = separator {
        *s = scan::char(if relaxed { s.trim_start() } else { *s }, ch)?;
    }
    let (rest, n) = scan::number(s.trim_start(), 1, 2)?;
    *s = rest;
    Ok(n as u32)
}

fn parse_timestamp(mut s: &str, layout: Layout) -> ParseResult<DateTime<FixedOffset>> {
    let relaxed = layout == Layout::Serde;
    let video = matches!(layout, Layout::Video | Layout::CompactVideo);
    let date_separator = match layout {
        Layout::CompactVideo => None,
        Layout::Exif => Some(b':'),
        _ => Some(b'-'),
    };
    let time_separator = (layout != Layout::CompactVideo).then_some(b':');
    s = s.trim_start();
    let (rest, year) = match s.as_bytes().first() {
        Some(b'-' | b'+') => {
            let (rest, year) = scan::number(&s[1..], 1, usize::MAX)?;
            (rest, if s.starts_with('-') { -year } else { year })
        }
        _ => scan::number(s, 1, 4)?,
    };
    s = rest;
    let year = i32::try_from(year).map_err(|_| OUT_OF_RANGE)?;
    let month = component(&mut s, date_separator, relaxed)?;
    let day = component(&mut s, date_separator, relaxed)?;
    let date = NaiveDate::from_ymd_opt(year, month, day).ok_or(OUT_OF_RANGE)?;
    if relaxed {
        s = s.strip_prefix(['T', 't', ' ']).ok_or(if s.is_empty() {
            TOO_SHORT
        } else {
            INVALID
        })?;
    } else if video {
        s = scan::char(s, b'T')?;
    }
    let hour = component(&mut s, None, relaxed)?;
    let minute = component(&mut s, time_separator, relaxed)?;
    let second = component(&mut s, time_separator, relaxed)?;
    let mut nano = 0;
    if (video || relaxed)
        && let Some(fraction) = s.strip_prefix('.')
    {
        (s, nano) = scan::nanosecond(fraction)?;
    }
    let local = with_time(date, hour, minute, second, nano)?;
    s = s.trim_start();
    let (rest, offset) = if relaxed && s.get(..3).is_some_and(|v| v.eq_ignore_ascii_case("UTC")) {
        (&s[3..], 0)
    } else {
        scan::timezone_offset(s, scan::colon_or_space, video || relaxed, video, true)?
    };
    let rest = if relaxed { rest.trim_start() } else { rest };
    if !rest.is_empty() {
        return Err(TOO_LONG);
    }
    zoned(local, offset)
}

impl FromStr for DateTime<FixedOffset> {
    type Err = ParseError;
    fn from_str(s: &str) -> ParseResult<Self> {
        parse_timestamp(s, Layout::Serde)
    }
}

impl DateTime<FixedOffset> {
    pub fn parse_feed(s: &str) -> ParseResult<Self> {
        parse_timestamp(s, Layout::Feed)
    }
    pub(crate) fn parse_exif(s: &str) -> ParseResult<Self> {
        parse_timestamp(s, Layout::Exif)
    }
    pub(crate) fn parse_video(s: &str) -> ParseResult<Self> {
        parse_timestamp(s, Layout::Video).or_else(|_| parse_timestamp(s, Layout::CompactVideo))
    }

    pub fn parse_from_rfc2822(s: &str) -> ParseResult<Self> {
        let mut s = s.trim_start();
        let mut weekday = None;
        if let Ok((rest, day)) = scan::short_weekday(s) {
            s = scan::char(rest, b',')?.trim_start();
            weekday = Some(day);
        }
        let (s, day) = scan::number(s, 1, 2)?;
        let (s, month) = scan::short_month0(scan::space(s)?)?;
        let s = scan::space(s)?;
        let (rest, year) = scan::number(s, 2, usize::MAX)?;
        let year = match (s.len() - rest.len(), year) {
            (2, 0..=49) => year + 2000,
            (2 | 3, _) => year + 1900,
            _ => year,
        };
        let date = NaiveDate::from_ymd_opt(
            year.try_into().map_err(|_| OUT_OF_RANGE)?,
            u32::from(month) + 1,
            day as u32,
        )
        .ok_or(OUT_OF_RANGE)?;
        if weekday.is_some_and(|day| day != date.weekday()) {
            return Err(IMPOSSIBLE);
        }
        let (s, hour) = scan::number(scan::space(rest)?, 2, 2)?;
        let (s, minute) = scan::number(scan::char(s.trim_start(), b':')?.trim_start(), 2, 2)?;
        let (s, second) = if let Some(rest) = s.trim_start().strip_prefix(':') {
            scan::number(rest, 2, 2)?
        } else {
            (s, 0)
        };
        let local = with_time(date, hour as u32, minute as u32, second as u32, 0)?;
        let (mut s, offset) = scan::timezone_offset_2822(scan::space(s)?)?;
        while let Ok((rest, ())) = scan::comment_2822(s) {
            s = rest;
        }
        if !s.is_empty() {
            return Err(TOO_LONG);
        }
        zoned(local, offset)
    }
}
pub(crate) fn parse_rfc3339(mut s: &str) -> ParseResult<DateTime<FixedOffset>> {
    let bytes = s.as_bytes();
    if bytes.len() < 19 {
        return Err(TOO_SHORT);
    }
    let fixed = <&[u8; 19]>::try_from(&bytes[..19]).unwrap();
    let year = digit(fixed, 0)? as u16 * 1000
        + digit(fixed, 1)? as u16 * 100
        + digit(fixed, 2)? as u16 * 10
        + digit(fixed, 3)? as u16;
    if bytes.get(4) != Some(&b'-') {
        return Err(INVALID);
    }
    let month = digit(fixed, 5)? * 10 + digit(fixed, 6)?;
    if bytes.get(7) != Some(&b'-') {
        return Err(INVALID);
    }
    let day = digit(fixed, 8)? * 10 + digit(fixed, 9)?;
    let date =
        NaiveDate::from_ymd_opt(year as i32, month as u32, day as u32).ok_or(OUT_OF_RANGE)?;
    if !matches!(bytes.get(10), Some(&b't' | &b'T' | &b' ')) {
        return Err(INVALID);
    }
    let hour = digit(fixed, 11)? * 10 + digit(fixed, 12)?;
    if bytes.get(13) != Some(&b':') {
        return Err(INVALID);
    }
    let min = digit(fixed, 14)? * 10 + digit(fixed, 15)?;
    if bytes.get(16) != Some(&b':') {
        return Err(INVALID);
    }
    let sec = digit(fixed, 17)? * 10 + digit(fixed, 18)?;
    let nano = if bytes.get(19) == Some(&b'.') {
        let (rest, nano) = scan::nanosecond(&s[20..])?;
        s = rest;
        nano
    } else {
        s = &s[19..];
        0
    };
    let local = with_time(date, hour.into(), min.into(), sec.into(), nano)?;
    let (rest, offset) = scan::timezone_offset(s, |s| scan::char(s, b':'), true, false, true)?;
    if !rest.is_empty() {
        return Err(TOO_LONG);
    }
    zoned(local, offset)
}
#[inline]
fn digit(bytes: &[u8; 19], index: usize) -> ParseResult<u8> {
    match bytes[index].is_ascii_digit() {
        true => Ok(bytes[index] - b'0'),
        false => Err(INVALID),
    }
}
