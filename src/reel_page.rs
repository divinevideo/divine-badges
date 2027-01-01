use chrono::{DateTime, Utc};
use serde::Serialize;
use url::Url;

use crate::awards::{
    award_catalog, DIVINER_OF_THE_YEAR_2026_AWARD, TOP_10_2026_BADGE_IMAGE_URL,
    TOP_10_DIVINER_2026_AWARD, YEAR_2026_BADGE_IMAGE_URL,
};
use crate::config::creator_link_for_base;
use crate::eligibility::{is_diviner_award_hidden_creator, migrated_creator_account};
use crate::error::AppError;
use crate::landing_page::AwardVideoThumb;
use crate::period::period_bounds_for_key;
use crate::ports::{AwardRepository, PeriodTopVideosClient};
use crate::showcase_2026::{Showcase2026Snapshot, ShowcaseStatus};
use crate::showcase_page::{film_actions, film_rank};

const PERIOD_TOP_VIDEOS_LIMIT: usize = 3;
const DEFAULT_OG_IMAGE_URL: &str = "https://divine.video/og.png";
const FALLBACK_PUBLIC_URL: &str = "https://badges.divine.video";
const FALLBACK_CREATOR_URL: &str = "https://divine.video";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HighlightReelView {
    pub award_title: String,
    pub award_slug: String,
    pub period_label: String,
    pub creator_name: String,
    pub creator_picture: Option<String>,
    pub creator_profile_url: String,
    pub reel_canonical_url: String,
    pub badge_url: Option<String>,
    pub reel_mp4_url: Option<String>,
    pub videos: Vec<AwardVideoThumb>,
    pub preview: bool,
}

pub fn validate_reel_mp4_url(value: &str) -> Result<String, AppError> {
    if value.is_empty() {
        return Err(AppError::Config("reel_mp4_url must not be empty".into()));
    }
    if value
        .chars()
        .any(|ch| ch.is_whitespace() || ch.is_control())
    {
        return Err(AppError::Config(
            "reel_mp4_url must not contain whitespace or control characters".into(),
        ));
    }
    let parsed = Url::parse(value)
        .map_err(|err| AppError::Config(format!("invalid reel_mp4_url: {err}")))?;
    if parsed.scheme() != "https" {
        return Err(AppError::Config("reel_mp4_url must use https://".into()));
    }
    if parsed.host_str().is_none() {
        return Err(AppError::Config("reel_mp4_url must include a host".into()));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(AppError::Config(
            "reel_mp4_url must not include credentials".into(),
        ));
    }
    Ok(value.to_string())
}

pub fn showcase_2026_reel_is_public(snapshot: &Showcase2026Snapshot, now: DateTime<Utc>) -> bool {
    snapshot.is_public_at(now)
}

pub async fn build_award_reel_view<R: AwardRepository, V: PeriodTopVideosClient>(
    repository: &R,
    videos: &V,
    award_slug: &str,
    period_key: &str,
    creator_base_url: &str,
    public_base_url: &str,
) -> Result<Option<HighlightReelView>, AppError> {
    let Some(award) = award_catalog()
        .into_iter()
        .find(|candidate| candidate.slug == award_slug)
    else {
        return Ok(None);
    };
    let Some((start, end)) = period_bounds_for_key(award.slug, period_key) else {
        return Ok(None);
    };
    if !is_canonical_period_key(award.slug, period_key, start) {
        return Ok(None);
    }

    let Some(mut run) = repository
        .load_completed_run_for_period(award.slug, period_key)
        .await?
    else {
        return Ok(None);
    };

    let Some(raw_pubkey) = run.winner_pubkey.as_deref() else {
        return Ok(None);
    };
    let raw_key = raw_pubkey.trim().to_ascii_lowercase();
    if raw_key.is_empty() || is_diviner_award_hidden_creator(&raw_key) {
        return Ok(None);
    }

    let (canonical_pubkey, was_migrated) =
        if let Some(migration) = migrated_creator_account(&raw_key) {
            if is_diviner_award_hidden_creator(migration.new_pubkey) {
                return Ok(None);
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

    let thumbs = fetch_winner_thumbs(videos, &canonical_pubkey, start, end, was_migrated).await;
    let trimmed_creator_base = creator_base_url.trim().trim_end_matches('/');
    let top_videos = thumbs
        .into_iter()
        .take(PERIOD_TOP_VIDEOS_LIMIT)
        .filter_map(|video| {
            let video_url = safe_video_url(trimmed_creator_base, &video.event_id)?;
            let thumbnail = is_safe_https_url(&video.thumbnail)
                .then_some(video.thumbnail)
                .unwrap_or_default();
            let media_url = video
                .media_url
                .and_then(|url| is_safe_https_url(&url).then_some(url));
            Some(AwardVideoThumb {
                title: video.title.trim().to_string(),
                thumbnail,
                video_url,
                media_url,
            })
        })
        .collect();

    let creator_name = run
        .winner_display_name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .or_else(|| {
            run.winner_name
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
        })
        .map(str::to_string)
        .unwrap_or_else(|| canonical_pubkey.chars().take(8).collect());

    let creator_picture = run
        .winner_picture
        .and_then(|picture| is_safe_https_url(&picture).then_some(picture));
    let creator_profile_url = creator_link_for_base(
        creator_base_url,
        run.winner_nip05.as_deref(),
        &canonical_pubkey,
    );
    let trimmed_public_base = public_base_url.trim().trim_end_matches('/');
    let reel_canonical_url = format!("{trimmed_public_base}/reel/{}/{}", award.slug, period_key);
    let reel_mp4_url = run
        .reel_mp4_url
        .and_then(|url| is_safe_https_url(&url).then_some(url));

    Ok(Some(HighlightReelView {
        award_title: award.badge_name.to_string(),
        award_slug: award.slug.to_string(),
        period_label: run.period_key,
        creator_name,
        creator_picture,
        creator_profile_url,
        reel_canonical_url,
        badge_url: None,
        reel_mp4_url,
        videos: top_videos,
        preview: false,
    }))
}

pub fn build_showcase_2026_reel_view(
    snapshot: &Showcase2026Snapshot,
    rank: u8,
    creator_base_url: &str,
    public_base_url: &str,
    issuer_pubkey: Option<&str>,
) -> Option<HighlightReelView> {
    if !(1..=10).contains(&rank) {
        return None;
    }
    let creator = snapshot.entries.iter().find(|entry| entry.rank == rank)?;
    if is_diviner_award_hidden_creator(&creator.pubkey) {
        return None;
    }

    let (award_title, award_slug, badge_d_tag) = if rank == 1 {
        (
            DIVINER_OF_THE_YEAR_2026_AWARD.badge_name.to_string(),
            DIVINER_OF_THE_YEAR_2026_AWARD.slug.to_string(),
            DIVINER_OF_THE_YEAR_2026_AWARD.d_tag,
        )
    } else {
        (
            format!("#{rank} · Top 10 Diviner of 2026"),
            TOP_10_DIVINER_2026_AWARD.slug.to_string(),
            TOP_10_DIVINER_2026_AWARD.d_tag,
        )
    };

    let trimmed_creator_base = creator_base_url.trim().trim_end_matches('/');
    let trimmed_public_base = public_base_url.trim().trim_end_matches('/');
    let reel_canonical_url = format!("{trimmed_public_base}/reel/2026/{rank}");
    let badge_url = issuer_pubkey
        .map(str::trim)
        .filter(|pubkey| is_64_ascii_hex(pubkey))
        .map(|issuer| {
            let normalized = issuer.to_ascii_lowercase();
            if trimmed_public_base.is_empty() {
                format!("/b/30009:{normalized}:{badge_d_tag}")
            } else {
                format!("{trimmed_public_base}/b/30009:{normalized}:{badge_d_tag}")
            }
        });

    let videos = creator
        .highlighted_videos()
        .into_iter()
        .take(PERIOD_TOP_VIDEOS_LIMIT)
        .filter_map(|video| {
            let video_url = safe_video_url(trimmed_creator_base, &video.event_id)?;
            let thumbnail = is_safe_https_url(&video.thumbnail)
                .then(|| video.thumbnail.clone())
                .unwrap_or_default();
            let media_url = is_safe_https_url(&video.media_url).then(|| video.media_url.clone());
            Some(AwardVideoThumb {
                title: video.title.trim().to_string(),
                thumbnail,
                video_url,
                media_url,
            })
        })
        .collect();

    let creator_picture = is_safe_https_url(&creator.picture).then(|| creator.picture.clone());
    let creator_profile_url =
        creator_link_for_base(creator_base_url, creator.nip05.as_deref(), &creator.pubkey);
    let reel_mp4_url = (is_safe_https_url(&creator.reel_mp4_url)
        && film_rank(&creator.reel_mp4_url).is_none_or(|film| film == rank))
    .then(|| creator.reel_mp4_url.clone());

    Some(HighlightReelView {
        award_title,
        award_slug,
        period_label: "2026".to_string(),
        creator_name: creator.best_display_name(),
        creator_picture,
        creator_profile_url,
        reel_canonical_url,
        badge_url,
        reel_mp4_url,
        videos,
        preview: snapshot.status == ShowcaseStatus::Preview,
    })
}

struct PlayableClip<'a> {
    media_url: &'a str,
    thumb_url: &'a str,
    title: String,
    watch_url: String,
}

pub fn render_reel_page(view: &HighlightReelView) -> String {
    let canonical_url = if is_safe_http_or_https_url(&view.reel_canonical_url) {
        view.reel_canonical_url.as_str()
    } else {
        FALLBACK_PUBLIC_URL
    };
    let profile_url = if is_safe_http_or_https_url(&view.creator_profile_url) {
        view.creator_profile_url.as_str()
    } else {
        FALLBACK_CREATOR_URL
    };
    let safe_picture = view
        .creator_picture
        .as_deref()
        .filter(|url| is_safe_https_url(url));
    let safe_mp4 = view
        .reel_mp4_url
        .as_deref()
        .filter(|url| is_safe_https_url(url));
    let safe_badge_url = view
        .badge_url
        .as_deref()
        .filter(|url| is_safe_relative_or_http_url(url));

    let award_summary = format_award_summary(&view.award_title, &view.period_label);
    let page_title = format!("{} · {} · Divine", view.creator_name, award_summary);
    let share_title = format!("{} — {} on Divine", view.creator_name, award_summary);
    let description = format!(
        "Watch {}'s highlight reel for {} on Divine. Real human creators making real loops.",
        view.creator_name, award_summary
    );

    let is_showcase_2026 = view.award_slug == DIVINER_OF_THE_YEAR_2026_AWARD.slug
        || view.award_slug == TOP_10_DIVINER_2026_AWARD.slug;
    let film = safe_mp4.and_then(film_rank).filter(|_| is_showcase_2026);
    let og_image = film
        .map(|rank| format!("https://badges.divine.video/films/diviner-2026-{rank}.jpg"))
        .unwrap_or_else(|| select_og_image(view, safe_picture).to_owned());
    let og_video_tags = match safe_mp4 {
        Some(mp4_url) => format!(
            r#"<meta property="og:video" content="{mp4}"><meta property="og:video:type" content="video/mp4">"#,
            mp4 = escape_html(mp4_url),
        ),
        None => String::new(),
    };

    let showcase_nav_link = if is_showcase_2026 {
        r#"<a class="nav-pill" href="/2026">2026 Showcase</a>"#
    } else {
        ""
    };
    let preview_banner = if view.preview {
        r#"<aside class="preview-banner" role="status"><span class="preview-pill">Preview</span><p>Preview highlight reel. Final 2026 results lock at <b>2027-01-01 00:00 NZDT</b> (2026-12-31 11:00 UTC).</p></aside>"#
    } else {
        ""
    };

    let playable_clips: Vec<PlayableClip<'_>> = view
        .videos
        .iter()
        .filter_map(|video| {
            let media_url = video
                .media_url
                .as_deref()
                .filter(|u| is_safe_https_url(u))?;
            let thumb_url = if is_safe_https_url(&video.thumbnail) {
                video.thumbnail.as_str()
            } else {
                ""
            };
            let watch_url = if is_safe_http_or_https_url(&video.video_url) {
                video.video_url.clone()
            } else {
                profile_url.to_string()
            };
            Some((media_url, thumb_url, video.title.trim(), watch_url))
        })
        .enumerate()
        .map(|(idx, (media_url, thumb_url, raw_title, watch_url))| {
            let title = if raw_title.is_empty() {
                format!("Highlight loop #{}", idx + 1)
            } else {
                raw_title.to_string()
            };
            PlayableClip {
                media_url,
                thumb_url,
                title,
                watch_url,
            }
        })
        .collect();

    let stage_html = match film {
        Some(rank) => format!(
            r#"<div class="reel-stage"><div class="reel-stage-frame">
<video class="annual-film" controls playsinline preload="none" aria-label="One-minute highlight reel" src="/films/diviner-2026-{rank}.mp4" poster="/films/diviner-2026-{rank}.jpg"></video>
</div><a class="reel-stage-watch" href="/2026#creator-{rank}">Watch the original clips →</a></div>"#
        ),
        None => render_stage(&playable_clips, view, safe_picture, profile_url),
    };
    let film_assets = if film.is_some() {
        r#"<link rel="stylesheet" href="/films/share.css"><script type="module" src="/films/share.js"></script>"#
    } else {
        ""
    };
    let blurb = if film.is_some() {
        "One minute of highlights, introduced by BennyGoBoom!"
    } else {
        "Celebrated for sparking positive reactions, comments, and reposts from real people across Divine. No slop. No bots. Real humans making real loops."
    };
    let avatar_html = render_avatar(safe_picture, &view.creator_name, "avatar");
    let download_action = match (film, safe_mp4) {
        (Some(rank), _) => film_actions(Some(rank), false),
        (None, Some(mp4_url)) => format!(
            r#"<a class="reel-download-btn" href="{href}" download>Download reel (MP4)</a>"#,
            href = escape_html(mp4_url),
        ),
        (None, None) => String::new(),
    };
    let share_link = if film.is_some() {
        String::new()
    } else {
        format!(
            r#"<button type="button" class="reel-share-btn" data-share-url="{canonical_url}" data-share-title="{share_title}">Share link</button>"#,
            canonical_url = escape_html(canonical_url),
            share_title = escape_html(&share_title),
        )
    };
    let badge_action = match safe_badge_url {
        Some(url) => format!(
            r#"<a class="btn btn--badge" href="{href}">View NIP-58 badge →</a>"#,
            href = escape_html(url),
        ),
        None => String::new(),
    };
    let period_pill = if !view.period_label.trim().is_empty() {
        format!(
            r#"<span class="period-pill">{}</span>"#,
            escape_html(view.period_label.trim()),
        )
    } else {
        String::new()
    };

    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{page_title}</title><meta name="description" content="{description}"><link rel="canonical" href="{canonical_url}"><meta property="og:title" content="{page_title}"><meta property="og:description" content="{description}"><meta property="og:type" content="website"><meta property="og:url" content="{canonical_url}"><meta property="og:image" content="{og_image}">{og_video_tags}<meta name="twitter:card" content="summary_large_image"><meta name="twitter:title" content="{page_title}"><meta name="twitter:description" content="{description}"><meta name="twitter:image" content="{og_image}"><link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin><link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Bricolage+Grotesque:opsz,wght@12..96,500;12..96,700;12..96,800&family=Inter:wght@400;500;600;700&display=swap"><style>{css}</style>{film_assets}</head><body><div class="splat splat--green"></div><div class="splat splat--yellow"></div><div class="splat splat--pink"></div><main class="shell"><nav class="topbar"><a class="brand" href="https://divine.video"><img src="/films/divine.svg" alt="Divine" width="108" height="29"></a><span class="nav-right"><a class="nav-pill" href="/">All awards</a>{showcase_nav_link}<a class="me-link" href="/me">My badges →</a></span></nav>{preview_banner}<section class="reel-layout" aria-label="Creator highlight reel">{stage_html}<div class="reel-info"><div class="reel-kicker"><span class="sticker sticker--yellow">{award_title}</span>{period_pill}</div><header class="creator-head">{avatar_html}<div class="creator-meta"><p class="eyebrow">Diviner Highlight Reel</p><h1><a href="{profile_url}" target="_blank" rel="noopener noreferrer">{creator_name}</a></h1></div></header><p class="reel-blurb">{blurb}</p><div class="reel-actions">{download_action}{share_link}<a class="btn btn--primary" href="{profile_url}" target="_blank" rel="noopener noreferrer">Visit creator profile →</a>{badge_action}</div></div></section><footer class="foot"><p>Built at <a href="https://divine.video">divine.video</a>. Open source. Own what you make. Joyscrolling.</p><nav><a href="/">awards</a><a href="/me">my badges</a><a href="/healthz">health</a><a href="https://github.com/divinevideo/divine-badges">source</a><a href="https://divine.video">divine.video</a></nav></footer></main><script type="module" src="/app/views/reel.js"></script></body></html>"#,
        page_title = escape_html(&page_title),
        description = escape_html(&description),
        canonical_url = escape_html(canonical_url),
        og_image = escape_html(&og_image),
        og_video_tags = og_video_tags,
        css = page_css(),
        showcase_nav_link = showcase_nav_link,
        preview_banner = preview_banner,
        stage_html = stage_html,
        award_title = escape_html(&view.award_title),
        period_pill = period_pill,
        avatar_html = avatar_html,
        profile_url = escape_html(profile_url),
        creator_name = escape_html(&view.creator_name),
        download_action = download_action,
        badge_action = badge_action,
    )
}

fn render_stage(
    playable_clips: &[PlayableClip<'_>],
    view: &HighlightReelView,
    safe_picture: Option<&str>,
    profile_url: &str,
) -> String {
    let Some(first) = playable_clips.first() else {
        let trophy_avatar =
            render_avatar(safe_picture, &view.creator_name, "avatar avatar--trophy");
        let period_text = if view.period_label.trim().is_empty() {
            String::new()
        } else {
            format!(
                r#"<span class="trophy-period">{}</span>"#,
                escape_html(view.period_label.trim()),
            )
        };
        return format!(
            r#"<div class="reel-stage reel-stage--empty"><div class="reel-empty-trophy"><span class="trophy-kicker">{award_title}</span>{trophy_avatar}<h2>{creator_name}</h2>{period_text}<p class="trophy-copy">No playable highlight clips are attached to this trophy yet, but the full creator catalog lives on divine.video.</p><a class="reel-stage-watch" href="{profile_url}" target="_blank" rel="noopener noreferrer">Open on divine.video ↗</a></div></div>"#,
            award_title = escape_html(&view.award_title),
            trophy_avatar = trophy_avatar,
            creator_name = escape_html(&view.creator_name),
            period_text = period_text,
            profile_url = escape_html(profile_url),
        );
    };

    let loop_attr = if playable_clips.len() == 1 {
        " loop"
    } else {
        ""
    };
    let poster_attr = if !first.thumb_url.is_empty() {
        format!(r#" poster="{}""#, escape_html(first.thumb_url))
    } else {
        String::new()
    };

    let clip_buttons = playable_clips
        .iter()
        .enumerate()
        .map(|(idx, clip)| {
            let is_active = idx == 0;
            let class_name = if is_active {
                "reel-clip-btn reel-clip-btn--active"
            } else {
                "reel-clip-btn"
            };
            let aria_pressed = if is_active { "true" } else { "false" };
            let clip_number = idx + 1;
            format!(
                r#"<button type="button" class="{class_name}" aria-pressed="{aria_pressed}" data-clip-index="{idx}" data-media-url="{media}" data-thumb-url="{thumb}" data-video-title="{title}" data-watch-url="{watch}">{clip_number}</button>"#,
                class_name = class_name,
                aria_pressed = aria_pressed,
                idx = idx,
                media = escape_html(clip.media_url),
                thumb = escape_html(clip.thumb_url),
                title = escape_html(&clip.title),
                watch = escape_html(&clip.watch_url),
                clip_number = clip_number,
            )
        })
        .collect::<Vec<_>>()
        .join("");

    let autoplay_toggle = if playable_clips.len() >= 2 {
        r#"<button type="button" class="reel-autoplay-btn" aria-pressed="true">Auto-advance: On</button>"#
    } else {
        ""
    };

    format!(
        r#"<div class="reel-stage"><div class="reel-stage-frame"><video class="reel-stage-player" controls autoplay playsinline{loop_attr} src="{src}"{poster_attr}></video></div><div class="reel-stage-controls"><div class="reel-clip-pills" role="group" aria-label="Highlight clips">{clip_buttons}</div>{autoplay_toggle}</div><div class="reel-stage-meta"><p class="reel-stage-title">{title}</p><a class="reel-stage-watch" href="{watch_url}" target="_blank" rel="noopener noreferrer">Open on divine.video ↗</a></div></div>"#,
        loop_attr = loop_attr,
        src = escape_html(first.media_url),
        poster_attr = poster_attr,
        clip_buttons = clip_buttons,
        autoplay_toggle = autoplay_toggle,
        title = escape_html(&first.title),
        watch_url = escape_html(&first.watch_url),
    )
}

fn select_og_image<'a>(view: &'a HighlightReelView, safe_picture: Option<&'a str>) -> &'a str {
    if let Some(thumb) = view
        .videos
        .iter()
        .map(|video| video.thumbnail.as_str())
        .find(|thumb| is_safe_https_url(thumb))
    {
        return thumb;
    }
    if let Some(picture) = safe_picture {
        return picture;
    }
    if view.award_slug == DIVINER_OF_THE_YEAR_2026_AWARD.slug {
        YEAR_2026_BADGE_IMAGE_URL
    } else if view.award_slug == TOP_10_DIVINER_2026_AWARD.slug {
        TOP_10_2026_BADGE_IMAGE_URL
    } else {
        DEFAULT_OG_IMAGE_URL
    }
}

fn format_award_summary(award_title: &str, period_label: &str) -> String {
    let trimmed_title = award_title.trim();
    let trimmed_period = period_label.trim();
    if trimmed_period.is_empty() || trimmed_title.contains(trimmed_period) {
        trimmed_title.to_string()
    } else {
        format!("{trimmed_title} ({trimmed_period})")
    }
}

fn render_avatar(picture: Option<&str>, display_name: &str, wrapper_class: &str) -> String {
    if let Some(src) = picture {
        format!(
            r#"<div class="{wrapper_class}"><img src="{src}" alt="" loading="lazy"></div>"#,
            wrapper_class = wrapper_class,
            src = escape_html(src),
        )
    } else {
        format!(
            r#"<div class="{wrapper_class}"><span class="placeholder">{initial}</span></div>"#,
            wrapper_class = wrapper_class,
            initial = escape_html(&initials(display_name)),
        )
    }
}

async fn fetch_winner_thumbs<V: PeriodTopVideosClient>(
    videos: &V,
    pubkey: &str,
    start: DateTime<Utc>,
    end: DateTime<Utc>,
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
                DateTime::<Utc>::UNIX_EPOCH,
                Utc::now(),
                PERIOD_TOP_VIDEOS_LIMIT,
            )
            .await
            .unwrap_or_default();
    }
    thumbs
}

fn is_canonical_period_key(award_slug: &str, period_key: &str, start: DateTime<Utc>) -> bool {
    match award_slug {
        "diviner_of_the_day" => start.format("%F").to_string() == period_key,
        "diviner_of_the_week" => start.format("%G-W%V").to_string() == period_key,
        "diviner_of_the_month" => start.format("%Y-%m").to_string() == period_key,
        _ => false,
    }
}

fn safe_video_url(creator_base_url: &str, event_id: &str) -> Option<String> {
    if !is_64_ascii_hex(event_id) {
        return None;
    }
    let trimmed_base = creator_base_url.trim().trim_end_matches('/');
    if !is_safe_http_or_https_url(trimmed_base) {
        return None;
    }
    Some(format!(
        "{trimmed_base}/video/{}",
        event_id.to_ascii_lowercase()
    ))
}

fn is_64_ascii_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_safe_https_url(value: &str) -> bool {
    if value.is_empty()
        || value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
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
    if value.is_empty()
        || value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
    {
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

fn is_safe_relative_or_http_url(value: &str) -> bool {
    if is_safe_http_or_https_url(value) {
        return true;
    }
    value.starts_with('/')
        && !value.starts_with("//")
        && !value
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control())
}

fn initials(name: &str) -> String {
    name.chars()
        .find(|character| character.is_alphanumeric())
        .or_else(|| name.chars().find(|character| !character.is_whitespace()))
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
h1,h2,h3,.display{font-family:'Bricolage Grotesque','Inter',sans-serif;font-weight:800;letter-spacing:-.02em;line-height:.98}
.shell{position:relative;z-index:2;max-width:1160px;margin:0 auto;padding:0 clamp(18px,4vw,44px)}
.splat{position:absolute;z-index:0;pointer-events:none;border-radius:50%;filter:blur(.5px)}
.splat--green{top:70px;right:-140px;width:340px;height:340px;background:var(--green);opacity:.82}
.splat--yellow{top:460px;left:-120px;width:230px;height:230px;background:var(--yellow);opacity:.78}
.splat--pink{bottom:120px;right:-90px;width:250px;height:250px;background:var(--pink);opacity:.78}
.topbar{display:flex;justify-content:space-between;align-items:center;padding:26px 0;gap:16px;flex-wrap:wrap}
.nav-right{display:inline-flex;align-items:center;gap:12px;flex-wrap:wrap}
.nav-pill{font-family:'Bricolage Grotesque',sans-serif;font-weight:700;font-size:.88rem;color:var(--mint);padding:8px 14px;border:1.5px solid rgba(208,251,203,.5);border-radius:999px;transition:background .15s,color .15s,border-color .15s}
.nav-pill:hover{background:var(--mint);color:var(--dark);border-color:var(--mint)}
.me-link{font-family:'Bricolage Grotesque',sans-serif;font-weight:700;font-size:.88rem;color:var(--off);padding:8px 14px;border:2px solid var(--green);border-radius:999px;transition:background .15s,color .15s}
.me-link:hover{background:var(--green);color:var(--dark)}
.brand{display:inline-flex;align-items:center;gap:12px;color:var(--off);font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:1.35rem;letter-spacing:-.01em}
.logomark{width:26px;height:26px;border-radius:50%;background:var(--green);border:2px solid var(--off);position:relative;display:inline-block}
.logomark::after{content:"";position:absolute;inset:5px;background:var(--dark);border-radius:50%}
.preview-banner{display:flex;align-items:center;gap:14px;flex-wrap:wrap;padding:14px 20px;margin:4px 0 20px;background:var(--yellow);color:var(--dark);border:2px solid var(--dark);border-radius:18px;box-shadow:5px 5px 0 var(--orange);font-size:.95rem}
.preview-pill{display:inline-block;padding:4px 12px;border-radius:999px;background:var(--dark);color:var(--yellow);font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:.78rem;letter-spacing:.03em;text-transform:uppercase}
.reel-layout{display:grid;grid-template-columns:minmax(290px,420px) minmax(0,1fr);gap:clamp(24px,4vw,44px);align-items:start;padding:12px 0 56px}
.reel-stage{background:#041711;border:2px solid var(--mint);border-radius:28px;padding:16px;box-shadow:8px 8px 0 var(--green);display:flex;flex-direction:column;gap:14px}
.reel-stage--empty{background:var(--mint);color:var(--dark);border-color:var(--dark);box-shadow:8px 8px 0 var(--yellow);padding:clamp(24px,4vw,36px)}
.reel-stage-frame{position:relative;width:100%;aspect-ratio:9/16;max-height:74vh;background:#020d0a;border-radius:20px;overflow:hidden;border:2px solid rgba(208,251,203,.28);display:grid;place-items:center}
.reel-stage-player{width:100%;height:100%;display:block;object-fit:contain;background:#020d0a}
.reel-stage-controls{display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap}
.reel-clip-pills{display:inline-flex;align-items:center;gap:8px;flex-wrap:wrap}
.reel-clip-btn{appearance:none;cursor:pointer;min-width:40px;height:40px;padding:0 14px;border-radius:999px;border:2px solid var(--mint);background:transparent;color:var(--off);font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:.95rem;transition:transform .15s,background .15s,color .15s,border-color .15s}
.reel-clip-btn:hover{transform:translate(-1px,-1px);background:rgba(208,251,203,.16)}
.reel-clip-btn--active{background:var(--yellow);color:var(--dark);border-color:var(--dark);box-shadow:3px 3px 0 var(--pink)}
.reel-clip-btn--active:hover{background:var(--yellow);color:var(--dark)}
.reel-autoplay-btn{appearance:none;cursor:pointer;padding:8px 14px;border-radius:999px;border:1.5px solid rgba(208,251,203,.45);background:rgba(208,251,203,.1);color:var(--mint);font-family:'Inter',sans-serif;font-weight:600;font-size:.82rem;transition:background .15s,color .15s,border-color .15s}
.reel-autoplay-btn:hover{background:var(--mint);color:var(--dark);border-color:var(--mint)}
.reel-stage-meta{display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap;padding-top:4px;border-top:1.5px solid rgba(208,251,203,.16)}
.reel-stage-title{font-weight:600;font-size:.96rem;color:var(--off);min-width:0;flex:1 1 180px;overflow-wrap:anywhere}
.reel-stage-watch{display:inline-flex;align-items:center;gap:6px;padding:9px 16px;border-radius:999px;background:var(--yellow);color:var(--dark);border:2px solid var(--dark);font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:.88rem;white-space:nowrap;box-shadow:3px 3px 0 var(--green);transition:transform .15s,box-shadow .15s}
.reel-stage-watch:hover{transform:translate(-2px,-2px);box-shadow:5px 5px 0 var(--green)}
.reel-empty-trophy{display:flex;flex-direction:column;align-items:center;text-align:center;gap:14px;padding:20px 8px}
.trophy-kicker{display:inline-block;padding:6px 14px;border-radius:999px;background:var(--dark);color:var(--yellow);font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:.84rem}
.reel-empty-trophy h2{font-size:clamp(1.75rem,3vw,2.4rem);color:var(--dark);overflow-wrap:anywhere}
.trophy-period{font-size:.88rem;font-weight:700;padding:4px 12px;border-radius:999px;background:var(--off);border:2px solid var(--dark);color:var(--dark);font-variant-numeric:tabular-nums}
.trophy-copy{font-size:.96rem;color:var(--dark);opacity:.85;max-width:34ch}
.reel-info{background:var(--off);color:var(--dark);border:2px solid var(--dark);border-radius:28px;padding:clamp(24px,4vw,38px);box-shadow:8px 8px 0 var(--yellow);display:flex;flex-direction:column;gap:22px}
.reel-kicker{display:flex;align-items:center;gap:12px;flex-wrap:wrap}
.sticker{display:inline-block;padding:8px 16px;border-radius:999px;font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:.96rem;color:var(--dark);border:2px solid var(--dark);transform:rotate(-2deg);box-shadow:4px 4px 0 var(--dark)}
.sticker--yellow{background:var(--yellow)}
.period-pill{display:inline-block;padding:5px 12px;border-radius:999px;background:var(--dark);color:var(--mint);font-family:'Inter',sans-serif;font-weight:700;font-size:.82rem;font-variant-numeric:tabular-nums}
.creator-head{display:grid;grid-template-columns:auto 1fr;gap:18px;align-items:center}
.creator-meta{display:flex;flex-direction:column;gap:6px;min-width:0}
.eyebrow{font-family:'Inter',sans-serif;font-weight:700;font-size:.84rem;text-transform:uppercase;letter-spacing:.04em;color:#0e6c4b}
.creator-meta h1{font-size:clamp(2rem,4.4vw,3.3rem);color:var(--dark);overflow-wrap:anywhere}
.creator-meta h1 a:hover{text-decoration:underline;text-decoration-thickness:4px;text-decoration-color:var(--pink);text-underline-offset:5px}
.avatar{flex-shrink:0}
.avatar img,.avatar .placeholder{width:76px;height:76px;border-radius:50%;border:2px solid var(--dark);object-fit:cover;background:var(--green);display:block}
.avatar--trophy img,.avatar--trophy .placeholder{width:96px;height:96px;border-width:3px}
.avatar .placeholder{display:grid;place-items:center;font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:1.95rem;color:var(--dark)}
.avatar--trophy .placeholder{font-size:2.4rem}
.reel-blurb{font-size:1.02rem;color:var(--dark);opacity:.86;max-width:52ch}
.reel-actions{display:flex;flex-wrap:wrap;gap:12px;padding-top:4px}
.reel-share-btn,.reel-download-btn,.btn{appearance:none;cursor:pointer;display:inline-flex;align-items:center;justify-content:center;gap:8px;padding:12px 20px;border-radius:999px;border:2px solid var(--dark);font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:.96rem;line-height:1.1;transition:transform .16s ease,box-shadow .16s ease,background .16s ease,color .16s ease}
.reel-share-btn:hover,.reel-download-btn:hover,.btn:hover{transform:translate(-2px,-2px)}
.reel-share-btn{background:var(--pink);color:var(--dark);box-shadow:4px 4px 0 var(--dark)}
.reel-download-btn{background:var(--green);color:var(--dark);box-shadow:4px 4px 0 var(--dark)}
.btn--primary{background:var(--dark);color:var(--off);box-shadow:4px 4px 0 var(--green)}
.btn--badge{background:var(--yellow);color:var(--dark);box-shadow:4px 4px 0 var(--dark)}
.foot{padding:44px 0 64px;border-top:2px solid rgba(208,251,203,.14);display:grid;grid-template-columns:1fr auto;gap:22px;align-items:center;color:var(--mint);font-size:.96rem}
.foot p{max-width:64ch}
.foot a{color:var(--off);border-bottom:1.5px solid rgba(249,247,246,.35);padding-bottom:1px;transition:color .15s,border-color .15s}
.foot a:hover{color:var(--green);border-bottom-color:var(--green)}
.foot nav{display:flex;gap:22px;flex-wrap:wrap}
@keyframes rise{from{opacity:0;transform:translateY(14px)}to{opacity:1;transform:none}}
.topbar,.preview-banner,.reel-stage,.reel-info,.foot{animation:rise .6s cubic-bezier(.22,.7,.25,1) both}
.reel-info{animation-delay:.08s}
.foot{animation-delay:.16s}
@media (max-width:860px){
  .reel-layout{grid-template-columns:1fr}
  .reel-stage{max-width:440px;width:100%;margin:0 auto}
}
@media (max-width:600px){
  .topbar{padding:18px 0}
  .creator-head{grid-template-columns:1fr}
  .foot{grid-template-columns:1fr}
}
@media (prefers-reduced-motion:reduce){
  .topbar,.preview-banner,.reel-stage,.reel-info,.foot,.reel-clip-btn,.reel-autoplay-btn,.reel-stage-watch,.reel-share-btn,.reel-download-btn,.btn{animation:none;transition:none}
  .reel-clip-btn:hover,.reel-stage-watch:hover,.reel-share-btn:hover,.reel-download-btn:hover,.btn:hover{transform:none}
}"#
}
