use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{Map, Value};

macro_rules! stored_enum {
    ($name:ident { $($variant:ident => $text:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum $name { $($variant),+ }

        impl $name {
            pub fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $text),+ }
            }

            pub fn parse(value: &str) -> Option<Self> {
                match value { $($text => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

stored_enum!(Cohort { Quest => "quest", Holdout => "holdout", NotEligible => "not_eligible" });
stored_enum!(Confirmation { Public => "public", App => "app", Referral => "referral" });
stored_enum!(Variant { Standard => "standard", Protected => "protected" });

/// One day's quest for one schedule variant.
#[derive(Debug, Clone, PartialEq)]
pub struct ScheduleEntry {
    pub day: u8,
    pub variant: Variant,
    pub quest_id: String,
    pub confirmation: Confirmation,
    pub target: Option<u32>,
    pub params: Map<String, Value>,
}

/// An account's enrollment. Created once, on the first progress request.
#[derive(Debug, Clone, PartialEq)]
pub struct QuestAccount {
    pub pubkey: String,
    pub cohort: Cohort,
    /// The most recent zone the app sent; drives future unlocks.
    pub tz: String,
    /// The zone at enrollment; fixes the join date and the deadline.
    pub enroll_tz: String,
    pub join_date: NaiveDate,
    pub joined_at: DateTime<Utc>,
    pub deadline: DateTime<Utc>,
    /// Running maximum of `today`, so a zone change never re-locks a day.
    pub max_day: u8,
    pub featuring_opt_in: bool,
}

/// A completed day. Written once per (account, day).
#[derive(Debug, Clone, PartialEq)]
pub struct Completion {
    pub day: u8,
    pub quest_id: String,
    pub source: Confirmation,
    pub on_time: bool,
    pub completed_at: DateTime<Utc>,
}

/// When a day's on-time window closes, fixed when the day unlocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DayUnlock {
    pub day: u8,
    pub on_time_until: DateTime<Utc>,
}

/// ISO-8601 UTC with a `Z` suffix and no fractional seconds.
pub fn format_timestamp(value: DateTime<Utc>) -> String {
    value.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}
