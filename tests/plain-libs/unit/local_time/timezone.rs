use super::*;
use crate::chrono::{DateTime, MappedLocalTime};

#[test]
fn transition_search_skips_only_transitions_strictly_before_wall_time() {
    let standard = LocalTimeType::new(0, false, None).unwrap();
    let daylight = LocalTimeType::new(3600, true, None).unwrap();
    let zone = TimeZone::new(
        vec![Transition::new(10_000, 1), Transition::new(20_000, 0)],
        vec![standard, daylight],
        vec![],
        None,
    )
    .unwrap();
    assert_eq!(zone.as_ref().first_candidate(13_600, zone.max_offset), 0);
    assert_eq!(zone.as_ref().first_candidate(13_601, zone.max_offset), 1);
    assert_eq!(zone.as_ref().first_candidate(23_600, zone.max_offset), 1);
    assert_eq!(zone.as_ref().first_candidate(23_601, zone.max_offset), 2);
    let wall = |time| DateTime::from_timestamp(time, 0).unwrap().naive_utc();
    assert_eq!(
        zone.find_local_time_type_from_local(wall(11_000)).unwrap(),
        MappedLocalTime::None
    );
    assert_eq!(
        zone.find_local_time_type_from_local(wall(21_000)).unwrap(),
        MappedLocalTime::Ambiguous(standard, daylight)
    );
}

#[test]
fn posix_rules_distinguish_leap_days_and_last_weekdays() {
    for (tz, transition) in [
        ("STD0DST,J60/0,J300/0", "2000-03-01T00:00:00Z"),
        ("STD0DST,59/0,300/0", "2000-02-29T00:00:00Z"),
        ("STD0DST,59/0,300/0", "1900-03-01T00:00:00Z"),
        ("STD0DST,M2.5.0/0,M10.5.0/0", "1969-02-23T00:00:00Z"),
    ] {
        let rule = TransitionRule::from_tz_string(tz.as_bytes(), false).unwrap();
        let ts = DateTime::parse_from_rfc3339(transition)
            .unwrap()
            .timestamp();
        assert_eq!(rule.find_local_time_type(ts - 1).unwrap().offset(), 0);
        assert_eq!(rule.find_local_time_type(ts).unwrap().offset(), 3600);
    }
}
