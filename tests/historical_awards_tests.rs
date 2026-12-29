use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use divine_badges::eligibility::is_diviner_award_excluded_creator;
use divine_badges::error::AppError;
use divine_badges::historical_awards::{
    embedded_historical_awards, historical_runs_for_slug, merge_completed_runs,
    HistoricalAwardEntry, HistoricalAwardRepository,
};
use divine_badges::models::{AwardRun, BadgeDefinitionRecord, DiscordDeliveryClaim};
use divine_badges::nostr::SignedNostrEvent;
use divine_badges::period::period_bounds_for_key;
use divine_badges::ports::AwardRepository;
use divine_badges::showcase_2026::DIVINE_HQ_PUBKEY;
use futures::executor::block_on;
use url::Url;

fn validate_entries(slug: &str, entries: &[HistoricalAwardEntry], min_key: &str, max_key: &str) {
    assert!(!entries.is_empty(), "{slug} archive must not be empty");
    let mut seen = HashSet::new();
    for window in entries.windows(2) {
        assert!(
            window[0].period_key > window[1].period_key,
            "{slug} entries must be strictly descending: {} vs {}",
            window[0].period_key,
            window[1].period_key
        );
    }
    for entry in entries {
        assert!(
            seen.insert(entry.period_key.as_str()),
            "duplicate period_key {} in {slug}",
            entry.period_key
        );
        assert!(
            entry.period_key.as_str() >= min_key && entry.period_key.as_str() <= max_key,
            "{slug} period_key {} out of expected backfill bounds {min_key}..={max_key}",
            entry.period_key
        );
        assert!(
            period_bounds_for_key(slug, &entry.period_key).is_some(),
            "{slug} period_key {} must parse cleanly",
            entry.period_key
        );
        assert_eq!(entry.winner_pubkey.len(), 64);
        assert!(entry
            .winner_pubkey
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        assert!(
            !is_diviner_award_excluded_creator(&entry.winner_pubkey),
            "excluded/hidden pubkey {} must not appear in {slug} archive",
            entry.winner_pubkey
        );
        assert!(
            !entry.winner_pubkey.eq_ignore_ascii_case(DIVINE_HQ_PUBKEY),
            "Divine HQ pubkey must not appear in {slug} archive"
        );
        if let Some(pic) = entry.winner_picture.as_deref() {
            let parsed = Url::parse(pic).expect("picture must be a valid URL");
            assert_eq!(parsed.scheme(), "https");
            assert!(parsed.host_str().is_some());
            assert!(parsed.username().is_empty());
            assert!(parsed.password().is_none());
        }
    }
}

#[test]
fn embedded_historical_awards_cover_launch_to_pre_badge_cutoff_and_are_valid() {
    let archive = embedded_historical_awards().expect("embedded historical archive should parse");

    validate_entries(
        "diviner_of_the_day",
        &archive.diviner_of_the_day,
        "2025-11-13",
        "2026-04-11",
    );
    validate_entries(
        "diviner_of_the_week",
        &archive.diviner_of_the_week,
        "2025-W46",
        "2026-W14",
    );
    validate_entries(
        "diviner_of_the_month",
        &archive.diviner_of_the_month,
        "2025-11",
        "2026-03",
    );

    assert_eq!(
        archive.diviner_of_the_day.last().unwrap().period_key,
        "2025-11-13"
    );
    assert_eq!(
        archive.diviner_of_the_week.last().unwrap().period_key,
        "2025-W46"
    );
    assert_eq!(
        archive.diviner_of_the_month.last().unwrap().period_key,
        "2025-11"
    );
    assert_eq!(archive.diviner_of_the_month.len(), 5);
}

#[test]
fn merge_completed_runs_prefers_d1_over_historical_and_orders_descending() {
    let mut d1_april = AwardRun::completed("diviner_of_the_month", "2026-04", "monthly", "evt-apr");
    d1_april.winner_display_name = Some("live-april".into());

    let mut d1_march = AwardRun::completed("diviner_of_the_month", "2026-03", "monthly", "evt-mar");
    d1_march.winner_display_name = Some("d1-override-march".into());

    let historical = historical_runs_for_slug("diviner_of_the_month");
    let merged = merge_completed_runs(vec![d1_april, d1_march], historical, 100);

    let keys: Vec<&str> = merged.iter().map(|r| r.period_key.as_str()).collect();
    assert_eq!(
        keys,
        vec!["2026-04", "2026-03", "2026-02", "2026-01", "2025-12", "2025-11"]
    );
    assert_eq!(
        merged[1].winner_display_name.as_deref(),
        Some("d1-override-march"),
        "D1 row must win over historical archive for the same period_key"
    );
}

struct PeriodStubRepo {
    runs: Mutex<HashMap<(String, String), AwardRun>>,
}

#[async_trait(?Send)]
impl AwardRepository for PeriodStubRepo {
    async fn insert_badge_definition_seed(
        &self,
        _: &BadgeDefinitionRecord,
    ) -> Result<(), AppError> {
        unimplemented!()
    }
    async fn load_badge_definition(
        &self,
        _: &str,
    ) -> Result<Option<BadgeDefinitionRecord>, AppError> {
        unimplemented!()
    }
    async fn save_badge_definition(&self, _: &BadgeDefinitionRecord) -> Result<(), AppError> {
        unimplemented!()
    }
    async fn upsert_award_run(&self, _: AwardRun) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn claim_winner(&self, _: &AwardRun) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn claim_prepared_award(
        &self,
        _: &str,
        _: &str,
        _: &SignedNostrEvent,
    ) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn load_recent_completed_runs(
        &self,
        _: &str,
        _: usize,
    ) -> Result<Vec<AwardRun>, AppError> {
        unimplemented!()
    }
    async fn load_completed_run_for_period(
        &self,
        award_slug: &str,
        period_key: &str,
    ) -> Result<Option<AwardRun>, AppError> {
        Ok(self
            .runs
            .lock()
            .unwrap()
            .get(&(award_slug.to_string(), period_key.to_string()))
            .cloned())
    }
    async fn record_reel_mp4_url(
        &self,
        award_slug: &str,
        period_key: &str,
        reel_mp4_url: &str,
    ) -> Result<bool, AppError> {
        let mut runs = self.runs.lock().unwrap();
        if let Some(run) = runs.get_mut(&(award_slug.to_string(), period_key.to_string())) {
            run.reel_mp4_url = Some(reel_mp4_url.to_string());
            return Ok(true);
        }
        Ok(false)
    }
    async fn mark_fetch_failed(&self, _: &str, _: &str, _: &str) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn mark_definition_failed(
        &self,
        _: &str,
        _: &str,
        _: &str,
    ) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn mark_preparation_failed(
        &self,
        _: &str,
        _: &str,
        _: &str,
    ) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn mark_award_failed(&self, _: &str, _: &str, _: &str) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn mark_awarded(&self, _: &str, _: &str, _: &str) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn claim_discord_delivery(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: DateTime<Utc>,
        _: DateTime<Utc>,
    ) -> Result<DiscordDeliveryClaim, AppError> {
        unimplemented!()
    }
    async fn mark_discord_pending(
        &self,
        _: &str,
        _: &str,
        _: &str,
        _: &str,
    ) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn mark_completed(&self, _: &str, _: &str, _: &str) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn mark_skipped_inactive(&self, _: &str, _: &str) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn claim_push_notification(
        &self,
        _: &str,
        _: &str,
        _: DateTime<Utc>,
    ) -> Result<bool, AppError> {
        unimplemented!()
    }
    async fn claim_digest_notification(
        &self,
        _: &str,
        _: DateTime<Utc>,
        _: usize,
    ) -> Result<bool, AppError> {
        unimplemented!()
    }
    async fn digest_already_notified(&self, _: &str) -> Result<bool, AppError> {
        unimplemented!()
    }
    async fn release_digest_notification(&self, _: &str, _: DateTime<Utc>) -> Result<(), AppError> {
        unimplemented!()
    }
    async fn release_push_notification(
        &self,
        _: &str,
        _: &str,
        _: DateTime<Utc>,
    ) -> Result<(), AppError> {
        unimplemented!()
    }
}

#[test]
fn historical_repository_load_completed_run_for_period_prefers_d1_and_falls_back_to_archive() {
    let mut d1_march = AwardRun::completed("diviner_of_the_month", "2026-03", "monthly", "evt-mar");
    d1_march.winner_display_name = Some("d1-override-march".into());
    d1_march.reel_mp4_url = Some("https://media.divine.video/reels/2026-03.mp4".into());

    let mut runs = HashMap::new();
    runs.insert(
        ("diviner_of_the_month".to_string(), "2026-03".to_string()),
        d1_march,
    );
    let repo = HistoricalAwardRepository::new(PeriodStubRepo {
        runs: Mutex::new(runs),
    });

    let d1_hit = block_on(repo.load_completed_run_for_period("diviner_of_the_month", "2026-03"))
        .expect("d1 lookup")
        .expect("expected d1 row");
    assert_eq!(
        d1_hit.winner_display_name.as_deref(),
        Some("d1-override-march")
    );
    assert_eq!(
        d1_hit.reel_mp4_url.as_deref(),
        Some("https://media.divine.video/reels/2026-03.mp4")
    );

    let historical_hit =
        block_on(repo.load_completed_run_for_period("diviner_of_the_month", "2025-11"))
            .expect("historical lookup")
            .expect("expected historical fallback row");
    assert_eq!(historical_hit.period_key, "2025-11");
    assert_eq!(historical_hit.reel_mp4_url, None);

    let missing = block_on(repo.load_completed_run_for_period("diviner_of_the_month", "2024-01"))
        .expect("missing lookup");
    assert_eq!(missing, None);

    let unknown_slug = block_on(repo.load_completed_run_for_period("unknown", "2025-11"))
        .expect("unknown slug lookup");
    assert_eq!(unknown_slug, None);

    let updated = block_on(repo.record_reel_mp4_url(
        "diviner_of_the_month",
        "2026-03",
        "https://media.divine.video/reels/2026-03-v2.mp4",
    ))
    .expect("record_reel_mp4_url should succeed");
    assert!(updated);
    let updated_hit =
        block_on(repo.load_completed_run_for_period("diviner_of_the_month", "2026-03"))
            .expect("d1 lookup after write")
            .expect("expected updated d1 row");
    assert_eq!(
        updated_hit.reel_mp4_url.as_deref(),
        Some("https://media.divine.video/reels/2026-03-v2.mp4")
    );

    let missing_update = block_on(repo.record_reel_mp4_url(
        "diviner_of_the_month",
        "2025-11",
        "https://media.divine.video/reels/2025-11.mp4",
    ))
    .expect("record_reel_mp4_url on archive-only period");
    assert!(!missing_update);
}
