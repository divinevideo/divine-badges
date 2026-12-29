use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::awards::AwardDefinition;
use crate::engagement::AutomatedCampaign;
use crate::error::AppError;
use crate::models::{AwardRun, BadgeDefinitionRecord, DiscordDeliveryClaim, DivinerCandidate};
use crate::nostr::{DefinitionPublishResult, SignedNostrEvent};
use crate::quests::model::{Completion, DayUnlock, QuestAccount, ScheduleEntry};

#[async_trait(?Send)]
pub trait AwardRepository {
    async fn insert_badge_definition_seed(
        &self,
        record: &BadgeDefinitionRecord,
    ) -> Result<(), AppError>;
    async fn load_badge_definition(
        &self,
        award_slug: &str,
    ) -> Result<Option<BadgeDefinitionRecord>, AppError>;
    async fn save_badge_definition(&self, record: &BadgeDefinitionRecord) -> Result<(), AppError>;
    async fn upsert_award_run(&self, run: AwardRun) -> Result<AwardRun, AppError>;
    async fn claim_winner(&self, proposed: &AwardRun) -> Result<AwardRun, AppError>;
    async fn claim_prepared_award(
        &self,
        award_slug: &str,
        period_key: &str,
        proposed: &SignedNostrEvent,
    ) -> Result<AwardRun, AppError>;
    async fn load_recent_completed_runs(
        &self,
        award_slug: &str,
        limit: usize,
    ) -> Result<Vec<AwardRun>, AppError>;
    async fn load_completed_run_for_period(
        &self,
        award_slug: &str,
        period_key: &str,
    ) -> Result<Option<AwardRun>, AppError>;
    async fn record_reel_mp4_url(
        &self,
        award_slug: &str,
        period_key: &str,
        reel_mp4_url: &str,
    ) -> Result<bool, AppError>;
    async fn mark_fetch_failed(
        &self,
        award_slug: &str,
        period_key: &str,
        error_message: &str,
    ) -> Result<AwardRun, AppError>;
    async fn mark_definition_failed(
        &self,
        award_slug: &str,
        period_key: &str,
        error_message: &str,
    ) -> Result<AwardRun, AppError>;
    async fn mark_preparation_failed(
        &self,
        award_slug: &str,
        period_key: &str,
        error_message: &str,
    ) -> Result<AwardRun, AppError>;
    async fn mark_award_failed(
        &self,
        award_slug: &str,
        period_key: &str,
        error_message: &str,
    ) -> Result<AwardRun, AppError>;
    async fn mark_awarded(
        &self,
        award_slug: &str,
        period_key: &str,
        award_event_id: &str,
    ) -> Result<AwardRun, AppError>;
    async fn claim_discord_delivery(
        &self,
        award_slug: &str,
        period_key: &str,
        claim_token: &str,
        now: DateTime<Utc>,
        lease_expires_at: DateTime<Utc>,
    ) -> Result<DiscordDeliveryClaim, AppError>;
    async fn mark_discord_pending(
        &self,
        award_slug: &str,
        period_key: &str,
        claim_token: &str,
        error_message: &str,
    ) -> Result<AwardRun, AppError>;
    async fn mark_completed(
        &self,
        award_slug: &str,
        period_key: &str,
        claim_token: &str,
    ) -> Result<AwardRun, AppError>;
    async fn mark_skipped_inactive(
        &self,
        award_slug: &str,
        period_key: &str,
    ) -> Result<AwardRun, AppError>;
    async fn claim_push_notification(
        &self,
        award_slug: &str,
        period_key: &str,
        now: DateTime<Utc>,
    ) -> Result<bool, AppError>;
    /// Claim the one-shot digest for a UTC day, recording how many creators
    /// it goes to. True only on the tick that first claims it.
    async fn claim_digest_notification(
        &self,
        period_key: &str,
        now: DateTime<Utc>,
        recipient_count: usize,
    ) -> Result<bool, AppError>;
    /// Whether the UTC day's digest has already been sent.
    ///
    /// The claim above is what makes the send once-only. This read exists so
    /// the later ticks of the same day can skip the stats walk instead of
    /// paying for it and then discarding the result.
    async fn digest_already_notified(&self, period_key: &str) -> Result<bool, AppError>;
    /// Give back a digest claim whose campaign was not created, so a later
    /// tick of the same day can send it.
    async fn release_digest_notification(
        &self,
        period_key: &str,
        claimed_at: DateTime<Utc>,
    ) -> Result<(), AppError>;
    async fn release_push_notification(
        &self,
        award_slug: &str,
        period_key: &str,
        claimed_at: DateTime<Utc>,
    ) -> Result<(), AppError>;
}

#[async_trait(?Send)]
pub trait DivinerCandidatesClient {
    async fn ranked_candidates(
        &self,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        candidate_window: usize,
    ) -> Result<Vec<DivinerCandidate>, AppError>;
}

/// One page of pre-aggregated per-creator stats for a closed UTC period.
///
/// `after` is the previous response's `next_after`, or the empty string for
/// the first page. The endpoint's cursor is an exclusive pubkey keyset, so a
/// creator inserted mid-walk cannot shift the window.
#[async_trait(?Send)]
pub trait CreatorPeriodStatsClient {
    async fn stats_page(
        &self,
        period_key: &str,
        limit: usize,
        after: &str,
    ) -> Result<crate::digest::CreatorPeriodStatsResponse, AppError>;
}

#[async_trait(?Send)]
pub trait PeriodTopVideosClient {
    async fn top_videos_for_period(
        &self,
        author_pubkey: &str,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        limit: usize,
    ) -> Result<Vec<crate::divine_api::PeriodVideoThumb>, AppError>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowcasePublicationRecord {
    pub showcase_key: String,
    pub year_definition_event_id: Option<String>,
    #[serde(skip_serializing)]
    pub prepared_year_award_event: Option<String>,
    pub year_award_event_id: Option<String>,
    pub top10_definition_event_id: Option<String>,
    #[serde(skip_serializing)]
    pub prepared_top10_award_event: Option<String>,
    pub top10_award_event_id: Option<String>,
    pub discord_sent_at: Option<String>,
    pub winner_push_sent_at: Option<String>,
    pub broadcast_push_sent_at: Option<String>,
}

#[async_trait(?Send)]
pub trait ShowcaseRepository {
    async fn load_or_create_publication(
        &self,
        showcase_key: &str,
        now: DateTime<Utc>,
    ) -> Result<ShowcasePublicationRecord, AppError>;

    async fn record_year_definition(
        &self,
        showcase_key: &str,
        event_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), AppError>;

    async fn claim_prepared_year_award(
        &self,
        showcase_key: &str,
        event: &SignedNostrEvent,
        now: DateTime<Utc>,
    ) -> Result<ShowcasePublicationRecord, AppError>;

    async fn record_year_award(
        &self,
        showcase_key: &str,
        event_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), AppError>;

    async fn record_top10_definition(
        &self,
        showcase_key: &str,
        event_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), AppError>;

    async fn claim_prepared_top10_award(
        &self,
        showcase_key: &str,
        event: &SignedNostrEvent,
        now: DateTime<Utc>,
    ) -> Result<ShowcasePublicationRecord, AppError>;

    async fn record_top10_award(
        &self,
        showcase_key: &str,
        event_id: &str,
        now: DateTime<Utc>,
    ) -> Result<(), AppError>;

    async fn record_discord_sent(
        &self,
        showcase_key: &str,
        sent_at: DateTime<Utc>,
    ) -> Result<(), AppError>;

    async fn record_winner_push_sent(
        &self,
        showcase_key: &str,
        sent_at: DateTime<Utc>,
    ) -> Result<(), AppError>;

    async fn record_broadcast_push_sent(
        &self,
        showcase_key: &str,
        sent_at: DateTime<Utc>,
    ) -> Result<(), AppError>;
}

#[async_trait(?Send)]
pub trait BadgePublisher {
    async fn publish_definition(
        &self,
        award: &AwardDefinition,
        image_url: &str,
        thumb_url: &str,
    ) -> Result<DefinitionPublishResult, AppError>;

    fn prepare_award(
        &self,
        badge_coordinate: &str,
        winner_pubkey: &str,
        period_key: &str,
    ) -> Result<SignedNostrEvent, AppError>;

    async fn publish_prepared_award(&self, event: &SignedNostrEvent) -> Result<String, AppError>;

    fn prepare_multi_award(
        &self,
        badge_coordinate: &str,
        winner_pubkeys: &[&str],
        period_key: &str,
    ) -> Result<SignedNostrEvent, AppError>;
}

#[async_trait(?Send)]
pub trait DiscordClient {
    async fn post_message(
        &self,
        message: &str,
        timeout: std::time::Duration,
    ) -> Result<(), AppError>;
}

#[async_trait(?Send)]
pub trait CampaignClient {
    async fn create_campaign(&self, campaign: &AutomatedCampaign) -> Result<(), AppError>;
}

/// Storage for 30 Days of Divine enrollment, schedule and completions.
#[async_trait(?Send)]
pub trait QuestRepository {
    async fn load_account(&self, pubkey: &str) -> Result<Option<QuestAccount>, AppError>;
    /// Insert the account unless a row exists, then return the stored row,
    /// which is the other request's row when two first requests race.
    async fn insert_account_if_absent(
        &self,
        account: &QuestAccount,
    ) -> Result<QuestAccount, AppError>;
    /// Atomically save the zone, day and newly observed cutoffs. Returns false
    /// if another request changed the zone or day since the account was read.
    async fn save_calendar(
        &self,
        account: &QuestAccount,
        tz: &str,
        max_day: u8,
        unlocks: &[DayUnlock],
    ) -> Result<bool, AppError>;
    /// False when a withdrawal prevents this opt-in. Use the server time
    /// at NIP-98 verification, independent of the device clock and write time.
    async fn set_featuring(
        &self,
        pubkey: &str,
        opt_in: bool,
        received_at: DateTime<Utc>,
    ) -> Result<bool, AppError>;
    async fn load_schedule(&self) -> Result<Vec<ScheduleEntry>, AppError>;
    async fn load_completions(&self, pubkey: &str) -> Result<Vec<Completion>, AppError>;
    /// True when this call wrote the completion.
    async fn insert_completion_if_absent(
        &self,
        pubkey: &str,
        completion: &Completion,
    ) -> Result<bool, AppError>;
    async fn load_unlocks(&self, pubkey: &str) -> Result<Vec<DayUnlock>, AppError>;
}

/// Whether the relay holds an event by an account from before a cutoff.
/// Used to tell new accounts from existing ones.
#[async_trait(?Send)]
pub trait EarliestEventLookup {
    async fn has_event_before(&self, pubkey: &str, before: DateTime<Utc>)
        -> Result<bool, AppError>;
}

/// Whether an account gets the protected (minor) quest schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protection {
    Protected,
    NotProtected,
    /// No signal: no Keycast row, or no adapter configured.
    Unknown,
}

#[async_trait(?Send)]
pub trait AccountProtection {
    async fn protection(&self, pubkey: &str) -> Result<Protection, AppError>;
}
