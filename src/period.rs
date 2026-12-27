use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Utc, Weekday};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodTarget {
    pub kind: &'static str,
    pub key: String,
    pub start: DateTime<Utc>,
    pub end: DateTime<Utc>,
}

impl PeriodTarget {
    pub fn day(start: DateTime<Utc>, end: DateTime<Utc>) -> Self {
        Self {
            kind: "day",
            key: start.format("%F").to_string(),
            start,
            end,
        }
    }

    pub fn week(start: DateTime<Utc>, end: DateTime<Utc>) -> Self {
        Self {
            kind: "week",
            key: start.format("%G-W%V").to_string(),
            start,
            end,
        }
    }

    pub fn month(start: DateTime<Utc>, end: DateTime<Utc>) -> Self {
        Self {
            kind: "month",
            key: start.format("%Y-%m").to_string(),
            start,
            end,
        }
    }
}

pub fn closed_periods_for_tick(now: DateTime<Utc>) -> Vec<PeriodTarget> {
    let end = now.date_naive().and_time(NaiveTime::MIN).and_utc();
    let Some(day_start) = end.checked_sub_signed(Duration::days(1)) else {
        return Vec::new();
    };
    let mut result = vec![PeriodTarget::day(day_start, end)];

    if end.weekday().number_from_monday() == 1 {
        if let Some(week_start) = end.checked_sub_signed(Duration::weeks(1)) {
            result.push(PeriodTarget::week(week_start, end));
        }
    }

    if end.day() == 1 {
        let month_start = day_start.with_day(1);
        if let Some(month_start) = month_start {
            result.push(PeriodTarget::month(month_start, end));
        }
    }

    result
}

/// Convert a recorded Diviner award period key (`YYYY-MM-DD`, `YYYY-Www`, or
/// `YYYY-MM`) back into its exact end-exclusive UTC `[start, end)` bounds.
pub fn period_bounds_for_key(
    award_slug: &str,
    period_key: &str,
) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
    match award_slug {
        "diviner_of_the_day" => {
            let date = NaiveDate::parse_from_str(period_key, "%F").ok()?;
            let start = date.and_time(NaiveTime::MIN).and_utc();
            let end = start.checked_add_signed(Duration::days(1))?;
            Some((start, end))
        }
        "diviner_of_the_week" => {
            let (year_str, week_str) = period_key.split_once("-W")?;
            let year: i32 = year_str.parse().ok()?;
            let week: u32 = week_str.parse().ok()?;
            let monday = NaiveDate::from_isoywd_opt(year, week, Weekday::Mon)?;
            let start = monday.and_time(NaiveTime::MIN).and_utc();
            let end = start.checked_add_signed(Duration::weeks(1))?;
            Some((start, end))
        }
        "diviner_of_the_month" => {
            let (year_str, month_str) = period_key.split_once('-')?;
            let year: i32 = year_str.parse().ok()?;
            let month: u32 = month_str.parse().ok()?;
            let first = NaiveDate::from_ymd_opt(year, month, 1)?;
            let (next_year, next_month) = if month == 12 {
                (year.checked_add(1)?, 1)
            } else {
                (year, month + 1)
            };
            let next_first = NaiveDate::from_ymd_opt(next_year, next_month, 1)?;
            let start = first.and_time(NaiveTime::MIN).and_utc();
            let end = next_first.and_time(NaiveTime::MIN).and_utc();
            Some((start, end))
        }
        _ => None,
    }
}
