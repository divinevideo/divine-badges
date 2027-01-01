use std::time::Duration;

use serde::Serialize;

use crate::awards::{
    DIVINER_OF_THE_YEAR_2026_AWARD, TOP_10_2026_BADGE_IMAGE_URL, TOP_10_DIVINER_2026_AWARD,
    YEAR_2026_BADGE_IMAGE_URL,
};
use crate::clock::Clock;
use crate::discord::build_showcase_2026_discord_message;
use crate::engagement::{
    showcase_2026_broadcast_campaign, showcase_2026_top10_campaign, AutomatedCampaign,
};
use crate::error::AppError;
use crate::nostr::{
    build_badge_award_tags, build_badge_definition_event, build_multi_badge_award_event,
    SignedNostrEvent,
};
use crate::ports::{
    BadgePublisher, CampaignClient, DiscordClient, ShowcasePublicationRecord, ShowcaseRepository,
};
use crate::showcase_2026::{Showcase2026Snapshot, ShowcaseStatus, SHOWCASE_2026_KEY};

pub const SHOWCASE_CRON: &str = "*/15 * 1-7 1 *";

pub fn scheduled_showcase_due(
    snapshot: &Showcase2026Snapshot,
    now: chrono::DateTime<chrono::Utc>,
) -> bool {
    snapshot.is_public_at(now)
        && chrono::DateTime::parse_from_rfc3339(crate::engagement::SHOWCASE_2026_PUSH_EXPIRES_AT)
            .is_ok_and(|expiry| now < expiry)
}

const DISCORD_WEBHOOK_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShowcaseBadgePreview {
    pub slug: String,
    pub d_tag: String,
    pub badge_name: String,
    pub description: String,
    pub image_url: String,
    pub thumb_url: String,
    pub badge_coordinate: String,
    pub recipient_pubkeys: Vec<String>,
    pub definition_tags: Vec<Vec<String>>,
    pub award_tags: Vec<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShowcaseDryRunPreview {
    pub showcase_key: String,
    pub status: ShowcaseStatus,
    pub issuer_pubkey: String,
    pub engagement_enabled: bool,
    pub year_badge: ShowcaseBadgePreview,
    pub top10_badge: ShowcaseBadgePreview,
    pub discord_message: String,
    pub top10_campaign: AutomatedCampaign,
    pub broadcast_campaign: AutomatedCampaign,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ShowcasePublishReceipt {
    pub showcase_key: String,
    pub issuer_pubkey: String,
    pub year_badge_coordinate: String,
    pub top10_badge_coordinate: String,
    pub engagement_enabled: bool,
    pub record: ShowcasePublicationRecord,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum ShowcasePublishOutcome {
    DryRun(ShowcaseDryRunPreview),
    Published(ShowcasePublishReceipt),
}

#[allow(clippy::too_many_arguments)]
pub async fn publish_showcase_2026<R, P, D, M, C>(
    snapshot: &Showcase2026Snapshot,
    issuer_pubkey: &str,
    dry_run: bool,
    showcase_url: &str,
    engagement_enabled: bool,
    clock: &C,
    repository: &R,
    publisher: &P,
    discord: &D,
    campaigns: &M,
) -> Result<ShowcasePublishOutcome, AppError>
where
    R: ShowcaseRepository,
    P: BadgePublisher,
    D: DiscordClient,
    M: CampaignClient,
    C: Clock,
{
    let issuer_pubkey = issuer_pubkey.trim();
    if issuer_pubkey.is_empty() {
        return Err(AppError::Config("issuer_pubkey must not be empty".into()));
    }

    let winner = snapshot
        .entries
        .first()
        .ok_or_else(|| AppError::Config("2026 showcase snapshot has no entries".into()))?;

    if !dry_run && snapshot.status != ShowcaseStatus::Final {
        return Err(AppError::Config(
            "cannot publish 2026 showcase while snapshot status is preview".into(),
        ));
    }

    if !dry_run && clock.now() < snapshot.period_end_utc {
        return Err(AppError::Config(format!(
            "cannot publish 2026 showcase before period_end_utc ({})",
            snapshot.period_end_utc
        )));
    }

    let year_coordinate = format!(
        "30009:{issuer_pubkey}:{}",
        DIVINER_OF_THE_YEAR_2026_AWARD.d_tag
    );
    let top10_coordinate = format!("30009:{issuer_pubkey}:{}", TOP_10_DIVINER_2026_AWARD.d_tag);

    let year_def_event = build_badge_definition_event(
        &DIVINER_OF_THE_YEAR_2026_AWARD,
        YEAR_2026_BADGE_IMAGE_URL,
        YEAR_2026_BADGE_IMAGE_URL,
    );
    let year_award_tags =
        build_badge_award_tags(&year_coordinate, &winner.pubkey, SHOWCASE_2026_KEY);

    let top10_def_event = build_badge_definition_event(
        &TOP_10_DIVINER_2026_AWARD,
        TOP_10_2026_BADGE_IMAGE_URL,
        TOP_10_2026_BADGE_IMAGE_URL,
    );
    let top10_pubkeys: Vec<&str> = snapshot
        .entries
        .iter()
        .map(|entry| entry.pubkey.as_str())
        .collect();
    let top10_award_event =
        build_multi_badge_award_event(&top10_coordinate, &top10_pubkeys, SHOWCASE_2026_KEY)
            .map_err(AppError::Config)?;

    let discord_message = build_showcase_2026_discord_message(snapshot, showcase_url)?;
    let top10_campaign = showcase_2026_top10_campaign(snapshot);
    let broadcast_campaign = showcase_2026_broadcast_campaign(snapshot);

    if dry_run {
        return Ok(ShowcasePublishOutcome::DryRun(ShowcaseDryRunPreview {
            showcase_key: SHOWCASE_2026_KEY.to_string(),
            status: snapshot.status,
            issuer_pubkey: issuer_pubkey.to_string(),
            engagement_enabled,
            year_badge: ShowcaseBadgePreview {
                slug: DIVINER_OF_THE_YEAR_2026_AWARD.slug.to_string(),
                d_tag: DIVINER_OF_THE_YEAR_2026_AWARD.d_tag.to_string(),
                badge_name: DIVINER_OF_THE_YEAR_2026_AWARD.badge_name.to_string(),
                description: DIVINER_OF_THE_YEAR_2026_AWARD.description.to_string(),
                image_url: YEAR_2026_BADGE_IMAGE_URL.to_string(),
                thumb_url: YEAR_2026_BADGE_IMAGE_URL.to_string(),
                badge_coordinate: year_coordinate,
                recipient_pubkeys: vec![winner.pubkey.clone()],
                definition_tags: year_def_event.tags,
                award_tags: year_award_tags,
            },
            top10_badge: ShowcaseBadgePreview {
                slug: TOP_10_DIVINER_2026_AWARD.slug.to_string(),
                d_tag: TOP_10_DIVINER_2026_AWARD.d_tag.to_string(),
                badge_name: TOP_10_DIVINER_2026_AWARD.badge_name.to_string(),
                description: TOP_10_DIVINER_2026_AWARD.description.to_string(),
                image_url: TOP_10_2026_BADGE_IMAGE_URL.to_string(),
                thumb_url: TOP_10_2026_BADGE_IMAGE_URL.to_string(),
                badge_coordinate: top10_coordinate,
                recipient_pubkeys: top10_pubkeys.iter().map(|pk| (*pk).to_string()).collect(),
                definition_tags: top10_def_event.tags,
                award_tags: top10_award_event.tags,
            },
            discord_message,
            top10_campaign,
            broadcast_campaign,
        }));
    }

    let mut record = repository
        .load_or_create_publication(SHOWCASE_2026_KEY, clock.now())
        .await?;

    if record.year_definition_event_id.is_none() {
        let definition = publisher
            .publish_definition(
                &DIVINER_OF_THE_YEAR_2026_AWARD,
                YEAR_2026_BADGE_IMAGE_URL,
                YEAR_2026_BADGE_IMAGE_URL,
            )
            .await?;
        repository
            .record_year_definition(
                SHOWCASE_2026_KEY,
                &definition.definition_event_id,
                clock.now(),
            )
            .await?;
        record.year_definition_event_id = Some(definition.definition_event_id);
    }

    if record.year_award_event_id.is_none() {
        let prepared = if let Some(stored) = record.prepared_year_award_event.as_deref() {
            validate_prepared_award_event(stored, issuer_pubkey, &year_award_tags)?
        } else {
            let proposed =
                publisher.prepare_award(&year_coordinate, &winner.pubkey, SHOWCASE_2026_KEY)?;
            record = repository
                .claim_prepared_year_award(SHOWCASE_2026_KEY, &proposed, clock.now())
                .await?;
            let stored = record.prepared_year_award_event.as_deref().ok_or_else(|| {
                AppError::Repository("missing prepared year award event after claim".into())
            })?;
            validate_prepared_award_event(stored, issuer_pubkey, &year_award_tags)?
        };
        let event_id = publisher.publish_prepared_award(&prepared).await?;
        if event_id != prepared.id {
            return Err(AppError::Relay(format!(
                "relay returned mismatched year award event id {event_id}, expected {}",
                prepared.id
            )));
        }
        repository
            .record_year_award(SHOWCASE_2026_KEY, &event_id, clock.now())
            .await?;
        record.year_award_event_id = Some(event_id);
    }

    if record.top10_definition_event_id.is_none() {
        let definition = publisher
            .publish_definition(
                &TOP_10_DIVINER_2026_AWARD,
                TOP_10_2026_BADGE_IMAGE_URL,
                TOP_10_2026_BADGE_IMAGE_URL,
            )
            .await?;
        repository
            .record_top10_definition(
                SHOWCASE_2026_KEY,
                &definition.definition_event_id,
                clock.now(),
            )
            .await?;
        record.top10_definition_event_id = Some(definition.definition_event_id);
    }

    if record.top10_award_event_id.is_none() {
        let prepared = if let Some(stored) = record.prepared_top10_award_event.as_deref() {
            validate_prepared_award_event(stored, issuer_pubkey, &top10_award_event.tags)?
        } else {
            let proposed = publisher.prepare_multi_award(
                &top10_coordinate,
                &top10_pubkeys,
                SHOWCASE_2026_KEY,
            )?;
            record = repository
                .claim_prepared_top10_award(SHOWCASE_2026_KEY, &proposed, clock.now())
                .await?;
            let stored = record
                .prepared_top10_award_event
                .as_deref()
                .ok_or_else(|| {
                    AppError::Repository("missing prepared top10 award event after claim".into())
                })?;
            validate_prepared_award_event(stored, issuer_pubkey, &top10_award_event.tags)?
        };
        let event_id = publisher.publish_prepared_award(&prepared).await?;
        if event_id != prepared.id {
            return Err(AppError::Relay(format!(
                "relay returned mismatched top10 award event id {event_id}, expected {}",
                prepared.id
            )));
        }
        repository
            .record_top10_award(SHOWCASE_2026_KEY, &event_id, clock.now())
            .await?;
        record.top10_award_event_id = Some(event_id);
    }

    if record.discord_sent_at.is_none() {
        discord
            .post_message(&discord_message, DISCORD_WEBHOOK_TIMEOUT)
            .await?;
        let sent_at = clock.now();
        repository
            .record_discord_sent(SHOWCASE_2026_KEY, sent_at)
            .await?;
        record.discord_sent_at = Some(sent_at.to_rfc3339());
    }

    if engagement_enabled {
        let mut push_error: Option<AppError> = None;

        if record.winner_push_sent_at.is_none() {
            match campaigns.create_campaign(&top10_campaign).await {
                Ok(()) => {
                    let sent_at = clock.now();
                    repository
                        .record_winner_push_sent(SHOWCASE_2026_KEY, sent_at)
                        .await?;
                    record.winner_push_sent_at = Some(sent_at.to_rfc3339());
                }
                Err(err) => {
                    push_error = Some(err);
                }
            }
        }

        if record.broadcast_push_sent_at.is_none() {
            match campaigns.create_campaign(&broadcast_campaign).await {
                Ok(()) => {
                    let sent_at = clock.now();
                    repository
                        .record_broadcast_push_sent(SHOWCASE_2026_KEY, sent_at)
                        .await?;
                    record.broadcast_push_sent_at = Some(sent_at.to_rfc3339());
                }
                Err(err) => {
                    if push_error.is_none() {
                        push_error = Some(err);
                    }
                }
            }
        }

        if let Some(err) = push_error {
            return Err(err);
        }
    }

    Ok(ShowcasePublishOutcome::Published(ShowcasePublishReceipt {
        showcase_key: SHOWCASE_2026_KEY.to_string(),
        issuer_pubkey: issuer_pubkey.to_string(),
        year_badge_coordinate: year_coordinate,
        top10_badge_coordinate: top10_coordinate,
        engagement_enabled,
        record,
    }))
}

fn validate_prepared_award_event(
    serialized: &str,
    expected_issuer_pubkey: &str,
    expected_tags: &[Vec<String>],
) -> Result<SignedNostrEvent, AppError> {
    let event: SignedNostrEvent = serde_json::from_str(serialized)
        .map_err(|err| AppError::Repository(format!("invalid prepared award event: {err}")))?;
    if event.kind != 8 {
        return Err(AppError::Repository(format!(
            "prepared award event has kind {}, expected 8",
            event.kind
        )));
    }
    if event.pubkey != expected_issuer_pubkey {
        return Err(AppError::Repository(format!(
            "prepared award event pubkey {} does not match issuer {}",
            event.pubkey, expected_issuer_pubkey
        )));
    }
    if event.tags != expected_tags {
        return Err(AppError::Repository(
            "prepared award event tags do not match expected showcase award".into(),
        ));
    }
    Ok(event)
}
