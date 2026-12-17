use super::*;
#[test]
fn timestamps_offsets_nanoseconds_and_serde_keep_their_meaning() {
    let value = DateTime::parse_from_rfc3339("2000-02-29T23:59:59.123456789+08:00").unwrap();
    assert_eq!(
        value.with_timezone(&Utc).to_rfc3339(),
        "2000-02-29T15:59:59.123456789+00:00"
    );
    let json = crate::serde_json::to_string(&value).unwrap();
    assert_eq!(
        crate::serde_json::from_str::<DateTime<FixedOffset>>(&json).unwrap(),
        value
    );
    let before = DateTime::<Utc>::from_timestamp(-1, 999_999_999).unwrap();
    assert_eq!(before.timestamp_millis(), -1);
    assert_eq!(before.timestamp_nanos_opt(), Some(-1));
    assert_eq!(DateTime::<Utc>::from(std::time::UNIX_EPOCH).timestamp(), 0);
}
#[test]
fn calendar_and_parse_boundaries_remain_checked() {
    assert!(NaiveDate::from_ymd_opt(2000, 2, 29).is_some());
    assert!(NaiveDate::from_ymd_opt(1900, 2, 29).is_none());
    for input in [
        "2024-02-30T00:00:00Z",
        "2024-01-01T25:00:00Z",
        "2024-01-01T00:00:00+25:00",
        "bad",
    ] {
        assert!(DateTime::parse_from_rfc3339(input).is_err(), "{input}");
    }
    assert!(DateTime::<Utc>::from_timestamp(i64::MAX, 0).is_none());
    assert!(
        NaiveDate::MAX
            .checked_add_signed(TimeDelta::try_days(1).unwrap())
            .is_none()
    );
    assert!(
        NaiveDate::MIN
            .checked_sub_signed(TimeDelta::try_days(1).unwrap())
            .is_none()
    );
}

#[test]
fn timestamp_layouts_keep_distinct_separators_offsets_and_precision() {
    let expected = "2024-02-29T01:02:03+08:00";
    for value in [
        DateTime::parse_feed("2024-02-29 01:02:03 +0800"),
        DateTime::parse_exif("2024:02:29 01:02:03 +08:00"),
        DateTime::parse_video("20240229T010203+08"),
        DateTime::parse_video("2024-02-29T01:02:03+0800"),
        DateTime::parse_from_rfc2822("Thu, 29 Feb 24 01:02:03 +0800 (local)"),
    ] {
        assert_eq!(value.unwrap().to_rfc3339(), expected);
    }
    assert!(DateTime::parse_from_rfc2822("Fri, 29 Feb 24 01:02:03 +0800").is_err());
    assert!(DateTime::parse_feed("2024:02:29 01:02:03 +0800").is_err());
    assert!(DateTime::parse_exif("2024:02:29 01:02:03 Z").is_err());
    assert!(DateTime::parse_video("20240229T010203+08:75").is_err());
    assert!(DateTime::parse_video("20240229T010203Zjunk").is_err());
    let leap = DateTime::parse_video("20161231T235960.1234567891Z").unwrap();
    assert_eq!(leap.to_rfc3339(), "2016-12-31T23:59:60.123456789+00:00");
    assert_eq!(leap.to_rfc3339_millis(), "2016-12-31T23:59:60.123Z");
}

#[test]
fn relaxed_serde_dates_do_not_weaken_strict_rfc3339_parsing() {
    let text = "2024-2-29 1:2:3 UTC";
    assert!(DateTime::parse_from_rfc3339(text).is_err());
    let date: DateTime<Utc> = crate::serde_json::from_str(&format!("\"{text}\"")).unwrap();
    assert_eq!(date.to_rfc3339(), "2024-02-29T01:02:03+00:00");
    for invalid in [
        "2023-2-29 1:2:3 UTC",
        "2024-2-29 1:2:3 UTC!",
        "2024-2-29 1:2:3 零",
    ] {
        assert!(invalid.parse::<DateTime<Utc>>().is_err());
    }
}

#[test]
fn calendar_roundtrips_an_entire_gregorian_cycle_starting_in_year_zero() {
    let mut day = -719_528;
    for year in 0..400 {
        let feb = if year % 4 == 0 && (year % 100 != 0 || year == 0) {
            29
        } else {
            28
        };
        for (index, length) in [31, feb, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
            .into_iter()
            .enumerate()
        {
            for date in 1..=length {
                let value = DateTime::from_timestamp(day * 86_400, 0).unwrap();
                assert_eq!(
                    (value.year(), value.month(), value.day()),
                    (year, index as u32 + 1, date)
                );
                let expected = NaiveDate::from_ymd_opt(year, index as u32 + 1, date).unwrap();
                assert_eq!(value.date_naive(), expected);
                day += 1;
            }
        }
    }
    assert_eq!(NaiveDate::MIN.to_string(), "-262143-01-01");
    assert_eq!(NaiveDate::MAX.to_string(), "+262142-12-31");
}
