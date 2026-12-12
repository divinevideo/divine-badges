use chrono::{NaiveDate, TimeZone, Utc};
use divine_badges::quests::calendar::{is_open, join, on_time_until, parse_tz, today};

fn date(y: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, d).unwrap()
}

#[test]
fn join_at_2359_local_counts_that_date() {
    let london = parse_tz("Europe/London").unwrap();
    let (join_date, _) = join(
        Utc.with_ymd_and_hms(2026, 11, 20, 23, 59, 0).unwrap(),
        london,
    );
    assert_eq!(join_date, date(2026, 11, 20));
}

#[test]
fn join_uses_the_local_date_not_the_utc_date() {
    let new_york = parse_tz("America/New_York").unwrap();
    let (join_date, _) = join(
        Utc.with_ymd_and_hms(2026, 11, 21, 4, 59, 0).unwrap(),
        new_york,
    );
    assert_eq!(join_date, date(2026, 11, 20));
}

#[test]
fn deadline_is_start_of_local_day_46() {
    let new_york = parse_tz("America/New_York").unwrap();
    let (join_date, deadline) = join(
        Utc.with_ymd_and_hms(2026, 11, 20, 13, 0, 0).unwrap(),
        new_york,
    );
    assert_eq!(join_date, date(2026, 11, 20));
    assert_eq!(deadline, Utc.with_ymd_and_hms(2027, 1, 4, 5, 0, 0).unwrap());
}

#[test]
fn deadline_skips_a_nonexistent_local_midnight() {
    // Santiago springs forward at local midnight; 2026-09-06 00:00 does not exist.
    let santiago = parse_tz("America/Santiago").unwrap();
    // Joined 2026-07-23 local, so day 46 starts 2026-09-06.
    let (join_date, deadline) = join(
        Utc.with_ymd_and_hms(2026, 7, 23, 16, 0, 0).unwrap(),
        santiago,
    );
    assert_eq!(join_date, date(2026, 7, 23));
    // 01:00 -03 is the first valid instant that day.
    assert_eq!(deadline, Utc.with_ymd_and_hms(2026, 9, 6, 4, 0, 0).unwrap());
}

#[test]
fn today_counts_calendar_days_across_dst() {
    let new_york = parse_tz("America/New_York").unwrap();
    let now = Utc.with_ymd_and_hms(2027, 3, 14, 5, 30, 0).unwrap();
    assert_eq!(today(now, new_york, date(2027, 3, 13), 1), 2);
    // After the clocks change, local midnight is 04:00Z, not 05:00Z.
    let next_midnight = Utc.with_ymd_and_hms(2027, 3, 15, 4, 0, 0).unwrap();
    assert_eq!(today(next_midnight, new_york, date(2027, 3, 13), 1), 3);
}

#[test]
fn tz_change_never_lowers_today() {
    // Joined 2026-11-20; in Honolulu it is still 2026-11-23 (day 4).
    let honolulu = parse_tz("Pacific/Honolulu").unwrap();
    let now = Utc.with_ymd_and_hms(2026, 11, 24, 3, 0, 0).unwrap();
    assert_eq!(today(now, honolulu, date(2026, 11, 20), 1), 4);
    assert_eq!(today(now, honolulu, date(2026, 11, 20), 5), 5);
}

#[test]
fn today_caps_at_45() {
    let utc = parse_tz("UTC").unwrap();
    let now = Utc.with_ymd_and_hms(2027, 3, 1, 12, 0, 0).unwrap();
    assert_eq!(today(now, utc, date(2026, 11, 20), 1), 45);
    assert_eq!(today(now, utc, date(2026, 11, 20), 60), 45);
}

#[test]
fn today_is_at_least_one() {
    let utc = parse_tz("UTC").unwrap();
    let now = Utc.with_ymd_and_hms(2026, 11, 19, 12, 0, 0).unwrap();
    assert_eq!(today(now, utc, date(2026, 11, 20), 0), 1);
}

#[test]
fn unknown_tz_is_rejected() {
    assert!(parse_tz("Mars/Olympus_Mons").is_err());
    assert!(parse_tz("").is_err());
}

#[test]
fn days_open_up_to_today() {
    assert!(is_open(3, 3));
    assert!(is_open(1, 3));
    assert!(!is_open(4, 3));
}

#[test]
fn on_time_window_ends_at_the_next_local_midnight() {
    let new_york = parse_tz("America/New_York").unwrap();
    let london = parse_tz("Europe/London").unwrap();
    assert_eq!(
        on_time_until(date(2026, 11, 20), 1, new_york),
        Utc.with_ymd_and_hms(2026, 11, 21, 5, 0, 0).unwrap()
    );
    assert_eq!(
        on_time_until(date(2026, 11, 20), 7, london),
        Utc.with_ymd_and_hms(2026, 11, 27, 0, 0, 0).unwrap()
    );
}
