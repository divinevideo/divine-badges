//! Builds the progress body defined by the contract.

use chrono::{DateTime, Utc};
use serde_json::{json, Map, Value};

use crate::quests::calendar::is_open;
use crate::quests::model::{
    format_timestamp, Cohort, Completion, QuestAccount, ScheduleEntry, Variant,
};

pub const PROGRESS_VERSION: u8 = 1;
pub const QUEST_DAYS: u8 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestStatus {
    Active,
    Completed,
    Expired,
    Holdout,
    NotEligible,
}

impl QuestStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Completed => "completed",
            Self::Expired => "expired",
            Self::Holdout => "holdout",
            Self::NotEligible => "not_eligible",
        }
    }
}

pub fn status(
    account: &QuestAccount,
    completions: &[Completion],
    now: DateTime<Utc>,
) -> QuestStatus {
    match account.cohort {
        Cohort::NotEligible => QuestStatus::NotEligible,
        Cohort::Holdout => QuestStatus::Holdout,
        Cohort::Quest if is_finished(completions) => QuestStatus::Completed,
        Cohort::Quest if now >= account.deadline => QuestStatus::Expired,
        Cohort::Quest => QuestStatus::Active,
    }
}

pub fn is_finished(completions: &[Completion]) -> bool {
    (1..=QUEST_DAYS).all(|day| completions.iter().any(|done| done.day == day))
}

/// The schedule entry assigned to `day` for `variant`: the variant's own row,
/// else the standard row.
pub fn assigned_entry(
    schedule: &[ScheduleEntry],
    day: u8,
    variant: Variant,
) -> Option<&ScheduleEntry> {
    let find = |wanted: Variant| {
        schedule
            .iter()
            .find(|entry| entry.day == day && entry.variant == wanted)
    };
    find(variant).or_else(|| find(Variant::Standard))
}

/// The entry a day is shown with. A done day keeps the quest it was completed
/// under, even if the account's schedule variant has changed since.
fn shown_entry<'a>(
    schedule: &'a [ScheduleEntry],
    day: u8,
    variant: Variant,
    completion: Option<&Completion>,
) -> Option<&'a ScheduleEntry> {
    completion
        .and_then(|done| {
            schedule
                .iter()
                .find(|entry| entry.day == day && entry.quest_id == done.quest_id)
        })
        .or_else(|| assigned_entry(schedule, day, variant))
}

pub fn build_progress(
    account: &QuestAccount,
    schedule: &[ScheduleEntry],
    variant: Variant,
    completions: &[Completion],
    today: u8,
    now: DateTime<Utc>,
) -> Option<Value> {
    let status = status(account, completions, now);
    let mut body = Map::new();
    body.insert("version".into(), json!(PROGRESS_VERSION));
    body.insert("status".into(), json!(status.as_str()));
    if matches!(status, QuestStatus::Holdout | QuestStatus::NotEligible) {
        return Some(Value::Object(body));
    }
    body.insert(
        "joinedAt".into(),
        json!(format_timestamp(account.joined_at)),
    );
    if status == QuestStatus::Active {
        body.insert("today".into(), json!(today));
    }
    body.insert("deadline".into(), json!(format_timestamp(account.deadline)));
    let days: Option<Vec<Value>> = (1..=QUEST_DAYS)
        .map(|day| {
            let completion = completions.iter().find(|done| done.day == day);
            let entry = shown_entry(schedule, day, variant, completion)?;
            Some(day_body(entry, completion, today))
        })
        .collect();
    body.insert("days".into(), Value::Array(days?));
    // Awards arrive with slice 3.
    body.insert("awards".into(), json!([]));
    body.insert("featuringOptIn".into(), json!(account.featuring_opt_in));
    Some(Value::Object(body))
}

fn day_body(entry: &ScheduleEntry, completion: Option<&Completion>, today: u8) -> Value {
    let state = match completion {
        Some(_) => "done",
        None if is_open(entry.day, today) => "open",
        None => "locked",
    };
    let quest_id = completion.map_or(entry.quest_id.as_str(), |done| done.quest_id.as_str());
    let mut day = Map::new();
    day.insert("day".into(), json!(entry.day));
    day.insert("questId".into(), json!(quest_id));
    day.insert("confirmation".into(), json!(entry.confirmation.as_str()));
    day.insert("state".into(), json!(state));
    day.insert(
        "onTime".into(),
        json!(completion.is_some_and(|done| done.on_time)),
    );
    day.insert(
        "completedAt".into(),
        completion.map_or(Value::Null, |done| {
            json!(format_timestamp(done.completed_at))
        }),
    );
    day.insert("params".into(), Value::Object(entry.params.clone()));
    if let Some(target) = entry.target {
        // Counting public activity arrives with slice 2.
        let current = if completion.is_some() { target } else { 0 };
        day.insert("current".into(), json!(current));
        day.insert("target".into(), json!(target));
    }
    Value::Object(day)
}
