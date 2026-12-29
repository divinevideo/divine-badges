use std::collections::HashSet;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::error::AppError;
use crate::models::{AwardRun, BadgeDefinitionRecord, DiscordDeliveryClaim};
use crate::nostr::SignedNostrEvent;
use crate::ports::AwardRepository;

const EMBEDDED_HISTORICAL_AWARDS_JSON: &str = include_str!("../data/historical_awards.json");

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HistoricalAwardEntry {
    pub period_key: String,
    pub winner_pubkey: String,
    #[serde(default)]
    pub winner_display_name: Option<String>,
    #[serde(default)]
    pub winner_name: Option<String>,
    #[serde(default)]
    pub winner_nip05: Option<String>,
    #[serde(default)]
    pub winner_picture: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct HistoricalAwardsArchive {
    pub diviner_of_the_day: Vec<HistoricalAwardEntry>,
    pub diviner_of_the_week: Vec<HistoricalAwardEntry>,
    pub diviner_of_the_month: Vec<HistoricalAwardEntry>,
}

pub fn embedded_historical_awards() -> Result<HistoricalAwardsArchive, AppError> {
    serde_json::from_str(EMBEDDED_HISTORICAL_AWARDS_JSON)
        .map_err(|err| AppError::Config(format!("invalid historical awards JSON: {err}")))
}

pub fn historical_runs_for_slug(award_slug: &str) -> Vec<AwardRun> {
    let Ok(archive) = embedded_historical_awards() else {
        return Vec::new();
    };
    let (period_type, entries) = match award_slug {
        "diviner_of_the_day" => ("daily", archive.diviner_of_the_day),
        "diviner_of_the_week" => ("weekly", archive.diviner_of_the_week),
        "diviner_of_the_month" => ("monthly", archive.diviner_of_the_month),
        _ => return Vec::new(),
    };

    entries
        .into_iter()
        .map(|entry| {
            let mut run = AwardRun::completed(award_slug, &entry.period_key, period_type, "");
            run.award_event_id = None;
            run.winner_pubkey = Some(entry.winner_pubkey);
            run.winner_display_name = entry.winner_display_name;
            run.winner_name = entry.winner_name;
            run.winner_nip05 = entry.winner_nip05;
            run.winner_picture = entry.winner_picture;
            run
        })
        .collect()
}

/// Merge live D1 award runs with pre-launch historical backfill runs.
/// D1 runs always take precedence on duplicate `period_key`s, and the merged
/// list is ordered by `period_key DESC` and capped at `limit`.
pub fn merge_completed_runs(
    d1_runs: Vec<AwardRun>,
    historical_runs: Vec<AwardRun>,
    limit: usize,
) -> Vec<AwardRun> {
    let mut seen_periods: HashSet<String> = HashSet::with_capacity(d1_runs.len());
    let mut merged = Vec::with_capacity(d1_runs.len() + historical_runs.len());

    for run in d1_runs {
        if seen_periods.insert(run.period_key.clone()) {
            merged.push(run);
        }
    }
    for run in historical_runs {
        if seen_periods.insert(run.period_key.clone()) {
            merged.push(run);
        }
    }

    merged.sort_by(|a, b| b.period_key.cmp(&a.period_key));
    merged.truncate(limit);
    merged
}

/// Read-only landing-page wrapper around an `AwardRepository` that merges
/// live completed D1 runs with the embedded pre-badge historical archive
/// (back to Divine's Nov 13, 2025 launch) without altering scheduled cron runs.
pub struct HistoricalAwardRepository<R> {
    inner: R,
}

impl<R> HistoricalAwardRepository<R> {
    pub fn new(inner: R) -> Self {
        Self { inner }
    }
}

#[async_trait(?Send)]
impl<R: AwardRepository> AwardRepository for HistoricalAwardRepository<R> {
    async fn insert_badge_definition_seed(
        &self,
        record: &BadgeDefinitionRecord,
    ) -> Result<(), AppError> {
        self.inner.insert_badge_definition_seed(record).await
    }

    async fn load_badge_definition(
        &self,
        award_slug: &str,
    ) -> Result<Option<BadgeDefinitionRecord>, AppError> {
        self.inner.load_badge_definition(award_slug).await
    }

    async fn save_badge_definition(&self, record: &BadgeDefinitionRecord) -> Result<(), AppError> {
        self.inner.save_badge_definition(record).await
    }

    async fn upsert_award_run(&self, run: AwardRun) -> Result<AwardRun, AppError> {
        self.inner.upsert_award_run(run).await
    }

    async fn claim_winner(&self, proposed: &AwardRun) -> Result<AwardRun, AppError> {
        self.inner.claim_winner(proposed).await
    }

    async fn claim_prepared_award(
        &self,
        award_slug: &str,
        period_key: &str,
        proposed: &SignedNostrEvent,
    ) -> Result<AwardRun, AppError> {
        self.inner
            .claim_prepared_award(award_slug, period_key, proposed)
            .await
    }

    async fn load_recent_completed_runs(
        &self,
        award_slug: &str,
        limit: usize,
    ) -> Result<Vec<AwardRun>, AppError> {
        let d1_runs = self
            .inner
            .load_recent_completed_runs(award_slug, limit)
            .await?;
        let historical = historical_runs_for_slug(award_slug);
        Ok(merge_completed_runs(d1_runs, historical, limit))
    }

    async fn load_completed_run_for_period(
        &self,
        award_slug: &str,
        period_key: &str,
    ) -> Result<Option<AwardRun>, AppError> {
        if let Some(run) = self
            .inner
            .load_completed_run_for_period(award_slug, period_key)
            .await?
        {
            return Ok(Some(run));
        }
        Ok(historical_runs_for_slug(award_slug)
            .into_iter()
            .find(|run| run.period_key == period_key))
    }

    async fn record_reel_mp4_url(
        &self,
        award_slug: &str,
        period_key: &str,
        reel_mp4_url: &str,
    ) -> Result<bool, AppError> {
        self.inner
            .record_reel_mp4_url(award_slug, period_key, reel_mp4_url)
            .await
    }

    async fn mark_fetch_failed(
        &self,
        award_slug: &str,
        period_key: &str,
        error_message: &str,
    ) -> Result<AwardRun, AppError> {
        self.inner
            .mark_fetch_failed(award_slug, period_key, error_message)
            .await
    }

    async fn mark_definition_failed(
        &self,
        award_slug: &str,
        period_key: &str,
        error_message: &str,
    ) -> Result<AwardRun, AppError> {
        self.inner
            .mark_definition_failed(award_slug, period_key, error_message)
            .await
    }

    async fn mark_preparation_failed(
        &self,
        award_slug: &str,
        period_key: &str,
        error_message: &str,
    ) -> Result<AwardRun, AppError> {
        self.inner
            .mark_preparation_failed(award_slug, period_key, error_message)
            .await
    }

    async fn mark_award_failed(
        &self,
        award_slug: &str,
        period_key: &str,
        error_message: &str,
    ) -> Result<AwardRun, AppError> {
        self.inner
            .mark_award_failed(award_slug, period_key, error_message)
            .await
    }

    async fn mark_awarded(
        &self,
        award_slug: &str,
        period_key: &str,
        award_event_id: &str,
    ) -> Result<AwardRun, AppError> {
        self.inner
            .mark_awarded(award_slug, period_key, award_event_id)
            .await
    }

    async fn claim_discord_delivery(
        &self,
        award_slug: &str,
        period_key: &str,
        claim_token: &str,
        now: DateTime<Utc>,
        lease_expires_at: DateTime<Utc>,
    ) -> Result<DiscordDeliveryClaim, AppError> {
        self.inner
            .claim_discord_delivery(award_slug, period_key, claim_token, now, lease_expires_at)
            .await
    }

    async fn mark_discord_pending(
        &self,
        award_slug: &str,
        period_key: &str,
        claim_token: &str,
        error_message: &str,
    ) -> Result<AwardRun, AppError> {
        self.inner
            .mark_discord_pending(award_slug, period_key, claim_token, error_message)
            .await
    }

    async fn mark_completed(
        &self,
        award_slug: &str,
        period_key: &str,
        claim_token: &str,
    ) -> Result<AwardRun, AppError> {
        self.inner
            .mark_completed(award_slug, period_key, claim_token)
            .await
    }

    async fn mark_skipped_inactive(
        &self,
        award_slug: &str,
        period_key: &str,
    ) -> Result<AwardRun, AppError> {
        self.inner
            .mark_skipped_inactive(award_slug, period_key)
            .await
    }

    async fn claim_push_notification(
        &self,
        award_slug: &str,
        period_key: &str,
        now: DateTime<Utc>,
    ) -> Result<bool, AppError> {
        self.inner
            .claim_push_notification(award_slug, period_key, now)
            .await
    }

    async fn claim_digest_notification(
        &self,
        period_key: &str,
        now: DateTime<Utc>,
        recipient_count: usize,
    ) -> Result<bool, AppError> {
        self.inner
            .claim_digest_notification(period_key, now, recipient_count)
            .await
    }

    async fn digest_already_notified(&self, period_key: &str) -> Result<bool, AppError> {
        self.inner.digest_already_notified(period_key).await
    }

    async fn release_digest_notification(
        &self,
        period_key: &str,
        claimed_at: DateTime<Utc>,
    ) -> Result<(), AppError> {
        self.inner
            .release_digest_notification(period_key, claimed_at)
            .await
    }

    async fn release_push_notification(
        &self,
        award_slug: &str,
        period_key: &str,
        claimed_at: DateTime<Utc>,
    ) -> Result<(), AppError> {
        self.inner
            .release_push_notification(award_slug, period_key, claimed_at)
            .await
    }
}
