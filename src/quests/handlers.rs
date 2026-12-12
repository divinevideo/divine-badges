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
    #[error("the quest service is temporarily unavailable")]
    Unavailable,
}

impl QuestError {
    pub fn status(&self) -> u16 {
        match self {
            Self::InvalidRequest => 400,
            Self::NotFinished => 403,
            Self::QuestLocked => 409,
            Self::DeadlinePassed => 410,
            Self::NotAppReportable => 422,
            Self::Unavailable => 503,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::NotFinished => "not_finished",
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
    .map_err(|_| QuestError::Unavailable)?;
    if account.cohort != Cohort::Quest {
        return Ok(build_progress(
            &account,
            &[],
            crate::quests::model::Variant::Standard,
            &[],
            1,
            now,
        ));
    }
    let (current, _) = advance(deps, &account, zone, now).await?;
    respond(deps, &account, current, now).await
}

/// `POST /reports`: record an app-confirmed quest as done.
pub async fn post_report(
    deps: &QuestDeps<'_>,
    pubkey: &str,
    body: &[u8],
    now: DateTime<Utc>,
) -> Result<Value, QuestError> {
    let report: ReportBody =
        serde_json::from_slice(body).map_err(|_| QuestError::InvalidRequest)?;
    if !(1..=QUEST_DAYS).contains(&report.day) {
        return Err(QuestError::InvalidRequest);
    }
    let account = load_quest_account(deps, pubkey).await?;
    let zone = parse_tz(&account.tz).map_err(|_| QuestError::Unavailable)?;
    let (current, unlocks) = advance(deps, &account, zone, now).await?;
    let completions = deps
        .repo
        .load_completions(pubkey)
        .await
        .map_err(|_| QuestError::Unavailable)?;
    if completions
        .iter()
        .any(|done| done.day == report.day && done.quest_id == report.quest_id)
    {
        return respond(deps, &account, current, now).await;
    }
    let schedule = deps
        .repo
        .load_schedule()
        .await
        .map_err(|_| QuestError::Unavailable)?;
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
    if !is_open(report.day, current) {
        return Err(QuestError::QuestLocked);
    }
    let completion = Completion {
        day: report.day,
        quest_id: report.quest_id,
        source: Confirmation::App,
        on_time: unlocks
            .iter()
            .find(|unlock| unlock.day == report.day)
            .is_some_and(|unlock| now < unlock.on_time_until),
        completed_at: now,
    };
    deps.repo
        .insert_completion_if_absent(pubkey, &completion)
        .await
        .map_err(|_| QuestError::Unavailable)?;
    respond(deps, &account, current, now).await
}

/// `PUT /featuring`: save a finisher's New Diviners choice.
pub async fn put_featuring(
    deps: &QuestDeps<'_>,
    pubkey: &str,
    body: &[u8],
) -> Result<(), QuestError> {
    let choice: FeaturingBody =
        serde_json::from_slice(body).map_err(|_| QuestError::InvalidRequest)?;
    let account = load_quest_account(deps, pubkey)
        .await
        .map_err(|_| QuestError::NotFinished)?;
    let completions = deps
        .repo
        .load_completions(&account.pubkey)
        .await
        .map_err(|_| QuestError::Unavailable)?;
    if !is_finished(&completions) {
        return Err(QuestError::NotFinished);
    }
    deps.repo
        .set_featuring(pubkey, choice.opt_in)
        .await
        .map_err(|_| QuestError::Unavailable)
}

/// Bring the account up to `now` in `zone`: raise and save its day, save the
/// zone, and record the on-time cutoff of each day that has just unlocked.
/// Days already recorded keep the cutoff of the zone that unlocked them.
async fn advance(
    deps: &QuestDeps<'_>,
    account: &QuestAccount,
    zone: Tz,
    now: DateTime<Utc>,
) -> Result<(u8, Vec<DayUnlock>), QuestError> {
    let current = today(now, zone, account.join_date, account.max_day);
    if current != account.max_day || zone.name() != account.tz {
        deps.repo
            .update_tz_and_max_day(&account.pubkey, zone.name(), current)
            .await
            .map_err(|_| QuestError::Unavailable)?;
    }
    let mut unlocks = deps
        .repo
        .load_unlocks(&account.pubkey)
        .await
        .map_err(|_| QuestError::Unavailable)?;
    let new: Vec<DayUnlock> = (1..=current.min(QUEST_DAYS))
        .filter(|day| !unlocks.iter().any(|unlock| unlock.day == *day))
        .map(|day| DayUnlock {
            day,
            on_time_until: on_time_until(account.join_date, day, zone),
        })
        .collect();
    if !new.is_empty() {
        deps.repo
            .record_unlocks(&account.pubkey, &new)
            .await
            .map_err(|_| QuestError::Unavailable)?;
        unlocks.extend(new);
    }
    Ok((current, unlocks))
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
        Err(_) => Err(QuestError::Unavailable),
    }
}

async fn respond(
    deps: &QuestDeps<'_>,
    account: &QuestAccount,
    current: u8,
    now: DateTime<Utc>,
) -> Result<Value, QuestError> {
    let stored = deps
        .repo
        .load_account(&account.pubkey)
        .await
        .map_err(|_| QuestError::Unavailable)?
        .unwrap_or_else(|| account.clone());
    let schedule = deps
        .repo
        .load_schedule()
        .await
        .map_err(|_| QuestError::Unavailable)?;
    let completions = deps
        .repo
        .load_completions(&account.pubkey)
        .await
        .map_err(|_| QuestError::Unavailable)?;
    let variant = schedule_variant(deps.protection, &account.pubkey).await;
    Ok(build_progress(
        &stored,
        &schedule,
        variant,
        &completions,
        current,
        now,
    ))
}
