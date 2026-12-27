use std::collections::HashSet;

use chrono::{DateTime, NaiveDate, SecondsFormat, Utc};
use k256::schnorr::VerifyingKey;
use serde::Deserialize;
use url::Url;

use crate::digest::CreatorPeriodStatsResponse;
use crate::error::AppError;
use crate::models::{DivinerCandidate, DivinerCandidatesResponse};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeriodVideoThumb {
    pub event_id: String,
    pub title: String,
    pub thumbnail: String,
    pub media_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawPeriodVideo {
    #[serde(default)]
    id: String,
    #[serde(default)]
    pubkey: String,
    #[serde(default)]
    created_at: i64,
    #[serde(default)]
    title: String,
    #[serde(default)]
    thumbnail: String,
    #[serde(default)]
    video_url: String,
    #[serde(default)]
    engagement_score: f64,
    #[serde(default)]
    views: u64,
    #[serde(default)]
    reactions: u64,
}

const MIN_CANDIDATE_WINDOW: usize = 1;
const MAX_CANDIDATE_WINDOW: usize = 100;

fn canonical_utc_timestamp(timestamp: DateTime<Utc>) -> String {
    timestamp.to_rfc3339_opts(SecondsFormat::Secs, true)
}

fn validate_candidate_window(candidate_window: usize) -> Result<(), AppError> {
    if !(MIN_CANDIDATE_WINDOW..=MAX_CANDIDATE_WINDOW).contains(&candidate_window) {
        return Err(AppError::Api(format!(
            "Diviner candidate window must be between {MIN_CANDIDATE_WINDOW} and {MAX_CANDIDATE_WINDOW}"
        )));
    }
    Ok(())
}

pub fn build_diviner_candidates_url(
    base_url: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    candidate_window: usize,
) -> Result<Url, AppError> {
    validate_candidate_window(candidate_window)?;
    let mut url = Url::parse(base_url).map_err(|err| AppError::Api(err.to_string()))?;
    url.set_path("/api/awards/diviner-candidates");
    url.query_pairs_mut()
        .append_pair("start", &canonical_utc_timestamp(start))
        .append_pair("end", &canonical_utc_timestamp(end))
        .append_pair("limit", &candidate_window.to_string());
    Ok(url)
}

pub fn parse_diviner_candidates_response(
    body: &str,
) -> Result<DivinerCandidatesResponse, AppError> {
    serde_json::from_str(body).map_err(|err| AppError::Api(err.to_string()))
}

pub fn validate_diviner_candidates_response(
    response: DivinerCandidatesResponse,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    candidate_window: usize,
) -> Result<Vec<DivinerCandidate>, AppError> {
    validate_candidate_window(candidate_window)?;

    if response.start != start || response.end != end {
        return Err(AppError::Api(format!(
            "Diviner candidates period mismatch: expected {}..{}, received {}..{}",
            canonical_utc_timestamp(start),
            canonical_utc_timestamp(end),
            canonical_utc_timestamp(response.start),
            canonical_utc_timestamp(response.end)
        )));
    }
    if response.entries.is_empty() {
        return Err(AppError::EmptyCandidates(format!(
            "{}..{}",
            canonical_utc_timestamp(start),
            canonical_utc_timestamp(end)
        )));
    }
    if response.entries.len() > candidate_window {
        return Err(AppError::Api(format!(
            "Diviner candidates response returned {} entries for requested maximum {candidate_window}",
            response.entries.len()
        )));
    }

    for (index, candidate) in response.entries.iter().enumerate() {
        let position = index + 1;
        let expected_rank = position as u64;
        let candidate_error = |message: &str| {
            AppError::Api(format!(
                "invalid Diviner candidate at position {position} (reported rank {}): {message}",
                candidate.rank
            ))
        };

        if candidate.rank != expected_rank {
            return Err(candidate_error(&format!(
                "expected rank {expected_rank}, reported rank {}",
                candidate.rank
            )));
        }
        if candidate.pubkey.len() != 64
            || !candidate
                .pubkey
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(candidate_error(
                "pubkey must contain exactly 64 ASCII hexadecimal characters",
            ));
        }
        let pubkey_bytes = hex::decode(&candidate.pubkey)
            .map_err(|_| candidate_error("pubkey hexadecimal decoding failed"))?;
        if VerifyingKey::from_bytes(&pubkey_bytes).is_err() {
            return Err(candidate_error(
                "pubkey must be a valid secp256k1 x-only verifying key",
            ));
        }
        if !candidate.loops.is_finite() || candidate.loops < 0.0 {
            return Err(candidate_error("loops must be finite and nonnegative"));
        }
        if !candidate.engagement_rate.is_finite() || candidate.engagement_rate < 0.0 {
            return Err(candidate_error(
                "engagement_rate must be finite and nonnegative",
            ));
        }
        if !candidate.score.is_finite() || !(0.0..=100.0).contains(&candidate.score) {
            return Err(candidate_error(
                "score must be finite and in the range 0 through 100",
            ));
        }
        if !matches!(candidate.engagement_tier, 0 | 1) {
            return Err(candidate_error("engagement_tier must be 0 or 1"));
        }
    }

    Ok(response.entries)
}

fn candidates_from_http_response(
    status_code: u16,
    body: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    candidate_window: usize,
) -> Result<Vec<DivinerCandidate>, AppError> {
    ensure_successful_candidates_status(status_code)?;

    let response = parse_diviner_candidates_response(body)?;
    validate_diviner_candidates_response(response, start, end, candidate_window)
}

fn ensure_successful_candidates_status(status_code: u16) -> Result<(), AppError> {
    if !(200..300).contains(&status_code) {
        return Err(AppError::Api(format!(
            "Diviner candidates request failed with {status_code}"
        )));
    }
    Ok(())
}

pub async fn ranked_candidates_for_period(
    fetch_response: impl FnOnce(Url) -> Result<(u16, String), AppError>,
    base_url: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
    candidate_window: usize,
) -> Result<Vec<DivinerCandidate>, AppError> {
    let url = build_diviner_candidates_url(base_url, start, end, candidate_window)?;
    let (status_code, body) = fetch_response(url)?;
    candidates_from_http_response(status_code, &body, start, end, candidate_window)
}

/// The exact, end-exclusive UTC bounds of one closed daily period key.
fn creator_period_bounds(period_key: &str) -> Result<(DateTime<Utc>, DateTime<Utc>), AppError> {
    let date = NaiveDate::parse_from_str(period_key, "%F")
        .map_err(|err| AppError::Api(format!("invalid creator period key {period_key}: {err}")))?;
    let start = date
        .and_hms_opt(0, 0, 0)
        .ok_or_else(|| AppError::Api(format!("invalid creator period start {period_key}")))?
        .and_utc();
    let end = start + chrono::Duration::days(1);
    Ok((start, end))
}

pub fn build_creator_period_stats_url(
    base_url: &str,
    period_key: &str,
    limit: usize,
    after: &str,
) -> Result<Url, AppError> {
    let (start, end) = creator_period_bounds(period_key)?;
    let mut url = Url::parse(base_url).map_err(|err| AppError::Api(err.to_string()))?;
    url.set_path("/api/awards/creator-period-stats");
    url.query_pairs_mut()
        .append_pair("start", &canonical_utc_timestamp(start))
        .append_pair("end", &canonical_utc_timestamp(end))
        .append_pair("limit", &limit.to_string());
    if !after.is_empty() {
        url.query_pairs_mut().append_pair("after", after);
    }
    Ok(url)
}

/// Parse one stats page. `next_after` must be present, even as `null`: serde
/// would read a missing field as `None`, and a response without the field
/// would then end the walk after one page and look complete.
pub fn parse_creator_period_stats_response(
    body: &str,
) -> Result<CreatorPeriodStatsResponse, AppError> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|err| AppError::Api(err.to_string()))?;
    if value.get("next_after").is_none() {
        return Err(AppError::Api(
            "creator period stats response has no next_after".into(),
        ));
    }
    serde_json::from_value(value).map_err(|err| AppError::Api(err.to_string()))
}

pub fn build_period_top_videos_url(
    base_url: &str,
    author_pubkey: &str,
    before_ts: i64,
    limit: usize,
) -> Result<Url, AppError> {
    let normalized_pubkey = author_pubkey.trim().to_ascii_lowercase();
    if !is_64_lowercase_hex(&normalized_pubkey) {
        return Err(AppError::Api(
            "period top videos author pubkey must be 64 hex characters".into(),
        ));
    }
    let mut url = Url::parse(base_url).map_err(|err| AppError::Api(err.to_string()))?;
    url.set_path(&format!("/api/users/{normalized_pubkey}/videos"));
    url.query_pairs_mut()
        .append_pair("sort", "recent")
        .append_pair("before", &before_ts.to_string())
        .append_pair("limit", &limit.to_string())
        .append_pair("view", "compact");
    Ok(url)
}

pub fn parse_period_top_videos_response(
    body: &str,
    expected_author_pubkey: &str,
    period_start_ts: i64,
    fallback_start_ts: i64,
    period_end_ts: i64,
    limit: usize,
) -> Result<Vec<PeriodVideoThumb>, AppError> {
    if limit == 0 {
        return Ok(Vec::new());
    }
    let expected_author = expected_author_pubkey.trim().to_ascii_lowercase();
    if !is_64_lowercase_hex(&expected_author) {
        return Ok(Vec::new());
    }

    let raw: Vec<RawPeriodVideo> =
        serde_json::from_str(body).map_err(|err| AppError::Api(err.to_string()))?;
    let mut seen = HashSet::new();
    let mut in_period = Vec::new();
    let mut in_fallback = Vec::new();

    for item in raw {
        let item_pubkey = item.pubkey.trim().to_ascii_lowercase();
        if item_pubkey != expected_author {
            continue;
        }
        let event_id = item.id.trim().to_ascii_lowercase();
        if !is_64_lowercase_hex(&event_id) {
            continue;
        }
        let thumbnail = item.thumbnail.trim();
        if !is_safe_https_thumbnail(thumbnail) {
            continue;
        }
        if item.created_at >= period_end_ts {
            continue;
        }
        if !seen.insert(event_id.clone()) {
            continue;
        }

        let score = if item.engagement_score.is_finite() {
            item.engagement_score
        } else {
            0.0
        };
        let raw_media_url = item.video_url.trim();
        let media_url = is_safe_https_thumbnail(raw_media_url).then(|| raw_media_url.to_string());
        let ranked = (
            score,
            item.views,
            item.reactions,
            item.created_at,
            PeriodVideoThumb {
                event_id,
                title: item.title.trim().to_string(),
                thumbnail: thumbnail.to_string(),
                media_url,
            },
        );

        if item.created_at >= period_start_ts {
            in_period.push(ranked);
        } else if item.created_at >= fallback_start_ts {
            in_fallback.push(ranked);
        }
    }

    let sort_desc = |a: &(f64, u64, u64, i64, PeriodVideoThumb),
                     b: &(f64, u64, u64, i64, PeriodVideoThumb)| {
        b.0.total_cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| b.2.cmp(&a.2))
            .then_with(|| b.3.cmp(&a.3))
            .then_with(|| a.4.event_id.cmp(&b.4.event_id))
    };
    in_period.sort_by(sort_desc);
    in_fallback.sort_by(sort_desc);

    let mut out = Vec::with_capacity(limit);
    for (_, _, _, _, thumb) in in_period.into_iter().chain(in_fallback) {
        if out.len() >= limit {
            break;
        }
        out.push(thumb);
    }
    Ok(out)
}

fn is_64_lowercase_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn is_safe_https_thumbnail(value: &str) -> bool {
    if value.is_empty() || value.chars().any(char::is_control) {
        return false;
    }
    let Ok(parsed) = Url::parse(value) else {
        return false;
    };
    parsed.scheme() == "https"
        && parsed.host_str().is_some()
        && parsed.username().is_empty()
        && parsed.password().is_none()
}

#[cfg(target_arch = "wasm32")]
mod wasm_clients {
    use async_trait::async_trait;
    use chrono::{DateTime, Duration, Utc};
    use futures::future::{select, Either};
    use worker::{AbortController, Delay, Fetch, Request};

    use crate::error::AppError;
    use crate::models::DivinerCandidate;
    use crate::ports::{CreatorPeriodStatsClient, DivinerCandidatesClient, PeriodTopVideosClient};

    use super::{
        build_creator_period_stats_url, build_diviner_candidates_url, build_period_top_videos_url,
        candidates_from_http_response, ensure_successful_candidates_status,
        parse_creator_period_stats_response, parse_period_top_videos_response, PeriodVideoThumb,
    };

    #[derive(Debug, Clone)]
    pub struct WasmDivinerCandidatesClient {
        base_url: String,
    }

    impl WasmDivinerCandidatesClient {
        pub fn new(base_url: String) -> Self {
            Self { base_url }
        }
    }

    #[async_trait(?Send)]
    impl DivinerCandidatesClient for WasmDivinerCandidatesClient {
        async fn ranked_candidates(
            &self,
            start: DateTime<Utc>,
            end: DateTime<Utc>,
            candidate_window: usize,
        ) -> Result<Vec<DivinerCandidate>, AppError> {
            let url = build_diviner_candidates_url(&self.base_url, start, end, candidate_window)?;
            let mut response = Fetch::Url(url)
                .send()
                .await
                .map_err(|err| AppError::Api(err.to_string()))?;
            let status_code = response.status_code();
            ensure_successful_candidates_status(status_code)?;
            let body = response
                .text()
                .await
                .map_err(|err| AppError::Api(err.to_string()))?;

            candidates_from_http_response(status_code, &body, start, end, candidate_window)
        }
    }

    /// Reads the paged per-creator stats endpoint that feeds the daily digest.
    #[derive(Debug, Clone)]
    pub struct WasmCreatorPeriodStatsClient {
        base_url: String,
    }

    impl WasmCreatorPeriodStatsClient {
        pub fn new(base_url: String) -> Self {
            Self { base_url }
        }
    }

    #[async_trait(?Send)]
    impl CreatorPeriodStatsClient for WasmCreatorPeriodStatsClient {
        async fn stats_page(
            &self,
            period_key: &str,
            limit: usize,
            after: &str,
        ) -> Result<crate::digest::CreatorPeriodStatsResponse, AppError> {
            let url = build_creator_period_stats_url(&self.base_url, period_key, limit, after)?;
            let mut response = Fetch::Url(url)
                .send()
                .await
                .map_err(|err| AppError::Api(err.to_string()))?;
            let status_code = response.status_code();
            if !(200..300).contains(&status_code) {
                return Err(AppError::Api(format!(
                    "creator period stats request failed with {status_code}"
                )));
            }
            let body = response
                .text()
                .await
                .map_err(|err| AppError::Api(err.to_string()))?;
            parse_creator_period_stats_response(&body)
        }
    }

    const PERIOD_VIDEO_FETCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(4);
    const PERIOD_VIDEO_FETCH_LIMIT: usize = 50;

    /// Best-effort client that fetches a creator's recent videos before the
    /// closed period end via the author-scoped `/api/users/{pubkey}/videos`
    /// endpoint and ranks the top engaged videos in that period (topping up
    /// from the 30-day active window when fewer than `limit` videos were
    /// published inside that exact day/week/month).
    #[derive(Debug, Clone)]
    pub struct WasmPeriodTopVideosClient {
        base_url: String,
    }

    impl WasmPeriodTopVideosClient {
        pub fn new(base_url: String) -> Self {
            Self { base_url }
        }
    }

    #[async_trait(?Send)]
    impl PeriodTopVideosClient for WasmPeriodTopVideosClient {
        async fn top_videos_for_period(
            &self,
            author_pubkey: &str,
            start: DateTime<Utc>,
            end: DateTime<Utc>,
            limit: usize,
        ) -> Result<Vec<PeriodVideoThumb>, AppError> {
            if limit == 0 {
                return Ok(Vec::new());
            }
            let url = build_period_top_videos_url(
                &self.base_url,
                author_pubkey,
                end.timestamp(),
                PERIOD_VIDEO_FETCH_LIMIT,
            )?;
            let request = Request::new(url.as_str(), worker::Method::Get)
                .map_err(|err| AppError::Api(err.to_string()))?;
            let controller = AbortController::default();
            let signal = controller.signal();
            let fetch_and_read = async {
                let mut response = Fetch::Request(request)
                    .send_with_signal(&signal)
                    .await
                    .map_err(|err| AppError::Api(err.to_string()))?;
                let status_code = response.status_code();
                if !(200..300).contains(&status_code) {
                    return Err(AppError::Api(format!(
                        "period top videos request failed with {status_code}"
                    )));
                }
                response
                    .text()
                    .await
                    .map_err(|err| AppError::Api(err.to_string()))
            };
            let delay = Delay::from(PERIOD_VIDEO_FETCH_TIMEOUT);
            futures::pin_mut!(fetch_and_read, delay);
            let body = match select(fetch_and_read, delay).await {
                Either::Left((result, _)) => result?,
                Either::Right(((), _)) => {
                    controller.abort();
                    return Err(AppError::Api("period top videos request timed out".into()));
                }
            };

            let fallback_start = end
                .checked_sub_signed(Duration::days(30))
                .unwrap_or(start)
                .min(start);
            parse_period_top_videos_response(
                &body,
                author_pubkey,
                start.timestamp(),
                fallback_start.timestamp(),
                end.timestamp(),
                limit,
            )
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm_clients::{
    WasmCreatorPeriodStatsClient, WasmDivinerCandidatesClient, WasmPeriodTopVideosClient,
};
