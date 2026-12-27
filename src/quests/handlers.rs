//! The quest use cases behind each endpoint.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::Value;
use thiserror::Error;

use crate::ports::{AccountProtection, EarliestEventLookup, QuestRepository};
use chrono_tz::Tz;

use crate::quests::calendar::{is_open, on_time_until, parse_tz, today};
use crate::quests::enrollment::{enroll_or_load, schedule_variant};
use crate::quests::model::{Cohort, Completion, Confirmation, DayUnlock, QuestAccount};
use crate::quests::progress::{assigned_entry, build_progress, is_finished, QUEST_DAYS};

pub struct QuestDeps<'a> {
    pub repo: &'a dyn QuestRepository,
    pub lookup: &'a dyn EarliestEventLookup,
    pub protection: &'a dyn AccountProtection,
    pub holdout_percent: u8,
}

#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum QuestError {
    #[error("the request body or parameters are invalid")]
    InvalidRequest,
    #[error("that day has not unlocked")]
    QuestLocked,
    #[error("the 45-day window has closed")]
    DeadlinePassed,
    #[error("that quest is not confirmed by an app report")]
    NotAppReportable,
    #[error("the account has not finished all 30 quests")]
    NotFinished,
    #[error("recent withdrawal, wait two minutes and confirm a new opt-in")]
    FeaturingConflict,
    #[error("the quest service is temporarily unavailable")]
    Unavailable,
}

impl QuestError {
    pub fn status(&self) -> u16 {
        match self {
            Self::InvalidRequest => 400,
            Self::NotFinished => 403,
            Self::QuestLocked | Self::FeaturingConflict => 409,
            Self::DeadlinePassed => 410,
            Self::NotAppReportable => 422,
            Self::Unavailable => 503,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::NotFinished => "not_finished",
            Self::FeaturingConflict => "featuring_conflict",
            Self::QuestLocked => "quest_locked",
            Self::DeadlinePassed => "deadline_passed",
            Self::NotAppReportable => "not_app_reportable",
            Self::Unavailable => "unavailable",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct ReportBody {
    quest_id: String,
    day: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct FeaturingBody {
    opt_in: bool,
}

fn parse_object<'a, T: Deserialize<'a>>(body: &'a [u8]) -> Result<T, QuestError> {
    // Serde also accepts positional arrays for structs. The API takes objects.
    if body
        .iter()
        .copied()
        .find(|byte| !byte.is_ascii_whitespace())
        != Some(b'{')
    {
        return Err(QuestError::InvalidRequest);
    }
    serde_json::from_slice(body).map_err(|_| QuestError::InvalidRequest)
}

/// `GET /progress`: enroll on first call, save the zone, and build the body.
pub async fn get_progress(
    deps: &QuestDeps<'_>,
    pubkey: &str,
    tz: &str,
    now: DateTime<Utc>,
) -> Result<Value, QuestError> {
    let zone = parse_tz(tz).map_err(|_| QuestError::InvalidRequest)?;
    let account = enroll_or_load(
        deps.repo,
        deps.lookup,
        pubkey,
        zone,
        now,
        deps.holdout_percent,
    )
    .await
    .map_err(unavailable("progress"))?;
    if account.cohort != Cohort::Quest {
        return build_progress(
            &account,
            &[],
            crate::quests::model::Variant::Standard,
            &[],
            1,
            now,
        )
        .ok_or(QuestError::Unavailable);
    }
    let account = advance(deps, account, Some(zone), now).await?;
    respond(deps, &account, now).await
}

/// `POST /reports`: record an app-confirmed quest as done.
pub async fn post_report(
    deps: &QuestDeps<'_>,
    pubkey: &str,
    body: &[u8],
    now: DateTime<Utc>,
) -> Result<Value, QuestError> {
    let report: ReportBody = parse_object(body)?;
    if !(1..=QUEST_DAYS).contains(&report.day) {
        return Err(QuestError::InvalidRequest);
    }
    let account = load_quest_account(deps, pubkey).await?;
    let account = advance(deps, account, None, now).await?;
    let completions = deps
        .repo
        .load_completions(pubkey)
        .await
        .map_err(unavailable("report completions read"))?;
    if completions
        .iter()
        .any(|done| done.day == report.day && done.quest_id == report.quest_id)
    {
        return respond(deps, &account, now).await;
    }
    let schedule = deps
        .repo
        .load_schedule()
        .await
        .map_err(unavailable("report schedule read"))?;
    let variant = schedule_variant(deps.protection, pubkey).await;
    let entry = assigned_entry(&schedule, report.day, variant)
        .filter(|entry| entry.quest_id == report.quest_id)
        .ok_or(QuestError::InvalidRequest)?;
    if entry.confirmation != Confirmation::App {
        return Err(QuestError::NotAppReportable);
    }
    if now >= account.deadline {
        return Err(QuestError::DeadlinePassed);
    }
    if !is_open(report.day, account.max_day) {
        return Err(QuestError::QuestLocked);
    }
    let cutoff = deps
        .repo
        .load_unlocks(pubkey)
        .await
        .map_err(unavailable("report cutoff read"))?
        .into_iter()
        .find(|unlock| unlock.day == report.day)
        .ok_or_else(|| unavailable_because("report", "no cutoff stored for an unlocked day"))?;
    let completion = Completion {
        day: report.day,
        quest_id: report.quest_id,
        source: Confirmation::App,
        on_time: now < cutoff.on_time_until,
        completed_at: now,
    };
    deps.repo
        .insert_completion_if_absent(pubkey, &completion)
        .await
        .map_err(unavailable("report write"))?;
    respond(deps, &account, now).await
}

/// `PUT /featuring`: save a finisher's New Diviners choice.
pub async fn put_featuring(
    deps: &QuestDeps<'_>,
    pubkey: &str,
    body: &[u8],
    received_at: DateTime<Utc>,
) -> Result<(), QuestError> {
    let choice: FeaturingBody = parse_object(body)?;
    let account = load_quest_account(deps, pubkey)
        .await
        .map_err(|error| match error {
            QuestError::QuestLocked => QuestError::NotFinished,
            other => other,
        })?;
    let completions = deps
        .repo
        .load_completions(&account.pubkey)
        .await
        .map_err(unavailable("featuring completions read"))?;
    if !is_finished(&completions) {
        return Err(QuestError::NotFinished);
    }
    let saved = deps
        .repo
        .set_featuring(pubkey, choice.opt_in, received_at)
        .await
        .map_err(unavailable("featuring write"))?;
    match (saved, choice.opt_in) {
        (true, _) => Ok(()),
        (false, true) => Err(QuestError::FeaturingConflict),
        (false, false) => Err(unavailable_because(
            "featuring withdrawal",
            "no account updated",
        )),
    }
}

/// Record days unlocked in the stored zone before applying a new zone. A day
/// can have unlocked since the last request, even if it has no saved row yet.
async fn advance(
    deps: &QuestDeps<'_>,
    mut account: QuestAccount,
    requested_zone: Option<Tz>,
    now: DateTime<Utc>,
) -> Result<QuestAccount, QuestError> {
    for _ in 0..3 {
        let previous_zone = parse_tz(&account.tz)
            .map_err(|_| unavailable_because("calendar", "the stored zone is not an IANA zone"))?;
        let previous_day = today(now, previous_zone, account.join_date, account.max_day);
        let zone = requested_zone.unwrap_or(previous_zone);
        let current = today(now, zone, account.join_date, previous_day);
        let stored = deps
            .repo
            .load_unlocks(&account.pubkey)
            .await
            .map_err(unavailable("calendar cutoffs read"))?;
        let enroll_zone = parse_tz(&account.enroll_tz).map_err(|_| {
            unavailable_because("calendar", "the enrollment zone is not an IANA zone")
        })?;
        let unlocks: Vec<_> = (1..=current.min(QUEST_DAYS))
            .filter(|day| !stored.iter().any(|unlock| unlock.day == *day))
            .map(|day| {
                let unlock_zone = match day {
                    1 => enroll_zone,
                    day if day <= previous_day => previous_zone,
                    _ => zone,
                };
                DayUnlock {
                    day,
                    on_time_until: on_time_until(account.join_date, day, unlock_zone),
                }
            })
            .collect();

        if current == account.max_day && zone == previous_zone && unlocks.is_empty() {
            return Ok(account);
        }
        if deps
            .repo
            .save_calendar(&account, zone.name(), current, &unlocks)
            .await
            .map_err(unavailable("calendar write"))?
        {
            account.tz = zone.name().to_string();
            account.max_day = current;
            return Ok(account);
        }

        // A concurrent request changed the calendar. Recompute using the zone
        // and cutoffs it stored before attempting another update.
        account = load_quest_account(deps, &account.pubkey).await?;
    }
    Err(unavailable_because(
        "calendar",
        "concurrent updates kept changing the calendar",
    ))
}

/// An enrolled account in the quest cohort. Holdout, not-eligible and
/// never-enrolled accounts have no unlocked days.
async fn load_quest_account(
    deps: &QuestDeps<'_>,
    pubkey: &str,
) -> Result<QuestAccount, QuestError> {
    match deps.repo.load_account(pubkey).await {
        Ok(Some(account)) if account.cohort == Cohort::Quest => Ok(account),
        Ok(_) => Err(QuestError::QuestLocked),
        Err(error) => Err(unavailable("account read")(error)),
    }
}

async fn respond(
    deps: &QuestDeps<'_>,
    account: &QuestAccount,
    now: DateTime<Utc>,
) -> Result<Value, QuestError> {
    let stored = deps
        .repo
        .load_account(&account.pubkey)
        .await
        .map_err(unavailable("progress account read"))?
        .unwrap_or_else(|| account.clone());
    let schedule = deps
        .repo
        .load_schedule()
        .await
        .map_err(unavailable("progress schedule read"))?;
    let completions = deps
        .repo
        .load_completions(&account.pubkey)
        .await
        .map_err(unavailable("progress completions read"))?;
    let variant = schedule_variant(deps.protection, &account.pubkey).await;
    build_progress(
        &stored,
        &schedule,
        variant,
        &completions,
        stored.max_day.max(account.max_day),
        now,
    )
    .ok_or_else(|| unavailable_because("progress", "the schedule is missing a day"))
}

/// Map a storage, relay or stored-data failure to a 503 and log the cause.
/// `QuestError` carries no cause, so this log is the only record of why a
/// request was unavailable.
fn unavailable<E: std::fmt::Display>(context: &'static str) -> impl FnOnce(E) -> QuestError {
    move |error| unavailable_because(context, &error.to_string())
}

fn unavailable_because(context: &str, cause: &str) -> QuestError {
    log_unavailable(context, cause);
    QuestError::Unavailable
}

#[cfg(target_arch = "wasm32")]
fn log_unavailable(context: &str, cause: &str) {
    worker::console_error!("quest {} unavailable: {}", context, cause);
}

#[cfg(not(target_arch = "wasm32"))]
fn log_unavailable(_context: &str, _cause: &str) {}
