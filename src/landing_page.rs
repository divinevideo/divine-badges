use std::collections::HashMap;

use futures::future::join_all;
use serde::Serialize;
use url::Url;

use crate::awards::award_catalog;
use crate::config::{creator_link_for_base, series_playlist_url_for_base};
use crate::eligibility::{is_diviner_award_hidden_creator, migrated_creator_account};
use crate::error::AppError;
use crate::models::AwardRun;
use crate::period::period_bounds_for_key;
use crate::ports::{AwardRepository, PeriodTopVideosClient};

const HISTORY_LIMIT: usize = 5;
const DEDUP_SCAN_LIMIT: usize = 1_000;
const EXPLORE_MAX_LIMIT: usize = 10;
const PERIOD_TOP_VIDEOS_LIMIT: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicRoute {
    LandingPage,
    Health,
    NotFound,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AwardVideoThumb {
    pub title: String,
    pub thumbnail: String,
    pub video_url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub media_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AwardHistoryEntry {
    pub period_key: String,
    pub winner_name: String,
    pub winner_picture: Option<String>,
    pub profile_url: String,
    pub win_count: usize,
    pub top_videos: Vec<AwardVideoThumb>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct AwardHistorySection {
    pub slug: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub series_url: Option<String>,
    pub total_unique: usize,
    pub entries: Vec<AwardHistoryEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LandingPageView {
    pub sections: Vec<AwardHistorySection>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AwardWinnersPage {
    pub award_slug: String,
    pub entries: Vec<AwardHistoryEntry>,
    pub next_offset: Option<usize>,
    pub total_unique: usize,
}

/// Deduplicate completed award runs by canonical `winner_pubkey`
/// (case-insensitive, applying `CREATOR_ACCOUNT_MIGRATIONS` and omitting
/// hidden pubkeys), preserving each creator's most recent win (assuming `runs`
/// is ordered by `period_key DESC`) and counting their total wins in that award
/// category.
pub fn deduplicate_runs_by_winner(runs: Vec<AwardRun>) -> Vec<(AwardRun, usize)> {
    deduplicate_runs_internal(runs)
        .into_iter()
        .map(|(run, count, _)| (run, count))
        .collect()
}

fn deduplicate_runs_internal(runs: Vec<AwardRun>) -> Vec<(AwardRun, usize, bool)> {
    let mut index_by_pubkey: HashMap<String, usize> = HashMap::new();
    let mut unique: Vec<(AwardRun, usize, bool)> = Vec::new();

    for mut run in runs {
        let Some(pubkey) = run.winner_pubkey.as_deref() else {
            continue;
        };
        let raw_key = pubkey.trim().to_ascii_lowercase();
        if raw_key.is_empty() || is_diviner_award_hidden_creator(&raw_key) {
            continue;
        }
        let (canonical_key, was_migrated) =
            if let Some(migration) = migrated_creator_account(&raw_key) {
                if is_diviner_award_hidden_creator(migration.new_pubkey) {
                    continue;
                }
                run.winner_pubkey = Some(migration.new_pubkey.to_string());
                run.winner_display_name = Some(migration.display_name.to_string());
                run.winner_name = None;
                run.winner_nip05 = Some(migration.nip05.to_string());
                run.winner_picture = Some(migration.picture.to_string());
                (migration.new_pubkey.to_ascii_lowercase(), true)
            } else {
                (raw_key, false)
            };

        if let Some(&idx) = index_by_pubkey.get(&canonical_key) {
            unique[idx].1 += 1;
        } else {
            index_by_pubkey.insert(canonical_key, unique.len());
            unique.push((run, 1, was_migrated));
        }
    }

    unique
}

pub fn route_path(path: &str) -> PublicRoute {
    match path {
        "/" => PublicRoute::LandingPage,
        "/healthz" => PublicRoute::Health,
        _ => PublicRoute::NotFound,
    }
}

struct NoopPeriodTopVideosClient;

#[async_trait::async_trait(?Send)]
impl PeriodTopVideosClient for NoopPeriodTopVideosClient {
    async fn top_videos_for_period(
        &self,
        _author_pubkey: &str,
        _start: chrono::DateTime<chrono::Utc>,
        _end: chrono::DateTime<chrono::Utc>,
        _limit: usize,
    ) -> Result<Vec<crate::divine_api::PeriodVideoThumb>, AppError> {
        Ok(Vec::new())
    }
}

pub async fn build_view<R: AwardRepository>(
    repository: &R,
    creator_base_url: &str,
) -> Result<LandingPageView, AppError> {
    build_view_with_series(repository, creator_base_url, None).await
}

pub async fn build_view_with_series<R: AwardRepository>(
    repository: &R,
    creator_base_url: &str,
    series_curator_pubkey: Option<&str>,
) -> Result<LandingPageView, AppError> {
    build_view_with_videos_and_series(
        repository,
        &NoopPeriodTopVideosClient,
        creator_base_url,
        series_curator_pubkey,
    )
    .await
}

pub async fn build_view_with_videos<R: AwardRepository, V: PeriodTopVideosClient>(
    repository: &R,
    videos: &V,
    creator_base_url: &str,
) -> Result<LandingPageView, AppError> {
    build_view_with_videos_and_series(repository, videos, creator_base_url, None).await
}

pub async fn build_view_with_videos_and_series<R: AwardRepository, V: PeriodTopVideosClient>(
    repository: &R,
    videos: &V,
    creator_base_url: &str,
    series_curator_pubkey: Option<&str>,
) -> Result<LandingPageView, AppError> {
    let base = creator_base_url.trim().trim_end_matches('/');
    let mut section_runs = Vec::new();
    for award in award_catalog() {
        let raw_runs = repository
            .load_recent_completed_runs(award.slug, DEDUP_SCAN_LIMIT)
            .await?;
        let unique = deduplicate_runs_internal(raw_runs);
        let total_unique = unique.len();
        let page: Vec<(AwardRun, usize, bool)> = unique.into_iter().take(HISTORY_LIMIT).collect();
        section_runs.push((award, total_unique, page));
    }

    let mut pending_fetches = Vec::new();
    for (section_idx, (award, _total, runs)) in section_runs.iter().enumerate() {
        for (run_idx, (run, _win_count, was_migrated)) in runs.iter().enumerate() {
            let Some(pubkey) = run.winner_pubkey.as_deref() else {
                continue;
            };
            if let Some((start, end)) = period_bounds_for_key(award.slug, &run.period_key) {
                pending_fetches.push((
                    section_idx,
                    run_idx,
                    pubkey.to_string(),
                    start,
                    end,
                    *was_migrated,
                ));
            }
        }
    }

    let fetched = join_all(pending_fetches.into_iter().map(
        |(section_idx, run_idx, pubkey, start, end, was_migrated)| async move {
            let thumbs = fetch_winner_thumbs(videos, &pubkey, start, end, was_migrated).await;
            ((section_idx, run_idx), thumbs)
        },
    ))
    .await;

    let mut thumbs_by_slot = HashMap::with_capacity(fetched.len());
    for (slot, thumbs) in fetched {
        thumbs_by_slot.insert(slot, thumbs);
    }

    let mut sections = Vec::new();
    for (section_idx, (award, total_unique, runs)) in section_runs.into_iter().enumerate() {
        let entries = runs
            .into_iter()
            .enumerate()
            .filter_map(|(run_idx, (run, win_count, _was_migrated))| {
                let thumbs = thumbs_by_slot
                    .remove(&(section_idx, run_idx))
                    .unwrap_or_default();
                build_entry(run, win_count, thumbs, creator_base_url, base)
            })
            .collect();

        sections.push(AwardHistorySection {
            slug: award.slug,
            title: award.badge_name,
            description: award.description,
            series_url: series_playlist_url_for_base(
                creator_base_url,
                series_curator_pubkey,
                award.d_tag,
            ),
            total_unique,
            entries,
        });
    }

    Ok(LandingPageView { sections })
}

pub async fn build_award_winners_page<R: AwardRepository, V: PeriodTopVideosClient>(
    repository: &R,
    videos: &V,
    award_slug: &str,
    creator_base_url: &str,
    offset: usize,
    limit: usize,
) -> Result<AwardWinnersPage, AppError> {
    if !award_catalog().iter().any(|award| award.slug == award_slug) {
        return Err(AppError::Config(format!("unknown award slug {award_slug}")));
    }
    let page_limit = limit.clamp(1, EXPLORE_MAX_LIMIT);
    let base = creator_base_url.trim().trim_end_matches('/');

    let raw_runs = repository
        .load_recent_completed_runs(award_slug, DEDUP_SCAN_LIMIT)
        .await?;
    let unique = deduplicate_runs_internal(raw_runs);
    let total_unique = unique.len();

    let slice: Vec<(AwardRun, usize, bool)> =
        unique.into_iter().skip(offset).take(page_limit).collect();
    let end = offset.saturating_add(slice.len());
    let next_offset = (end < total_unique).then_some(end);

    let fetched = join_all(
        slice
            .iter()
            .enumerate()
            .map(|(idx, (run, _, was_migrated))| {
                let pubkey = run.winner_pubkey.clone();
                let bounds = period_bounds_for_key(award_slug, &run.period_key);
                let was_migrated = *was_migrated;
                async move {
                    let thumbs = match (pubkey, bounds) {
                        (Some(pk), Some((start, end))) => {
                            fetch_winner_thumbs(videos, &pk, start, end, was_migrated).await
                        }
                        _ => Vec::new(),
                    };
                    (idx, thumbs)
                }
            }),
    )
    .await;

    let mut thumbs_by_idx = HashMap::with_capacity(fetched.len());
    for (idx, thumbs) in fetched {
        thumbs_by_idx.insert(idx, thumbs);
    }

    let entries = slice
        .into_iter()
        .enumerate()
        .filter_map(|(idx, (run, win_count, _was_migrated))| {
            let thumbs = thumbs_by_idx.remove(&idx).unwrap_or_default();
            build_entry(run, win_count, thumbs, creator_base_url, base)
        })
        .collect();

    Ok(AwardWinnersPage {
        award_slug: award_slug.to_string(),
        entries,
        next_offset,
        total_unique,
    })
}

async fn fetch_winner_thumbs<V: PeriodTopVideosClient>(
    videos: &V,
    pubkey: &str,
    start: chrono::DateTime<chrono::Utc>,
    end: chrono::DateTime<chrono::Utc>,
    was_migrated: bool,
) -> Vec<crate::divine_api::PeriodVideoThumb> {
    let thumbs = videos
        .top_videos_for_period(pubkey, start, end, PERIOD_TOP_VIDEOS_LIMIT)
        .await
        .unwrap_or_default();
    if thumbs.is_empty() && was_migrated {
        return videos
            .top_videos_for_period(
                pubkey,
                chrono::DateTime::<chrono::Utc>::UNIX_EPOCH,
                chrono::Utc::now(),
                PERIOD_TOP_VIDEOS_LIMIT,
            )
            .await
            .unwrap_or_default();
    }
    thumbs
}

fn build_entry(
    run: AwardRun,
    win_count: usize,
    thumbs: Vec<crate::divine_api::PeriodVideoThumb>,
    creator_base_url: &str,
    trimmed_base: &str,
) -> Option<AwardHistoryEntry> {
    let pubkey = run.winner_pubkey?;
    let top_videos = thumbs
        .into_iter()
        .map(|video| AwardVideoThumb {
            title: video.title,
            thumbnail: video.thumbnail,
            video_url: format!("{trimmed_base}/video/{}", video.event_id),
            media_url: video.media_url,
        })
        .collect();
    Some(AwardHistoryEntry {
        period_key: run.period_key,
        winner_name: run
            .winner_display_name
            .or(run.winner_name)
            .unwrap_or_else(|| pubkey.chars().take(8).collect()),
        winner_picture: run
            .winner_picture
            .and_then(|picture| (!picture.trim().is_empty()).then_some(picture)),
        profile_url: creator_link_for_base(creator_base_url, run.winner_nip05.as_deref(), &pubkey),
        win_count,
        top_videos,
    })
}

pub fn render_page(view: &LandingPageView) -> String {
    render_page_with_showcase_2026(view, false)
}

pub fn render_page_with_showcase_2026(view: &LandingPageView, show_showcase_2026: bool) -> String {
    let sections = view
        .sections
        .iter()
        .map(render_section)
        .collect::<Vec<_>>()
        .join("");

    let showcase_callout = if show_showcase_2026 {
        r#"<a class="showcase-callout" href="/2026"><span class="callout-pill">2026 Showcase</span><span class="callout-copy"><b>Diviner of the Year 2026</b> &amp; the Top 10 creators are here</span><span class="callout-arrow" aria-hidden="true">Explore /2026 →</span></a>"#
    } else {
        ""
    };

    let has_more = view
        .sections
        .iter()
        .any(|section| section.total_unique > section.entries.len() && !section.slug.is_empty());
    let has_playable_videos = view.sections.iter().any(|section| {
        section.entries.iter().any(|entry| {
            entry.top_videos.iter().any(|video| {
                is_safe_https_url(&video.thumbnail)
                    && is_safe_http_or_https_url(&video.video_url)
                    && video.media_url.as_deref().is_some_and(is_safe_https_url)
            })
        })
    });
    let script_tag = if has_more || has_playable_videos {
        r#"<script type="module" src="/app/views/landing.js"></script>"#
    } else {
        ""
    };

    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Diviner Awards · Divine</title><meta name="description" content="Diviner badges celebrate creators who spark positive reactions, comments, and reposts from real people."><link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin><link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Bricolage+Grotesque:opsz,wght@12..96,500;12..96,700;12..96,800&family=Inter:wght@400;500;600;700&display=swap"><style>{css}</style></head><body><div class="splat splat--green"></div><div class="splat splat--pink"></div><div class="splat splat--yellow"></div><main class="shell"><nav class="topbar"><a class="brand" href="https://divine.video"><span class="logomark" aria-hidden="true"></span><span>Divine</span></a><span class="nav-right"><a class="me-link" href="/me">My badges →</a><span class="status"><span class="dot" aria-hidden="true"></span>Live &middot; updated daily</span></span></nav><header class="hero"><p class="eyebrow"><span class="sticker sticker--yellow">No slop. All human.</span></p><h1>Trophies for the spark<span class="punct">.</span></h1><p class="lede">Every day, every week, every month, we celebrate an active creator whose videos got people reacting, talking, and reposting. This page is the receipt.</p>{showcase_callout}</header>{sections}<section class="howto"><p class="eyebrow eyebrow--mint">How we pick the spark</p><h2>Real people make the signal.</h2><ol><li><span class="n">1</span><p><b>Positive engagement comes first.</b> Reactions, comments, and reposts lift a creator. Negative reactions do not.</p></li><li><span class="n">2</span><p><b>One person gets one say.</b> Repeating the same action does not add more weight. Reach and loops count for less.</p></li><li><span class="n">3</span><p><b>No engagement? Reach decides.</b> If nobody gets positive engagement, reach picks the winner.</p></li><li><span class="n">4</span><p><b>No moving targets.</b> We score the previous UTC day, Monday-through-Sunday week, and calendar month.</p></li></ol></section><footer class="foot"><p>Built at <a href="https://divine.video">divine.video</a>. Open source. Own what you make. Life in loops.</p><nav><a href="/healthz">health</a><a href="https://github.com/divinevideo/divine-badges">source</a><a href="https://divine.video">divine.video</a></nav></footer></main>{script_tag}</body></html>"#,
        css = page_css(),
        showcase_callout = showcase_callout,
        script_tag = script_tag,
    )
    .replacen("updated daily", "checked hourly", 1)
}

fn render_section(section: &AwardHistorySection) -> String {
    let (slug_class, eyebrow, deck) = match section.title {
        "Diviner of the Day" => (
            "daily",
            "Daily drop",
            "The previous closed UTC day. Positive engagement first.",
        ),
        "Diviner of the Week" => (
            "weekly",
            "Weekly drop",
            "The previous closed Monday-through-Sunday UTC week. One badge.",
        ),
        "Diviner of the Month" => (
            "monthly",
            "Monthly drop",
            "The previous closed calendar UTC month. One human at the top.",
        ),
        _ => ("custom", "Drop", section.description),
    };

    let entries = if section.entries.is_empty() {
        "<li class=\"winner winner--empty\">Nothing here yet. Go make some noise.</li>".to_string()
    } else {
        section
            .entries
            .iter()
            .enumerate()
            .map(|(index, entry)| render_entry(entry, index, section.slug))
            .collect::<Vec<_>>()
            .join("")
    };

    let series_cta = match &section.series_url {
        Some(url) => format!(
            r#"<p class="series-cta"><a class="series-link" href="{url}">Watch the highlight series &rarr;</a></p>"#,
            url = escape_html(url),
        ),
        None => String::new(),
    };

    let explore_more = if section.total_unique > section.entries.len() && !section.slug.is_empty() {
        format!(
            r#"<div class="explore-more"><button type="button" class="load-more-btn" data-award-slug="{award_slug}" data-next-offset="{shown}" data-total="{total}">Explore more winners ({shown} of {total} shown) →</button></div>"#,
            award_slug = escape_html(section.slug),
            shown = section.entries.len(),
            total = section.total_unique,
        )
    } else {
        String::new()
    };

    format!(
        r#"<section class="award award--{slug}"><header class="award-head"><p class="eyebrow">{eyebrow}</p><h2>{title}</h2><p class="deck">{deck}</p>{series_cta}</header><ol class="winners" data-award-slug="{award_slug}">{entries}</ol>{explore_more}</section>"#,
        slug = slug_class,
        award_slug = escape_html(section.slug),
        eyebrow = eyebrow,
        title = escape_html(section.title),
        deck = deck,
        series_cta = series_cta,
        entries = entries,
        explore_more = explore_more,
    )
}

fn render_entry(entry: &AwardHistoryEntry, rank: usize, award_slug: &str) -> String {
    let media = match entry.winner_picture.as_deref() {
        Some(picture) if is_safe_https_url(picture) => format!(
            r#"<div class="badge"><img src="{src}" alt="" loading="lazy"></div>"#,
            src = escape_html(picture),
        ),
        _ => format!(
            r#"<div class="badge"><span class="placeholder">{initial}</span></div>"#,
            initial = escape_html(&initials(&entry.winner_name)),
        ),
    };

    let stamp = if rank == 0 {
        r#"<span class="stamp">Current</span>"#
    } else {
        ""
    };

    let rank_class = if rank == 0 { " winner--first" } else { "" };
    let thumbs = render_entry_thumbs(entry, award_slug);
    let thumbs_class = if thumbs.is_empty() {
        ""
    } else {
        " winner--with-thumbs"
    };

    let period_label = if entry.win_count > 1 {
        format!(
            "{} &middot; {} wins",
            escape_html(&entry.period_key),
            entry.win_count
        )
    } else {
        escape_html(&entry.period_key)
    };

    let reel_link = award_reel_path(award_slug, &entry.period_key)
        .map(|href| {
            format!(
                r#"<a class="reel-pill-link" href="{href}">Share reel →</a>"#,
                href = escape_html(&href),
            )
        })
        .unwrap_or_default();

    format!(
        r#"<li class="winner{rank_class}{thumbs_class}"><div class="winner-id">{media}<div class="body">{stamp}<span class="period">{period_label}</span><a class="name" href="{url}">{name}</a>{reel_link}</div></div>{thumbs}</li>"#,
        rank_class = rank_class,
        thumbs_class = thumbs_class,
        media = media,
        stamp = stamp,
        period_label = period_label,
        url = escape_html(&entry.profile_url),
        name = escape_html(&entry.winner_name),
        reel_link = reel_link,
        thumbs = thumbs,
    )
}

fn render_entry_thumbs(entry: &AwardHistoryEntry, award_slug: &str) -> String {
    let reel_url = award_reel_path(award_slug, &entry.period_key);
    let cards: Vec<String> = entry
        .top_videos
        .iter()
        .take(PERIOD_TOP_VIDEOS_LIMIT)
        .filter(|video| {
            is_safe_https_url(&video.thumbnail) && is_safe_http_or_https_url(&video.video_url)
        })
        .map(|video| {
            let trimmed_title = video.title.trim();
            let label = if trimmed_title.is_empty() {
                format!("Watch top video from {}", entry.period_key)
            } else {
                trimmed_title.to_string()
            };
            let caption = if trimmed_title.is_empty() {
                String::new()
            } else {
                format!(
                    r#"<span class="thumb-title"><span class="thumb-title-text">{}</span></span>"#,
                    escape_html(trimmed_title)
                )
            };
            let media_attrs = match video.media_url.as_deref() {
                Some(media_url) if is_safe_https_url(media_url) => {
                    let reel_attr = reel_url
                        .as_deref()
                        .map(|href| format!(r#" data-reel-url="{}""#, escape_html(href)))
                        .unwrap_or_default();
                    format!(
                        r#" data-media-url="{media}" data-thumb-url="{thumb}" data-video-title="{title}" data-creator-name="{creator}" data-creator-url="{creator_url}" data-period-key="{period}"{reel_attr}"#,
                        media = escape_html(media_url),
                        thumb = escape_html(&video.thumbnail),
                        title = escape_html(trimmed_title),
                        creator = escape_html(&entry.winner_name),
                        creator_url = escape_html(&entry.profile_url),
                        period = escape_html(&entry.period_key),
                        reel_attr = reel_attr,
                    )
                }
                _ => String::new(),
            };
            format!(
                r#"<a class="thumb-card" href="{href}" title="{label}" aria-label="{label}"{media_attrs}><img src="{src}" alt="" loading="lazy"><span class="thumb-play" aria-hidden="true">▶</span>{caption}</a>"#,
                href = escape_html(&video.video_url),
                label = escape_html(&label),
                media_attrs = media_attrs,
                src = escape_html(&video.thumbnail),
                caption = caption,
            )
        })
        .collect();

    if cards.is_empty() {
        return String::new();
    }

    format!(
        r#"<div class="winner-thumbs" aria-label="Top videos from {period}">{cards}</div>"#,
        period = escape_html(&entry.period_key),
        cards = cards.join(""),
    )
}

fn is_safe_reel_segment(value: &str) -> bool {
    !value.is_empty()
        && !value.contains("..")
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn award_reel_path(award_slug: &str, period_key: &str) -> Option<String> {
    if is_safe_reel_segment(award_slug) && is_safe_reel_segment(period_key) {
        Some(format!("/reel/{award_slug}/{period_key}"))
    } else {
        None
    }
}

fn is_safe_https_url(value: &str) -> bool {
    if value.is_empty() || value != value.trim() || value.chars().any(char::is_control) {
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

fn is_safe_http_or_https_url(value: &str) -> bool {
    if value.is_empty() || value != value.trim() || value.chars().any(char::is_control) {
        return false;
    }
    let Ok(parsed) = Url::parse(value) else {
        return false;
    };
    matches!(parsed.scheme(), "https" | "http")
        && parsed.host_str().is_some()
        && parsed.username().is_empty()
        && parsed.password().is_none()
}

fn initials(name: &str) -> String {
    name.chars()
        .find(|character| !character.is_whitespace())
        .map(|character| character.to_uppercase().collect())
        .unwrap_or_else(|| "?".into())
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn page_css() -> &'static str {
    r#":root{--green:#27C58B;--dark:#07241B;--mint:#D0FBCB;--off:#F9F7F6;--yellow:#FFF140;--pink:#FF7FAF;--orange:#FF7640;--violet:#A3A9FF;--purple:#8568FF;color-scheme:dark}
*{box-sizing:border-box;margin:0;padding:0}
html,body{background:var(--dark);color:var(--off);font-family:'Inter',system-ui,-apple-system,sans-serif;font-size:17px;line-height:1.55;-webkit-font-smoothing:antialiased;text-rendering:geometricPrecision}
body{position:relative;overflow-x:hidden;min-height:100vh}
a{color:inherit;text-decoration:none}
img{display:block;max-width:100%}
h1,h2,h3,.display{font-family:'Bricolage Grotesque','Inter',sans-serif;font-weight:800;letter-spacing:-.02em;line-height:.95}
.shell{position:relative;z-index:2;max-width:1240px;margin:0 auto;padding:0 clamp(20px,4vw,48px)}
.splat{position:absolute;z-index:0;pointer-events:none;border-radius:50%;filter:blur(.5px)}
.splat--green{top:120px;right:-140px;width:340px;height:340px;background:var(--green);opacity:.9}
.splat--pink{top:calc(100vh + 120px);left:-110px;width:260px;height:260px;background:var(--pink);opacity:.85}
.splat--yellow{top:calc(180vh + 40px);right:-60px;width:200px;height:200px;background:var(--yellow);opacity:.8}
.topbar{display:flex;justify-content:space-between;align-items:center;padding:28px 0;gap:16px;flex-wrap:wrap}
.nav-right{display:inline-flex;align-items:center;gap:14px;flex-wrap:wrap}
.me-link{font-family:'Bricolage Grotesque',sans-serif;font-weight:700;font-size:.88rem;color:var(--off);padding:8px 14px;border:2px solid var(--green);border-radius:999px;transition:background .15s,color .15s}
.me-link:hover{background:var(--green);color:var(--dark)}
.brand{display:inline-flex;align-items:center;gap:12px;color:var(--off);font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:1.35rem;letter-spacing:-.01em}
.logomark{width:26px;height:26px;border-radius:50%;background:var(--green);border:2px solid var(--off);position:relative;display:inline-block}
.logomark::after{content:"";position:absolute;inset:5px;background:var(--dark);border-radius:50%}
.status{display:inline-flex;align-items:center;gap:10px;padding:8px 14px;border:1.5px solid var(--mint);border-radius:999px;font-weight:500;font-size:.85rem;color:var(--mint)}
.status .dot{width:8px;height:8px;border-radius:50%;background:var(--green);animation:pulse 1.8s ease-in-out infinite}
@keyframes pulse{0%,100%{opacity:1;transform:scale(1)}50%{opacity:.45;transform:scale(1.35)}}
.eyebrow{font-family:'Inter',sans-serif;font-weight:600;font-size:.92rem;color:var(--mint);margin:0}
.eyebrow--mint{color:var(--mint)}
.sticker{display:inline-block;padding:10px 18px;border-radius:999px;font-family:'Bricolage Grotesque',sans-serif;font-weight:700;font-size:1rem;color:var(--dark);border:2px solid var(--dark);transform:rotate(-3deg);box-shadow:4px 4px 0 var(--dark)}
.sticker--yellow{background:var(--yellow)}
.hero{padding:clamp(36px,6vw,88px) 0 clamp(48px,8vw,120px);position:relative}
.hero .eyebrow{margin-bottom:28px}
.hero h1{color:var(--off);font-size:clamp(3.2rem,11vw,10rem);max-width:16ch}
.hero h1 .punct{color:var(--green)}
.hero .lede{max-width:58ch;margin-top:32px;font-size:clamp(1.1rem,1.3vw,1.4rem);line-height:1.5;color:var(--mint);font-weight:400}
.showcase-callout{display:inline-flex;align-items:center;gap:14px;flex-wrap:wrap;margin-top:32px;padding:14px 20px;background:var(--mint);color:var(--dark);border:2px solid var(--dark);border-radius:20px;box-shadow:6px 6px 0 var(--yellow);transition:transform .18s cubic-bezier(.2,.7,.3,1),box-shadow .18s cubic-bezier(.2,.7,.3,1)}
.showcase-callout:hover{transform:translate(-3px,-3px);box-shadow:9px 9px 0 var(--yellow)}
.callout-pill{display:inline-block;padding:4px 12px;border-radius:999px;background:var(--dark);color:var(--yellow);font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:.82rem}
.callout-copy{font-size:1rem;color:var(--dark)}
.callout-copy b{font-family:'Bricolage Grotesque',sans-serif;font-weight:800}
.callout-arrow{font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:.95rem;color:var(--dark);padding-left:4px}
.hero-meta{margin-top:36px;display:flex;gap:14px 32px;flex-wrap:wrap;color:var(--mint);font-size:.92rem;font-weight:500}
.hero-meta b{color:var(--off);font-weight:700}
.award{padding:clamp(40px,7vw,88px) 0;border-top:2px solid rgba(208,251,203,.14);position:relative}
.award-head{display:grid;gap:14px;max-width:62ch;margin-bottom:36px}
.award .eyebrow{color:var(--green);font-weight:700}
.award--weekly .eyebrow{color:var(--yellow)}
.award--monthly .eyebrow{color:var(--pink)}
.award h2{color:var(--off);font-size:clamp(2.4rem,5vw,4.4rem)}
.award .deck{color:var(--mint);font-family:'Bricolage Grotesque',sans-serif;font-weight:500;font-size:clamp(1.25rem,1.7vw,1.7rem);line-height:1.25}
.series-cta{margin-top:6px}
.series-link{display:inline-flex;align-items:center;gap:8px;padding:10px 18px;border-radius:999px;border:2px solid var(--green);color:var(--off);font-family:'Bricolage Grotesque',sans-serif;font-weight:700;font-size:.95rem;transition:background .15s,color .15s,transform .15s}
.series-link:hover{background:var(--green);color:var(--dark);transform:translate(-2px,-2px)}
.award--weekly .series-link{border-color:var(--yellow)}
.award--weekly .series-link:hover{background:var(--yellow);color:var(--dark)}
.award--monthly .series-link{border-color:var(--pink)}
.award--monthly .series-link:hover{background:var(--pink);color:var(--dark)}
.winners{list-style:none;display:grid;gap:16px}
.winner{display:grid;grid-template-columns:1fr;gap:18px;align-items:center;padding:20px 24px;background:var(--off);color:var(--dark);border:2px solid var(--dark);border-radius:22px;transition:transform .18s cubic-bezier(.2,.7,.3,1),box-shadow .18s cubic-bezier(.2,.7,.3,1);box-shadow:6px 6px 0 var(--green)}
.winner--with-thumbs{grid-template-columns:minmax(220px,1fr) auto;gap:22px}
.winner-id{display:grid;grid-template-columns:auto 1fr;gap:20px;align-items:center;min-width:0}
.winner-thumbs{display:flex;gap:10px;align-items:center;justify-content:flex-end}
.thumb-card{position:relative;display:block;width:82px;aspect-ratio:9/14;border-radius:14px;overflow:hidden;border:2px solid var(--dark);background:var(--dark);box-shadow:3px 3px 0 var(--dark);transition:transform .16s ease,box-shadow .16s ease;flex-shrink:0}
.thumb-card:hover{transform:translate(-2px,-2px);box-shadow:5px 5px 0 var(--dark)}
.thumb-card img{width:100%;height:100%;object-fit:cover;display:block}
.thumb-play{position:absolute;top:6px;right:6px;width:22px;height:22px;border-radius:50%;background:rgba(7,36,27,.84);color:var(--yellow);display:grid;place-items:center;font-size:.64rem;line-height:1;border:1.5px solid rgba(249,247,246,.7)}
.thumb-title{position:absolute;left:0;right:0;bottom:0;padding:18px 6px 6px;background:linear-gradient(to top,rgba(7,36,27,.92),rgba(7,36,27,.45) 65%,transparent);color:var(--off);font-size:.66rem;font-weight:600;line-height:1.15}
.thumb-title-text{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
.explore-more{margin-top:20px;display:flex;justify-content:center}
.load-more-btn{appearance:none;cursor:pointer;font-family:'Bricolage Grotesque','Inter',sans-serif;font-weight:800;font-size:.98rem;color:var(--dark);background:var(--mint);border:2px solid var(--dark);border-radius:999px;padding:12px 24px;box-shadow:5px 5px 0 var(--green);transition:transform .16s cubic-bezier(.2,.7,.3,1),box-shadow .16s cubic-bezier(.2,.7,.3,1),opacity .16s ease}
.load-more-btn:hover:not(:disabled){transform:translate(-2px,-2px);box-shadow:7px 7px 0 var(--green)}
.load-more-btn:disabled{opacity:.7;cursor:wait}
.award--weekly .load-more-btn{background:var(--yellow);box-shadow:5px 5px 0 var(--pink)}
.award--weekly .load-more-btn:hover:not(:disabled){box-shadow:7px 7px 0 var(--pink)}
.award--monthly .load-more-btn{background:var(--pink);box-shadow:5px 5px 0 var(--violet)}
.award--monthly .load-more-btn:hover:not(:disabled){box-shadow:7px 7px 0 var(--violet)}
.winner:hover{transform:translate(-3px,-3px);box-shadow:9px 9px 0 var(--green)}
.winner--first{background:var(--mint);box-shadow:6px 6px 0 var(--yellow)}
.winner--first:hover{box-shadow:9px 9px 0 var(--yellow)}
.award--weekly .winner{box-shadow:6px 6px 0 var(--pink)}
.award--weekly .winner:hover{box-shadow:9px 9px 0 var(--pink)}
.award--weekly .winner--first{background:var(--yellow);box-shadow:6px 6px 0 var(--orange)}
.award--weekly .winner--first:hover{box-shadow:9px 9px 0 var(--orange)}
.award--monthly .winner{box-shadow:6px 6px 0 var(--violet)}
.award--monthly .winner:hover{box-shadow:9px 9px 0 var(--violet)}
.award--monthly .winner--first{background:var(--pink);box-shadow:6px 6px 0 var(--purple)}
.award--monthly .winner--first:hover{box-shadow:9px 9px 0 var(--purple)}
.badge{flex-shrink:0}
.badge img,.badge .placeholder{width:74px;height:74px;border-radius:50%;border:2px solid var(--dark);object-fit:cover;background:var(--green);display:block}
.badge .placeholder{display:grid;place-items:center;font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:1.9rem;color:var(--dark)}
.winner .body{display:flex;flex-direction:column;gap:4px;min-width:0}
.winner .stamp{align-self:flex-start;display:inline-block;background:var(--dark);color:var(--mint);padding:3px 10px;font-family:'Bricolage Grotesque',sans-serif;font-weight:700;font-size:.74rem;border-radius:999px;margin-bottom:4px}
.winner--first .stamp{background:var(--dark);color:var(--yellow)}
.award--weekly .winner--first .stamp{background:var(--dark);color:var(--pink)}
.award--monthly .winner--first .stamp{background:var(--dark);color:var(--violet)}
.winner .period{font-family:'Inter',sans-serif;font-weight:500;font-size:.82rem;color:var(--dark);opacity:.65;font-variant-numeric:tabular-nums;letter-spacing:0}
.winner .name{font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:clamp(1.4rem,2vw,1.95rem);color:var(--dark);line-height:1.05;overflow-wrap:anywhere;transition:color .15s}
.winner .name:hover{color:var(--dark);text-decoration:underline;text-decoration-thickness:3px;text-decoration-color:var(--pink);text-underline-offset:4px}
.reel-pill-link{align-self:flex-start;display:inline-flex;align-items:center;gap:5px;margin-top:4px;padding:4px 11px;border-radius:999px;border:1.5px solid var(--dark);background:rgba(7,36,27,.07);color:var(--dark);font-family:'Bricolage Grotesque','Inter',sans-serif;font-weight:700;font-size:.78rem;line-height:1.2;transition:background .15s,color .15s,transform .15s}
.reel-pill-link:hover{background:var(--dark);color:var(--mint);transform:translate(-1px,-1px)}
.winner--empty{padding:36px;text-align:left;font-family:'Bricolage Grotesque',sans-serif;font-weight:600;font-size:1.15rem;color:var(--mint);background:transparent;border:2px dashed rgba(208,251,203,.38);box-shadow:none;grid-template-columns:1fr}
.winner--empty:hover{transform:none;box-shadow:none}
.howto{padding:clamp(44px,7vw,96px) 0;border-top:2px solid rgba(208,251,203,.14);position:relative}
.howto h2{color:var(--off);margin:8px 0 32px;font-size:clamp(2rem,3.2vw,3.2rem);max-width:22ch}
.howto ol{list-style:none;display:grid;grid-template-columns:repeat(auto-fit,minmax(280px,1fr));gap:20px}
.howto li{padding:30px;background:var(--off);color:var(--dark);border:2px solid var(--dark);border-radius:22px;position:relative;box-shadow:6px 6px 0 var(--dark)}
.howto li:nth-child(1){box-shadow:6px 6px 0 var(--green)}
.howto li:nth-child(2){box-shadow:6px 6px 0 var(--pink)}
.howto li:nth-child(3){box-shadow:6px 6px 0 var(--yellow)}
.howto li:nth-child(4){box-shadow:6px 6px 0 var(--violet)}
.howto .n{font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:3.4rem;line-height:.85;color:var(--green);display:block;margin-bottom:14px}
.howto li:nth-child(2) .n{color:var(--pink)}
.howto li:nth-child(3) .n{color:var(--orange)}
.howto li:nth-child(4) .n{color:var(--purple)}
.howto li p{font-size:1.02rem;line-height:1.55;color:var(--dark)}
.foot{padding:52px 0 72px;border-top:2px solid rgba(208,251,203,.14);display:grid;grid-template-columns:1fr auto;gap:22px;align-items:center;color:var(--mint);font-size:.98rem}
.foot p{max-width:64ch}
.foot a{color:var(--off);border-bottom:1.5px solid rgba(249,247,246,.35);padding-bottom:1px;transition:color .15s,border-color .15s}
.foot a:hover{color:var(--green);border-bottom-color:var(--green)}
.foot nav{display:flex;gap:22px;flex-wrap:wrap}
body.modal-open{overflow:hidden}
.video-modal{position:fixed;inset:0;z-index:1000;display:grid;place-items:center;padding:clamp(12px,3vw,28px);background:rgba(4,20,15,.88);backdrop-filter:blur(10px);-webkit-backdrop-filter:blur(10px)}
.video-modal-dialog{width:min(520px,100%);max-height:94vh;display:flex;flex-direction:column;gap:12px;background:var(--dark);color:var(--off);border:2px solid var(--mint);border-radius:24px;padding:16px;box-shadow:8px 8px 0 var(--green)}
.video-modal-head{display:flex;align-items:center;justify-content:space-between;gap:12px}
.video-modal-meta{display:flex;align-items:center;gap:8px;flex-wrap:wrap;min-width:0}
.video-modal-creator{font-family:'Bricolage Grotesque','Inter',sans-serif;font-weight:800;font-size:1.1rem;color:var(--off);overflow-wrap:anywhere}
.video-modal-creator:hover{text-decoration:underline;text-decoration-color:var(--pink);text-underline-offset:3px}
.video-modal-period{font-size:.78rem;font-weight:600;padding:3px 10px;border-radius:999px;background:rgba(208,251,203,.14);color:var(--mint);font-variant-numeric:tabular-nums}
.video-modal-count{font-size:.78rem;font-weight:600;color:var(--yellow);font-variant-numeric:tabular-nums}
.video-modal-close{appearance:none;cursor:pointer;width:36px;height:36px;flex-shrink:0;border-radius:50%;border:2px solid var(--mint);background:transparent;color:var(--off);font-size:1.25rem;line-height:1;display:grid;place-items:center;transition:background .15s,color .15s}
.video-modal-close:hover{background:var(--mint);color:var(--dark)}
.video-modal-stage{position:relative;display:grid;place-items:center;background:#020d0a;border-radius:16px;overflow:hidden;border:2px solid rgba(208,251,203,.25)}
.video-modal-player{width:100%;max-height:min(68vh,620px);display:block;background:#020d0a;object-fit:contain}
.video-modal-nav{appearance:none;cursor:pointer;position:absolute;top:50%;transform:translateY(-50%);width:42px;height:42px;border-radius:50%;border:2px solid var(--off);background:rgba(7,36,27,.82);color:var(--yellow);font-size:1.45rem;line-height:1;display:grid;place-items:center;transition:background .15s,color .15s,transform .15s}
.video-modal-nav:hover{background:var(--yellow);color:var(--dark);border-color:var(--dark)}
.video-modal-nav--prev{left:10px}
.video-modal-nav--next{right:10px}
.video-modal-foot{display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap}
.video-modal-title{font-size:.95rem;font-weight:600;color:var(--off);min-width:0;flex:1 1 200px}
.video-modal-actions{display:inline-flex;align-items:center;gap:8px;flex-wrap:wrap}
.video-modal-reel{display:inline-flex;align-items:center;gap:6px;padding:8px 14px;border-radius:999px;background:var(--mint);color:var(--dark);border:2px solid var(--dark);font-family:'Bricolage Grotesque','Inter',sans-serif;font-weight:800;font-size:.84rem;white-space:nowrap;box-shadow:3px 3px 0 var(--pink);transition:transform .15s}
.video-modal-reel:hover{transform:translate(-1px,-1px)}
.video-modal-open{display:inline-flex;align-items:center;gap:6px;padding:8px 14px;border-radius:999px;background:var(--yellow);color:var(--dark);border:2px solid var(--dark);font-family:'Bricolage Grotesque','Inter',sans-serif;font-weight:800;font-size:.84rem;white-space:nowrap;box-shadow:3px 3px 0 var(--green);transition:transform .15s}
.video-modal-open:hover{transform:translate(-1px,-1px)}
@keyframes rise{from{opacity:0;transform:translateY(14px)}to{opacity:1;transform:none}}
.topbar,.hero,.award,.howto,.foot{animation:rise .7s cubic-bezier(.22,.7,.25,1) both}
.hero{animation-delay:.05s}
.award:nth-of-type(1){animation-delay:.1s}
.award:nth-of-type(2){animation-delay:.16s}
.award:nth-of-type(3){animation-delay:.22s}
.howto{animation-delay:.28s}
.foot{animation-delay:.34s}
@media (max-width:760px){
  .winner,.winner--with-thumbs{grid-template-columns:1fr;gap:14px;padding:18px}
  .winner-id{gap:14px}
  .winner-thumbs{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px;width:100%}
  .thumb-card{width:100%}
  .topbar{padding:18px 0}
  .hero{padding:24px 0 60px}
  .foot{grid-template-columns:1fr}
}
@media (prefers-reduced-motion:reduce){
  .status .dot,.topbar,.hero,.award,.howto,.foot,.winner,.showcase-callout,.thumb-card,.load-more-btn,.reel-pill-link,.video-modal-reel,.video-modal-open{animation:none;transition:none}
  .winner:hover,.showcase-callout:hover,.thumb-card:hover,.load-more-btn:hover:not(:disabled),.reel-pill-link:hover,.video-modal-reel:hover,.video-modal-open:hover{transform:none}
}"#
}
