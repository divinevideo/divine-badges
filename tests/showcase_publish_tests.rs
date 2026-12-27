use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, TimeZone, Utc};
use divine_badges::awards::{
    AwardDefinition, DIVINER_OF_THE_YEAR_2026_AWARD, TOP_10_2026_BADGE_IMAGE_URL,
    TOP_10_DIVINER_2026_AWARD, YEAR_2026_BADGE_IMAGE_URL,
};
use divine_badges::clock::Clock;
use divine_badges::engagement::AutomatedCampaign;
use divine_badges::error::AppError;
use divine_badges::nostr::{build_badge_award_tags, DefinitionPublishResult, SignedNostrEvent};
use divine_badges::ports::{
    BadgePublisher, CampaignClient, DiscordClient, ShowcasePublicationRecord, ShowcaseRepository,
};
use divine_badges::showcase_2026::{
    embedded_showcase_2026, Showcase2026Snapshot, ShowcaseStatus, SHOWCASE_2026_KEY,
};
use divine_badges::showcase_publish::{publish_showcase_2026, ShowcasePublishOutcome};
use futures::executor::block_on;

const ISSUER_PUBKEY: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const SHOWCASE_URL: &str = "https://badges.divine.video/2026";

struct FixedClock {
    now: DateTime<Utc>,
}

impl Clock for FixedClock {
    fn now(&self) -> DateTime<Utc> {
        self.now
    }
}

#[derive(Default)]
struct FakeShowcaseRepo {
    rows: RefCell<HashMap<String, ShowcasePublicationRecord>>,
    load_or_create_calls: RefCell<usize>,
}

#[async_trait(?Send)]
impl ShowcaseRepository for FakeShowcaseRepo {
    async fn load_or_create_publication(
        &self,
        showcase_key: &str,
        _now: DateTime<Utc>,
    ) -> Result<ShowcasePublicationRecord, AppError> {
        *self.load_or_create_calls.borrow_mut() += 1;
        let mut rows = self.rows.borrow_mut();
        let entry =
            rows.entry(showcase_key.to_string())
                .or_insert_with(|| ShowcasePublicationRecord {
                    showcase_key: showcase_key.to_string(),
                    year_definition_event_id: None,
                    year_award_event_id: None,
                    top10_definition_event_id: None,
                    top10_award_event_id: None,
                    discord_sent_at: None,
                    winner_push_sent_at: None,
                    broadcast_push_sent_at: None,
                });
        Ok(entry.clone())
    }

    async fn record_year_definition(
        &self,
        showcase_key: &str,
        event_id: &str,
        _now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        let mut rows = self.rows.borrow_mut();
        let row = rows
            .get_mut(showcase_key)
            .ok_or_else(|| AppError::Repository("missing showcase row".into()))?;
        if row.year_definition_event_id.is_none() {
            row.year_definition_event_id = Some(event_id.to_string());
        }
        Ok(())
    }

    async fn record_year_award(
        &self,
        showcase_key: &str,
        event_id: &str,
        _now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        let mut rows = self.rows.borrow_mut();
        let row = rows
            .get_mut(showcase_key)
            .ok_or_else(|| AppError::Repository("missing showcase row".into()))?;
        if row.year_award_event_id.is_none() {
            row.year_award_event_id = Some(event_id.to_string());
        }
        Ok(())
    }

    async fn record_top10_definition(
        &self,
        showcase_key: &str,
        event_id: &str,
        _now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        let mut rows = self.rows.borrow_mut();
        let row = rows
            .get_mut(showcase_key)
            .ok_or_else(|| AppError::Repository("missing showcase row".into()))?;
        if row.top10_definition_event_id.is_none() {
            row.top10_definition_event_id = Some(event_id.to_string());
        }
        Ok(())
    }

    async fn record_top10_award(
        &self,
        showcase_key: &str,
        event_id: &str,
        _now: DateTime<Utc>,
    ) -> Result<(), AppError> {
        let mut rows = self.rows.borrow_mut();
        let row = rows
            .get_mut(showcase_key)
            .ok_or_else(|| AppError::Repository("missing showcase row".into()))?;
        if row.top10_award_event_id.is_none() {
            row.top10_award_event_id = Some(event_id.to_string());
        }
        Ok(())
    }

    async fn record_discord_sent(
        &self,
        showcase_key: &str,
        sent_at: DateTime<Utc>,
    ) -> Result<(), AppError> {
        let mut rows = self.rows.borrow_mut();
        let row = rows
            .get_mut(showcase_key)
            .ok_or_else(|| AppError::Repository("missing showcase row".into()))?;
        if row.discord_sent_at.is_none() {
            row.discord_sent_at = Some(sent_at.to_rfc3339());
        }
        Ok(())
    }

    async fn record_winner_push_sent(
        &self,
        showcase_key: &str,
        sent_at: DateTime<Utc>,
    ) -> Result<(), AppError> {
        let mut rows = self.rows.borrow_mut();
        let row = rows
            .get_mut(showcase_key)
            .ok_or_else(|| AppError::Repository("missing showcase row".into()))?;
        if row.winner_push_sent_at.is_none() {
            row.winner_push_sent_at = Some(sent_at.to_rfc3339());
        }
        Ok(())
    }

    async fn record_broadcast_push_sent(
        &self,
        showcase_key: &str,
        sent_at: DateTime<Utc>,
    ) -> Result<(), AppError> {
        let mut rows = self.rows.borrow_mut();
        let row = rows
            .get_mut(showcase_key)
            .ok_or_else(|| AppError::Repository("missing showcase row".into()))?;
        if row.broadcast_push_sent_at.is_none() {
            row.broadcast_push_sent_at = Some(sent_at.to_rfc3339());
        }
        Ok(())
    }
}

#[derive(Default)]
struct FakePublisher {
    definitions: RefCell<Vec<(String, String, String)>>,
    single_awards: RefCell<Vec<SignedNostrEvent>>,
    multi_awards: RefCell<Vec<(String, Vec<String>, String)>>,
}

#[async_trait(?Send)]
impl BadgePublisher for FakePublisher {
    async fn publish_definition(
        &self,
        award: &AwardDefinition,
        image_url: &str,
        thumb_url: &str,
    ) -> Result<DefinitionPublishResult, AppError> {
        self.definitions.borrow_mut().push((
            award.d_tag.to_string(),
            image_url.to_string(),
            thumb_url.to_string(),
        ));
        Ok(DefinitionPublishResult {
            definition_event_id: format!("def-event-{}", award.d_tag),
            definition_coordinate: format!("30009:{ISSUER_PUBKEY}:{}", award.d_tag),
        })
    }

    fn prepare_award(
        &self,
        badge_coordinate: &str,
        winner_pubkey: &str,
        period_key: &str,
    ) -> Result<SignedNostrEvent, AppError> {
        Ok(SignedNostrEvent {
            id: format!("award-event-{period_key}-{winner_pubkey}"),
            pubkey: ISSUER_PUBKEY.into(),
            created_at: 1_798_761_600,
            kind: 8,
            content: String::new(),
            tags: build_badge_award_tags(badge_coordinate, winner_pubkey, period_key),
            sig: "sig".into(),
        })
    }

    async fn publish_prepared_award(&self, event: &SignedNostrEvent) -> Result<String, AppError> {
        self.single_awards.borrow_mut().push(event.clone());
        Ok(event.id.clone())
    }

    async fn publish_multi_award(
        &self,
        badge_coordinate: &str,
        winner_pubkeys: &[&str],
        period_key: &str,
    ) -> Result<String, AppError> {
        let recipients: Vec<String> = winner_pubkeys.iter().map(|pk| (*pk).to_string()).collect();
        self.multi_awards.borrow_mut().push((
            badge_coordinate.to_string(),
            recipients,
            period_key.to_string(),
        ));
        Ok(format!("multi-award-event-{period_key}"))
    }
}

#[derive(Default)]
struct FakeDiscord {
    messages: RefCell<Vec<String>>,
    failure: RefCell<Option<String>>,
}

#[async_trait(?Send)]
impl DiscordClient for FakeDiscord {
    async fn post_message(&self, message: &str, _timeout: Duration) -> Result<(), AppError> {
        if let Some(error) = self.failure.borrow().as_deref() {
            return Err(AppError::Discord(error.to_string()));
        }
        self.messages.borrow_mut().push(message.to_string());
        Ok(())
    }
}

#[derive(Default)]
struct FakeCampaignClient {
    created: RefCell<Vec<AutomatedCampaign>>,
}

#[async_trait(?Send)]
impl CampaignClient for FakeCampaignClient {
    async fn create_campaign(&self, campaign: &AutomatedCampaign) -> Result<(), AppError> {
        self.created.borrow_mut().push(campaign.clone());
        Ok(())
    }
}

fn preview_snapshot() -> Showcase2026Snapshot {
    let mut snapshot = embedded_showcase_2026().expect("embedded snapshot should be valid");
    snapshot.status = ShowcaseStatus::Preview;
    snapshot
}

fn final_snapshot() -> Showcase2026Snapshot {
    let mut snapshot = embedded_showcase_2026().expect("embedded snapshot should be valid");
    snapshot.status = ShowcaseStatus::Final;
    snapshot.as_of_utc = Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap();
    snapshot
}

fn fixed_clock() -> FixedClock {
    FixedClock {
        now: Utc.with_ymd_and_hms(2027, 1, 1, 0, 5, 0).unwrap(),
    }
}

#[test]
fn live_publish_rejects_preview_snapshot_before_any_side_effects() {
    let snapshot = preview_snapshot();
    let repo = FakeShowcaseRepo::default();
    let publisher = FakePublisher::default();
    let discord = FakeDiscord::default();
    let campaigns = FakeCampaignClient::default();

    let result = block_on(publish_showcase_2026(
        &snapshot,
        ISSUER_PUBKEY,
        false,
        SHOWCASE_URL,
        true,
        &fixed_clock(),
        &repo,
        &publisher,
        &discord,
        &campaigns,
    ));

    assert!(result.is_err());
    assert_eq!(*repo.load_or_create_calls.borrow(), 0);
    assert!(publisher.definitions.borrow().is_empty());
    assert!(publisher.single_awards.borrow().is_empty());
    assert!(publisher.multi_awards.borrow().is_empty());
    assert!(discord.messages.borrow().is_empty());
    assert!(campaigns.created.borrow().is_empty());
}

#[test]
fn live_publish_rejects_final_snapshot_before_period_end_without_side_effects() {
    let snapshot = final_snapshot();
    let before_period_end_clock = FixedClock {
        now: Utc.with_ymd_and_hms(2026, 12, 31, 23, 59, 59).unwrap(),
    };
    let repo = FakeShowcaseRepo::default();
    let publisher = FakePublisher::default();
    let discord = FakeDiscord::default();
    let campaigns = FakeCampaignClient::default();

    let live_result = block_on(publish_showcase_2026(
        &snapshot,
        ISSUER_PUBKEY,
        false,
        SHOWCASE_URL,
        true,
        &before_period_end_clock,
        &repo,
        &publisher,
        &discord,
        &campaigns,
    ));

    assert!(matches!(live_result, Err(AppError::Config(_))));
    assert_eq!(*repo.load_or_create_calls.borrow(), 0);
    assert!(publisher.definitions.borrow().is_empty());
    assert!(publisher.single_awards.borrow().is_empty());
    assert!(publisher.multi_awards.borrow().is_empty());
    assert!(discord.messages.borrow().is_empty());
    assert!(campaigns.created.borrow().is_empty());

    let dry_run_outcome = block_on(publish_showcase_2026(
        &snapshot,
        ISSUER_PUBKEY,
        true,
        SHOWCASE_URL,
        true,
        &before_period_end_clock,
        &repo,
        &publisher,
        &discord,
        &campaigns,
    ))
    .expect("dry run must still succeed before period_end_utc");

    let ShowcasePublishOutcome::DryRun(preview) = dry_run_outcome else {
        panic!("expected DryRun outcome");
    };
    assert_eq!(preview.status, ShowcaseStatus::Final);
    assert_eq!(*repo.load_or_create_calls.borrow(), 0);
    assert!(publisher.definitions.borrow().is_empty());
    assert!(publisher.single_awards.borrow().is_empty());
    assert!(publisher.multi_awards.borrow().is_empty());
    assert!(discord.messages.borrow().is_empty());
    assert!(campaigns.created.borrow().is_empty());
}

#[test]
fn dry_run_succeeds_on_preview_snapshot_with_zero_side_effects() {
    let snapshot = preview_snapshot();
    let repo = FakeShowcaseRepo::default();
    let publisher = FakePublisher::default();
    let discord = FakeDiscord::default();
    let campaigns = FakeCampaignClient::default();

    let outcome = block_on(publish_showcase_2026(
        &snapshot,
        ISSUER_PUBKEY,
        true,
        SHOWCASE_URL,
        true,
        &fixed_clock(),
        &repo,
        &publisher,
        &discord,
        &campaigns,
    ))
    .expect("dry run should succeed on preview snapshot");

    let ShowcasePublishOutcome::DryRun(preview) = outcome else {
        panic!("expected DryRun outcome");
    };

    assert_eq!(preview.showcase_key, SHOWCASE_2026_KEY);
    assert_eq!(preview.status, ShowcaseStatus::Preview);
    assert_eq!(
        preview.year_badge.d_tag,
        DIVINER_OF_THE_YEAR_2026_AWARD.d_tag
    );
    assert_eq!(
        preview.year_badge.badge_coordinate,
        format!(
            "30009:{ISSUER_PUBKEY}:{}",
            DIVINER_OF_THE_YEAR_2026_AWARD.d_tag
        )
    );
    assert_eq!(
        preview.year_badge.recipient_pubkeys,
        vec![snapshot.winner().pubkey.clone()]
    );
    assert_eq!(preview.top10_badge.d_tag, TOP_10_DIVINER_2026_AWARD.d_tag);
    assert_eq!(
        preview.top10_badge.badge_coordinate,
        format!("30009:{ISSUER_PUBKEY}:{}", TOP_10_DIVINER_2026_AWARD.d_tag)
    );
    let expected_top10: Vec<String> = snapshot.entries.iter().map(|e| e.pubkey.clone()).collect();
    assert_eq!(preview.top10_badge.recipient_pubkeys, expected_top10);
    assert!(preview.discord_message.contains(SHOWCASE_URL));
    assert_eq!(
        preview.top10_campaign.automation_key,
        "diviner-year-2026-top10"
    );
    assert_eq!(
        preview.broadcast_campaign.automation_key,
        "diviner-year-2026-broadcast"
    );

    assert_eq!(*repo.load_or_create_calls.borrow(), 0);
    assert!(publisher.definitions.borrow().is_empty());
    assert!(publisher.single_awards.borrow().is_empty());
    assert!(publisher.multi_awards.borrow().is_empty());
    assert!(discord.messages.borrow().is_empty());
    assert!(campaigns.created.borrow().is_empty());
}

#[test]
fn live_publish_on_final_snapshot_issues_badges_discord_and_pushes_idempotently() {
    let snapshot = final_snapshot();
    let repo = FakeShowcaseRepo::default();
    let publisher = FakePublisher::default();
    let discord = FakeDiscord::default();
    let campaigns = FakeCampaignClient::default();
    let clock = fixed_clock();

    let first = block_on(publish_showcase_2026(
        &snapshot,
        ISSUER_PUBKEY,
        false,
        SHOWCASE_URL,
        true,
        &clock,
        &repo,
        &publisher,
        &discord,
        &campaigns,
    ))
    .expect("first live publish should succeed");

    let ShowcasePublishOutcome::Published(receipt) = first else {
        panic!("expected Published outcome");
    };

    assert_eq!(publisher.definitions.borrow().len(), 2);
    assert_eq!(
        publisher.definitions.borrow()[0],
        (
            DIVINER_OF_THE_YEAR_2026_AWARD.d_tag.to_string(),
            YEAR_2026_BADGE_IMAGE_URL.to_string(),
            YEAR_2026_BADGE_IMAGE_URL.to_string(),
        )
    );
    assert_eq!(
        publisher.definitions.borrow()[1],
        (
            TOP_10_DIVINER_2026_AWARD.d_tag.to_string(),
            TOP_10_2026_BADGE_IMAGE_URL.to_string(),
            TOP_10_2026_BADGE_IMAGE_URL.to_string(),
        )
    );
    assert_eq!(publisher.single_awards.borrow().len(), 1);
    assert_eq!(publisher.multi_awards.borrow().len(), 1);
    assert_eq!(publisher.multi_awards.borrow()[0].1.len(), 10);
    assert_eq!(discord.messages.borrow().len(), 1);
    assert_eq!(campaigns.created.borrow().len(), 2);

    assert!(receipt.record.year_definition_event_id.is_some());
    assert!(receipt.record.year_award_event_id.is_some());
    assert!(receipt.record.top10_definition_event_id.is_some());
    assert!(receipt.record.top10_award_event_id.is_some());
    assert!(receipt.record.discord_sent_at.is_some());
    assert!(receipt.record.winner_push_sent_at.is_some());
    assert!(receipt.record.broadcast_push_sent_at.is_some());

    let second = block_on(publish_showcase_2026(
        &snapshot,
        ISSUER_PUBKEY,
        false,
        SHOWCASE_URL,
        true,
        &clock,
        &repo,
        &publisher,
        &discord,
        &campaigns,
    ))
    .expect("idempotent retry should succeed");

    let ShowcasePublishOutcome::Published(second_receipt) = second else {
        panic!("expected Published outcome on retry");
    };
    assert_eq!(second_receipt.record, receipt.record);
    assert_eq!(publisher.definitions.borrow().len(), 2);
    assert_eq!(publisher.single_awards.borrow().len(), 1);
    assert_eq!(publisher.multi_awards.borrow().len(), 1);
    assert_eq!(discord.messages.borrow().len(), 1);
    assert_eq!(campaigns.created.borrow().len(), 2);
}

#[test]
fn partial_failure_retry_only_runs_incomplete_steps() {
    let snapshot = final_snapshot();
    let repo = FakeShowcaseRepo::default();
    let publisher = FakePublisher::default();
    let discord = FakeDiscord::default();
    *discord.failure.borrow_mut() = Some("discord temporary 503".into());
    let campaigns = FakeCampaignClient::default();
    let clock = fixed_clock();

    let first = block_on(publish_showcase_2026(
        &snapshot,
        ISSUER_PUBKEY,
        false,
        SHOWCASE_URL,
        true,
        &clock,
        &repo,
        &publisher,
        &discord,
        &campaigns,
    ));
    assert!(first.is_err());

    let stored_after_first = repo.rows.borrow().get(SHOWCASE_2026_KEY).cloned().unwrap();
    assert!(stored_after_first.year_definition_event_id.is_some());
    assert!(stored_after_first.year_award_event_id.is_some());
    assert!(stored_after_first.top10_definition_event_id.is_some());
    assert!(stored_after_first.top10_award_event_id.is_some());
    assert!(stored_after_first.discord_sent_at.is_none());
    assert!(stored_after_first.winner_push_sent_at.is_none());
    assert!(stored_after_first.broadcast_push_sent_at.is_none());
    assert!(campaigns.created.borrow().is_empty());

    *discord.failure.borrow_mut() = None;

    let second = block_on(publish_showcase_2026(
        &snapshot,
        ISSUER_PUBKEY,
        false,
        SHOWCASE_URL,
        true,
        &clock,
        &repo,
        &publisher,
        &discord,
        &campaigns,
    ))
    .expect("retry after Discord recovers should succeed");

    let ShowcasePublishOutcome::Published(receipt) = second else {
        panic!("expected Published outcome");
    };
    assert_eq!(publisher.definitions.borrow().len(), 2);
    assert_eq!(publisher.single_awards.borrow().len(), 1);
    assert_eq!(publisher.multi_awards.borrow().len(), 1);
    assert_eq!(discord.messages.borrow().len(), 1);
    assert_eq!(campaigns.created.borrow().len(), 2);
    assert!(receipt.record.discord_sent_at.is_some());
    assert!(receipt.record.winner_push_sent_at.is_some());
    assert!(receipt.record.broadcast_push_sent_at.is_some());
}

#[test]
fn unconfigured_engagement_skips_push_without_marking_sent() {
    let snapshot = final_snapshot();
    let repo = FakeShowcaseRepo::default();
    let publisher = FakePublisher::default();
    let discord = FakeDiscord::default();
    let campaigns = FakeCampaignClient::default();
    let clock = fixed_clock();

    let first = block_on(publish_showcase_2026(
        &snapshot,
        ISSUER_PUBKEY,
        false,
        SHOWCASE_URL,
        false,
        &clock,
        &repo,
        &publisher,
        &discord,
        &campaigns,
    ))
    .expect("publish without engagement credentials should succeed");

    let ShowcasePublishOutcome::Published(receipt) = first else {
        panic!("expected Published outcome");
    };
    assert_eq!(publisher.definitions.borrow().len(), 2);
    assert_eq!(publisher.single_awards.borrow().len(), 1);
    assert_eq!(publisher.multi_awards.borrow().len(), 1);
    assert_eq!(discord.messages.borrow().len(), 1);
    assert!(campaigns.created.borrow().is_empty());
    assert!(receipt.record.discord_sent_at.is_some());
    assert!(receipt.record.winner_push_sent_at.is_none());
    assert!(receipt.record.broadcast_push_sent_at.is_none());

    // Enabling engagement later and re-running should send only the two push campaigns.
    let second = block_on(publish_showcase_2026(
        &snapshot,
        ISSUER_PUBKEY,
        false,
        SHOWCASE_URL,
        true,
        &clock,
        &repo,
        &publisher,
        &discord,
        &campaigns,
    ))
    .expect("re-running after enabling engagement should send pushes");

    let ShowcasePublishOutcome::Published(second_receipt) = second else {
        panic!("expected Published outcome");
    };
    assert_eq!(publisher.definitions.borrow().len(), 2);
    assert_eq!(publisher.single_awards.borrow().len(), 1);
    assert_eq!(publisher.multi_awards.borrow().len(), 1);
    assert_eq!(discord.messages.borrow().len(), 1);
    assert_eq!(campaigns.created.borrow().len(), 2);
    assert!(second_receipt.record.winner_push_sent_at.is_some());
    assert!(second_receipt.record.broadcast_push_sent_at.is_some());
}
