use std::collections::HashSet;

use chrono::{DateTime, Utc};
use k256::schnorr::VerifyingKey;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::eligibility::is_diviner_award_excluded_creator;
use crate::error::AppError;

pub const DIVINE_HQ_PUBKEY: &str =
    "c4a39f1291291d452405cd8ddd798c4a29a3858c52cd0d843f1f6852cf17682e";
pub const SHOWCASE_2026_KEY: &str = "2026";
pub const SHOWCASE_2026_COUNT: usize = 10;
pub const SHOWCASE_2026_MAX_TOP_VIDEOS: usize = 5;

const EMBEDDED_SHOWCASE_2026_JSON: &str = include_str!("../data/showcase_2026.json");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShowcaseStatus {
    Preview,
    Final,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopVideoHighlight {
    pub event_id: String,
    pub title: String,
    #[serde(default)]
    pub thumbnail: String,
    #[serde(default)]
    pub media_url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShowcaseCreator {
    pub rank: u8,
    pub pubkey: String,
    pub display_name: String,
    pub name: String,
    #[serde(default)]
    pub nip05: Option<String>,
    pub picture: String,
    pub score: f64,
    pub positive_reactors: u64,
    pub distinct_reposters: u64,
    pub distinct_commenters: u64,
    pub distinct_positive_engagers: u64,
    pub unique_viewers: u64,
    pub views: u64,
    pub loops: f64,
    pub videos_2026: u64,
    pub daily_wins: u64,
    pub weekly_wins: u64,
    pub monthly_wins: u64,
    #[serde(default)]
    pub top_video: Option<TopVideoHighlight>,
    #[serde(default)]
    pub top_videos: Vec<TopVideoHighlight>,
    #[serde(default)]
    pub reel_mp4_url: String,
}

impl ShowcaseCreator {
    pub fn best_display_name(&self) -> String {
        let display_name = self.display_name.trim();
        if !display_name.is_empty() {
            return display_name.to_string();
        }
        let name = self.name.trim();
        if !name.is_empty() {
            return name.to_string();
        }
        self.pubkey.clone()
    }

    pub fn highlighted_videos(&self) -> Vec<&TopVideoHighlight> {
        if !self.top_videos.is_empty() {
            self.top_videos.iter().collect()
        } else {
            self.top_video.iter().collect()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Showcase2026Snapshot {
    pub year: u16,
    pub status: ShowcaseStatus,
    pub as_of_utc: DateTime<Utc>,
    pub period_start_utc: DateTime<Utc>,
    pub period_end_utc: DateTime<Utc>,
    pub entries: Vec<ShowcaseCreator>,
}

impl Showcase2026Snapshot {
    pub fn winner(&self) -> &ShowcaseCreator {
        self.entries
            .first()
            .expect("validated 2026 showcase snapshot must contain rank 1 winner")
    }

    /// Public visibility opens only once the snapshot is marked `final` and the
    /// clock has reached `period_end_utc` (2027-01-01 00:00 NZDT = 2026-12-31T11:00:00Z).
    pub fn is_public_at(&self, now: DateTime<Utc>) -> bool {
        self.status == ShowcaseStatus::Final && now >= self.period_end_utc
    }
}

pub fn parse_and_validate_showcase_snapshot(raw: &str) -> Result<Showcase2026Snapshot, AppError> {
    let snapshot: Showcase2026Snapshot = serde_json::from_str(raw)
        .map_err(|err| AppError::Config(format!("invalid showcase snapshot JSON: {err}")))?;
    validate_showcase_snapshot(&snapshot)?;
    Ok(snapshot)
}

pub fn embedded_showcase_2026() -> Result<Showcase2026Snapshot, AppError> {
    parse_and_validate_showcase_snapshot(EMBEDDED_SHOWCASE_2026_JSON)
}

fn validate_showcase_snapshot(snapshot: &Showcase2026Snapshot) -> Result<(), AppError> {
    if snapshot.year != 2026 {
        return Err(AppError::Config(format!(
            "showcase snapshot year must be 2026, got {}",
            snapshot.year
        )));
    }
    if snapshot.period_start_utc >= snapshot.period_end_utc {
        return Err(AppError::Config(format!(
            "showcase snapshot period_start_utc ({}) must be before period_end_utc ({})",
            snapshot.period_start_utc, snapshot.period_end_utc
        )));
    }
    if snapshot.status == ShowcaseStatus::Final && snapshot.as_of_utc < snapshot.period_end_utc {
        return Err(AppError::Config(format!(
            "final showcase snapshot as_of_utc ({}) must not be before period_end_utc ({})",
            snapshot.as_of_utc, snapshot.period_end_utc
        )));
    }
    if snapshot.entries.len() != SHOWCASE_2026_COUNT {
        return Err(AppError::Config(format!(
            "showcase snapshot must contain exactly {SHOWCASE_2026_COUNT} entries, got {}",
            snapshot.entries.len()
        )));
    }

    let mut seen_pubkeys = HashSet::with_capacity(SHOWCASE_2026_COUNT);

    for (index, entry) in snapshot.entries.iter().enumerate() {
        let position = index + 1;
        let expected_rank = position as u8;
        let entry_error = |message: &str| {
            AppError::Config(format!(
                "invalid showcase entry at position {position} (reported rank {}): {message}",
                entry.rank
            ))
        };

        if entry.rank != expected_rank {
            return Err(entry_error(&format!(
                "expected rank {expected_rank}, reported rank {}",
                entry.rank
            )));
        }

        if !is_64_lowercase_hex(&entry.pubkey) {
            return Err(entry_error(
                "pubkey must contain exactly 64 lowercase ASCII hexadecimal characters",
            ));
        }
        let pubkey_bytes = hex::decode(&entry.pubkey)
            .map_err(|_| entry_error("pubkey hexadecimal decoding failed"))?;
        if VerifyingKey::from_bytes(&pubkey_bytes).is_err() {
            return Err(entry_error(
                "pubkey must be a valid secp256k1 x-only verifying key",
            ));
        }

        if is_diviner_award_excluded_creator(&entry.pubkey)
            || entry.pubkey.eq_ignore_ascii_case(DIVINE_HQ_PUBKEY)
        {
            return Err(entry_error(
                "pubkey belongs to an excluded Divine personnel or HQ account",
            ));
        }

        if !seen_pubkeys.insert(entry.pubkey.to_ascii_lowercase()) {
            return Err(entry_error("duplicate creator pubkey in showcase snapshot"));
        }

        validate_https_image_url(&entry.picture, "picture").map_err(|msg| entry_error(&msg))?;
        validate_https_image_url(&entry.reel_mp4_url, "reel_mp4_url")
            .map_err(|msg| entry_error(&msg))?;

        if let Some(video) = &entry.top_video {
            validate_video_highlight(video, "top_video").map_err(|msg| entry_error(&msg))?;
        }

        if entry.top_videos.len() > SHOWCASE_2026_MAX_TOP_VIDEOS {
            return Err(entry_error(&format!(
                "top_videos must contain at most {SHOWCASE_2026_MAX_TOP_VIDEOS} entries"
            )));
        }
        let mut seen_video_ids = HashSet::with_capacity(entry.top_videos.len());
        for (video_idx, video) in entry.top_videos.iter().enumerate() {
            let label = format!("top_videos[{video_idx}]");
            validate_video_highlight(video, &label).map_err(|msg| entry_error(&msg))?;
            if !seen_video_ids.insert(video.event_id.as_str()) {
                return Err(entry_error("duplicate video event_id in top_videos"));
            }
        }

        if !entry.score.is_finite() || !(0.0..=100.0).contains(&entry.score) {
            return Err(entry_error(
                "score must be finite and in the range 0 through 100",
            ));
        }

        if !entry.loops.is_finite() || entry.loops < 0.0 {
            return Err(entry_error("loops must be finite and nonnegative"));
        }
    }

    Ok(())
}

fn is_64_lowercase_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn validate_video_highlight(video: &TopVideoHighlight, field: &str) -> Result<(), String> {
    if !is_64_lowercase_hex(&video.event_id) {
        return Err(format!(
            "{field}.event_id must contain exactly 64 lowercase ASCII hexadecimal characters"
        ));
    }
    validate_https_image_url(&video.thumbnail, &format!("{field}.thumbnail"))?;
    validate_https_image_url(&video.media_url, &format!("{field}.media_url"))
}

fn validate_https_image_url(value: &str, field: &str) -> Result<(), String> {
    if value.is_empty() {
        return Ok(());
    }
    if value
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err(format!(
            "{field} URL must not contain whitespace or control characters"
        ));
    }
    let parsed = Url::parse(value).map_err(|err| format!("invalid {field} URL: {err}"))?;
    if parsed.scheme() != "https" {
        return Err(format!("{field} URL must use https://"));
    }
    if parsed.host_str().is_none() {
        return Err(format!("{field} URL must include a host"));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(format!("{field} URL must not include credentials"));
    }
    Ok(())
}
