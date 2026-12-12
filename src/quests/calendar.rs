//! Quest day arithmetic. Days follow local calendar dates, not 24-hour blocks.

use chrono::{DateTime, Duration, LocalResult, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use thiserror::Error;

/// The last day number `today` can report; the deadline is the start of day 46.
pub const MAX_DAY: u8 = 45;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum CalendarError {
    #[error("unknown IANA time zone: {0}")]
    UnknownTimeZone(String),
}

pub fn parse_tz(value: &str) -> Result<Tz, CalendarError> {
    value
        .parse::<Tz>()
        .map_err(|_| CalendarError::UnknownTimeZone(value.to_string()))
}

/// The join date (day 1) and the deadline (start of local day 46) for an
/// account enrolling at `now` in `tz`.
pub fn join(now: DateTime<Utc>, tz: Tz) -> (NaiveDate, DateTime<Utc>) {
    let join_date = now.with_timezone(&tz).date_naive();
    let deadline_date = join_date + Duration::days(i64::from(MAX_DAY));
    (join_date, start_of_local_day(deadline_date, tz))
}

/// The current day number: the local calendar distance from the join date,
/// never lower than `stored_max` and capped at 45.
pub fn today(now: DateTime<Utc>, tz: Tz, join_date: NaiveDate, stored_max: u8) -> u8 {
    let elapsed = (now.with_timezone(&tz).date_naive() - join_date).num_days() + 1;
    let local = elapsed.clamp(1, i64::from(MAX_DAY)) as u8;
    local.max(stored_max).min(MAX_DAY)
}

pub fn is_open(day: u8, today: u8) -> bool {
    day <= today
}

/// When `day`'s on-time window closes if it unlocks in `tz`: the start of the
/// local date after it.
pub fn on_time_until(join_date: NaiveDate, day: u8, tz: Tz) -> DateTime<Utc> {
    start_of_local_day(join_date + Duration::days(i64::from(day)), tz)
}

/// Local midnight, or the earliest valid instant after it when a DST jump
/// skips midnight.
fn start_of_local_day(date: NaiveDate, tz: Tz) -> DateTime<Utc> {
    let mut candidate = date.and_time(NaiveTime::MIN);
    loop {
        match tz.from_local_datetime(&candidate) {
            LocalResult::Single(instant) => return instant.with_timezone(&Utc),
            LocalResult::Ambiguous(earliest, _) => return earliest.with_timezone(&Utc),
            // Gaps are at most a few hours; step a minute at a time.
            LocalResult::None => candidate += Duration::minutes(1),
        }
    }
}
