use url::Url;

use crate::awards::{
    DIVINER_OF_THE_YEAR_2026_AWARD, TOP_10_2026_BADGE_IMAGE_URL, TOP_10_DIVINER_2026_AWARD,
    YEAR_2026_BADGE_IMAGE_URL,
};
use crate::config::creator_link_for_base;
use crate::showcase_2026::{
    Showcase2026Snapshot, ShowcaseCreator, ShowcaseStatus, SHOWCASE_2026_MAX_TOP_VIDEOS,
};

pub const NOINDEX_ROBOTS_DIRECTIVE: &str = "noindex, nofollow, noarchive, nosnippet, noimageindex";
pub const ROBOTS_TXT_BODY: &str =
    "User-agent: *\nDisallow: /2026-preview\nDisallow: /badges/preview/\n";
pub const PREVIEW_YEAR_2026_BADGE_IMAGE_PATH: &str = "/badges/preview/diviner-of-the-year-2026.png";
pub const PREVIEW_TOP_10_2026_BADGE_IMAGE_PATH: &str = "/badges/preview/top-10-diviner-2026.png";

pub fn render_showcase_2026_page(
    snapshot: &Showcase2026Snapshot,
    issuer_pubkey: Option<&str>,
    creator_base_url: &str,
) -> String {
    render_showcase_2026_page_inner(snapshot, issuer_pubkey, creator_base_url, false)
}

/// Renders the unlisted `/2026-preview` page with strict noindex directives,
/// no OpenGraph/Twitter social cards, and preview-scoped badge artwork URLs.
pub fn render_showcase_2026_preview_page(
    snapshot: &Showcase2026Snapshot,
    issuer_pubkey: Option<&str>,
    creator_base_url: &str,
) -> String {
    render_showcase_2026_page_inner(snapshot, issuer_pubkey, creator_base_url, true)
}

fn render_showcase_2026_page_inner(
    snapshot: &Showcase2026Snapshot,
    issuer_pubkey: Option<&str>,
    creator_base_url: &str,
    unlisted_preview: bool,
) -> String {
    let valid_issuer = issuer_pubkey
        .map(str::trim)
        .filter(|pubkey| is_64_ascii_hex(pubkey));

    let year_badge_art = if unlisted_preview {
        PREVIEW_YEAR_2026_BADGE_IMAGE_PATH
    } else {
        YEAR_2026_BADGE_IMAGE_URL
    };
    let top10_badge_art = if unlisted_preview {
        PREVIEW_TOP_10_2026_BADGE_IMAGE_PATH
    } else {
        TOP_10_2026_BADGE_IMAGE_URL
    };

    let preview_banner = render_preview_banner(snapshot);
    let spotlight = snapshot
        .entries
        .first()
        .map(|winner| {
            render_winner_spotlight(winner, valid_issuer, creator_base_url, year_badge_art)
        })
        .unwrap_or_default();
    let follow_cta = render_top_ten_cta(valid_issuer, top10_badge_art);
    let roster_cards = snapshot
        .entries
        .iter()
        .map(|creator| render_creator_card(creator, creator_base_url))
        .collect::<Vec<_>>()
        .join("");

    let page_title = "Diviner of the Year 2026 · Divine";
    let description = "Celebrating Diviner of the Year 2026 and the Top 10 active human creators whose videos sparked the most positive engagement on Divine in 2026.";
    let head_meta = if unlisted_preview {
        format!(
            r#"<meta name="robots" content="{robots}"><meta name="googlebot" content="{robots}">"#,
            robots = NOINDEX_ROBOTS_DIRECTIVE,
        )
    } else {
        format!(
            r#"<meta name="description" content="{description}"><meta property="og:title" content="{page_title}"><meta property="og:description" content="{description}"><meta property="og:type" content="website"><meta property="og:url" content="https://badges.divine.video/2026"><meta property="og:image" content="{og_image}"><meta name="twitter:card" content="summary_large_image"><meta name="twitter:title" content="{page_title}"><meta name="twitter:description" content="{description}"><meta name="twitter:image" content="{og_image}">"#,
            description = description,
            page_title = page_title,
            og_image = escape_html(YEAR_2026_BADGE_IMAGE_URL),
        )
    };
    let countdown = render_countdown_hero(true);
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{page_title}</title>{head_meta}<link rel="preconnect" href="https://fonts.googleapis.com"><link rel="preconnect" href="https://fonts.gstatic.com" crossorigin><link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Bricolage+Grotesque:opsz,wght@12..96,500;12..96,700;12..96,800&family=Inter:wght@400;500;600;700&display=swap"><style>{css}</style>{countdown_style}</head><body><div class="splat splat--green"></div><div class="splat splat--yellow"></div><div class="splat splat--pink"></div><div class="splat splat--violet"></div><main class="shell"><nav class="topbar"><a class="brand" href="https://divine.video"><img src="/films/divine.svg" alt="Divine" width="116" height="31"></a><span class="nav-right"><a class="nav-pill" href="/">All awards</a><a class="me-link" href="/me">My badges →</a></span></nav>{preview_banner}{countdown}{spotlight}{follow_cta}<section class="roster-section" id="creators"><header class="section-head"><p class="eyebrow eyebrow--pink">The 2026 Class</p><h2>Top 10 Diviners of 2026</h2><p class="deck">Ranked by full-year positive engagement from real people across Divine.</p></header><ol class="roster">{roster_cards}</ol></section><section class="howto"><p class="eyebrow eyebrow--mint">Transparent receipts</p><h2>How 2026 was scored</h2><ol><li><span class="n">1</span><p><b>Positive engagement comes first.</b> Real people reacting positively, commenting, and reposting during the 2026 scoring period (January 1 at 00:00 UTC through December 31 at 11:00 UTC) drive the ranking. Negative reactions never help.</p></li><li><span class="n">2</span><p><b>One person gets one say.</b> Repeating the same action does not multiply weight, and passive views or loops count for less than active human engagement.</p></li><li><span class="n">3</span><p><b>Active community creators only.</b> Creators must have published an eligible original video in the final 30 days of 2026. Divine staff, Divine HQ, and archived accounts are excluded.</p></li><li><span class="n">4</span><p><b>Verifiable NIP-58 badges.</b> Both {year_badge_name} and {top10_badge_name} are signed on Nostr by the official badges.divine.video issuer.</p></li></ol></section><footer class="foot"><p>Built at <a href="https://divine.video">divine.video</a>. Open source. Own what you make. Joyscrolling.</p><nav><a href="/">awards</a><a href="/me">my badges</a><a href="/healthz">health</a><a href="https://github.com/divinevideo/divine-badges">source</a><a href="https://divine.video">divine.video</a></nav></footer></main><script type="module" src="/app/views/landing.js"></script></body></html>"#,
        page_title = page_title,
        head_meta = head_meta,
        css = page_css(),
        countdown_style = COUNTDOWN_STYLE,
        preview_banner = preview_banner,
        spotlight = spotlight,
        follow_cta = follow_cta,
        roster_cards = roster_cards,
        year_badge_name = escape_html(DIVINER_OF_THE_YEAR_2026_AWARD.badge_name),
        top10_badge_name = escape_html(TOP_10_DIVINER_2026_AWARD.badge_name),
        countdown = countdown,
    )
}

pub(crate) const COUNTDOWN_STYLE: &str = r#"<link rel="stylesheet" href="/films/countdown.css"><link rel="stylesheet" href="/films/share.css"><script type="module" src="/films/share.js"></script>"#;

pub(crate) fn film_rank(url: &str) -> Option<u8> {
    (1..=10)
        .find(|rank| url == format!("https://badges.divine.video/films/diviner-2026-{rank}.mp4"))
}

pub(crate) fn film_actions(creator: Option<(u8, &str)>, has_video: bool) -> String {
    let (file, page, caption) = match creator {
        Some((rank, name)) => (
            format!("diviner-2026-{rank}.mp4"),
            format!("/reel/2026/{rank}"),
            format!("{name} took #{rank} in Divine’s 2026 countdown. Watch their highlights. #DivinerOfTheYear"),
        ),
        None => (
            "countdown.mp4".to_string(),
            "/2026".to_string(),
            "Who made you hit replay in 2026? Watch BennyGoBoom! count down Divine’s top 10. #DivinerOfTheYear".to_string(),
        ),
    };
    let download = if has_video {
        format!(
            r#"<a href="/films/{file}" download="{file}">Download MP4</a>
  <button type="button" data-send hidden>Share video</button>"#
        )
    } else {
        String::new()
    };
    format!(
        r#"<div class="film-actions" data-page="{page}" data-caption="{caption}">
  {download}
  <button type="button" data-copy="link" hidden>Copy link</button>
  <button type="button" data-copy="caption" hidden>Copy caption</button>
  <span role="status"></span>
  <textarea aria-label="Text to copy" rows="4" readonly hidden></textarea>
</div>"#,
        caption = escape_html(&caption),
    )
}

fn creator_film_actions(creator: &ShowcaseCreator) -> String {
    film_actions(
        Some((creator.rank, &creator.best_display_name())),
        film_rank(&creator.reel_mp4_url) == Some(creator.rank),
    )
}

pub(crate) fn render_countdown_hero(on_showcase: bool) -> String {
    let (href, label) = if on_showcase {
        ("#creators", "Meet the top 10 ↓")
    } else {
        ("/2026", "Meet the top 10 →")
    };
    format!(
        r#"<header class="countdown">
  <div class="countdown-copy">
    <p class="countdown-label">The 2026 countdown</p>
    <h1>Diviner of <span>the Year</span></h1>
    <p class="countdown-host">BennyGoBoom! counts down the ten creators who got Divine talking in 2026.</p>
    <a class="countdown-link" href="{href}">{label}</a>
    {actions}
  </div>
  <div class="countdown-film">
    <video id="countdown" controls playsinline preload="none" width="720" height="1280"
      aria-label="Diviner of the Year 2026 countdown" poster="/films/countdown.jpg" src="/films/countdown.mp4">
      <track kind="captions" srclang="en" label="English" src="/films/countdown.vtt">
    </video>
    <button type="button" class="countdown-play" aria-controls="countdown" aria-label="Play the countdown, 2 minutes 16 seconds" hidden>
      <span aria-hidden="true">▶</span> 2:16
    </button>
  </div>
</header>"#,
        actions = film_actions(None, true)
    )
}

fn render_preview_banner(snapshot: &Showcase2026Snapshot) -> String {
    if snapshot.status != ShowcaseStatus::Preview {
        return String::new();
    }

    let as_of = snapshot.as_of_utc.format("%Y-%m-%d %H:%M UTC").to_string();
    format!(
        r#"<aside class="preview-banner" role="status"><span class="preview-pill">Preview</span><p>Preview standings through <b>{as_of}</b>. Final 2026 results lock at <b>2027-01-01 00:00 NZDT</b> (2026-12-31 11:00 UTC).</p></aside>"#,
        as_of = escape_html(&as_of),
    )
}

fn render_winner_spotlight(
    winner: &ShowcaseCreator,
    issuer_pubkey: Option<&str>,
    creator_base_url: &str,
    badge_art_url: &str,
) -> String {
    let display_name = winner.best_display_name();
    let profile_url =
        creator_link_for_base(creator_base_url, winner.nip05.as_deref(), &winner.pubkey);
    let avatar = render_avatar(&winner.picture, &display_name, "avatar avatar--hero");
    let win_tally = render_win_tally(winner);
    let video_reel = render_video_reel(winner, creator_base_url, true);
    let badge_action = issuer_pubkey
        .map(|issuer| {
            let href = format!("/b/30009:{issuer}:{}", DIVINER_OF_THE_YEAR_2026_AWARD.d_tag);
            format!(
                r#"<a class="btn btn--badge" href="{href}">View #1 NIP-58 badge →</a>"#,
                href = escape_html(&href),
            )
        })
        .unwrap_or_default();
    let share_reel_action = showcase_reel_path(winner.rank)
        .map(|href| {
            format!(
                r#"<a class="btn btn--outline" href="{href}">Watch reel →</a>"#,
                href = escape_html(&href),
            )
        })
        .unwrap_or_default();

    format!(
        r#"<section class="spotlight" aria-label="Diviner of the Year 2026 winner"><div class="spotlight-top"><div class="spotlight-id">{avatar}<div class="spotlight-heading"><span class="crown-pill">#1 · {badge_name}</span><h2><a href="{profile_url}">{name}</a></h2><p class="spotlight-desc">{badge_desc}</p>{win_tally}</div></div><img class="badge-art badge-art--hero" src="{badge_art}" alt="{badge_name}" width="120" height="120"></div><dl class="stats stats--hero"><div><dt>Positive engagers</dt><dd>{engagers}</dd></div><div><dt>Positive reactors</dt><dd>{reactors}</dd></div><div><dt>Reposters</dt><dd>{reposters}</dd></div><div><dt>Commenters</dt><dd>{commenters}</dd></div><div><dt>Unique viewers</dt><dd>{viewers}</dd></div><div><dt>2026 videos</dt><dd>{videos}</dd></div></dl>{video_reel}<div class="actions"><a class="btn btn--primary" href="{profile_url}">Visit creator profile →</a>{badge_action}{share_reel_action}</div>{film}</section>"#,
        avatar = avatar,
        badge_name = escape_html(DIVINER_OF_THE_YEAR_2026_AWARD.badge_name),
        profile_url = escape_html(&profile_url),
        name = escape_html(&display_name),
        badge_desc = escape_html(DIVINER_OF_THE_YEAR_2026_AWARD.description),
        win_tally = win_tally,
        badge_art = escape_html(badge_art_url),
        engagers = format_number(winner.distinct_positive_engagers),
        reactors = format_number(winner.positive_reactors),
        reposters = format_number(winner.distinct_reposters),
        commenters = format_number(winner.distinct_commenters),
        viewers = format_number(winner.unique_viewers),
        videos = format_number(winner.videos_2026),
        video_reel = video_reel,
        badge_action = badge_action,
        share_reel_action = share_reel_action,
        film = creator_film_actions(winner),
    )
}

fn render_top_ten_cta(issuer_pubkey: Option<&str>, badge_art_url: &str) -> String {
    let cta_button = issuer_pubkey
        .map(|issuer| {
            let href = format!("/b/30009:{issuer}:{}", TOP_10_DIVINER_2026_AWARD.d_tag);
            format!(
                r#"<a class="btn btn--dark" href="{href}">View Top 10 badge &amp; follow all 10 →</a>"#,
                href = escape_html(&href),
            )
        })
        .unwrap_or_default();

    format!(
        r#"<section class="follow-cta"><img class="badge-art badge-art--cta" src="{art}" alt="{badge_name}" width="92" height="92"><div class="follow-cta-copy"><span class="cta-kicker">Official cohort badge</span><h3>{badge_name}</h3><p>{badge_desc} Follow the whole 2026 class in one click from the badge page.</p></div>{cta_button}</section>"#,
        art = escape_html(badge_art_url),
        badge_name = escape_html(TOP_10_DIVINER_2026_AWARD.badge_name),
        badge_desc = escape_html(TOP_10_DIVINER_2026_AWARD.description),
        cta_button = cta_button,
    )
}

fn render_creator_card(creator: &ShowcaseCreator, creator_base_url: &str) -> String {
    let display_name = creator.best_display_name();
    let profile_url =
        creator_link_for_base(creator_base_url, creator.nip05.as_deref(), &creator.pubkey);
    let avatar = render_avatar(&creator.picture, &display_name, "avatar");
    let win_tally = render_win_tally(creator);
    let video_reel = render_video_reel(creator, creator_base_url, false);
    let accent_class = match creator.rank {
        1 => "card--gold",
        2 => "card--pink",
        3 => "card--violet",
        _ if creator.rank % 3 == 1 => "card--green",
        _ if creator.rank % 3 == 2 => "card--orange",
        _ => "card--yellow",
    };

    let share_reel_link = showcase_reel_path(creator.rank)
        .map(|href| {
            format!(
                r#"<a class="profile-link" href="{href}">Watch reel →</a>"#,
                href = escape_html(&href),
            )
        })
        .unwrap_or_default();

    format!(
        r#"<li class="creator-card {accent_class}" id="creator-{rank}"><div class="card-head">{avatar}<div class="card-id"><span class="rank-pill">#{rank}</span><a class="creator-name" href="{profile_url}">{name}</a>{win_tally}</div></div><dl class="stats stats--card"><div><dt>Positive engagers</dt><dd>{engagers}</dd></div><div><dt>Reactors</dt><dd>{reactors}</dd></div><div><dt>Reposters</dt><dd>{reposters}</dd></div><div><dt>Commenters</dt><dd>{commenters}</dd></div><div><dt>Unique viewers</dt><dd>{viewers}</dd></div><div><dt>2026 videos</dt><dd>{videos}</dd></div></dl>{video_reel}<div class="card-foot"><a class="profile-link" href="{profile_url}">Open profile →</a>{share_reel_link}</div>{film}</li>"#,
        accent_class = accent_class,
        rank = creator.rank,
        avatar = avatar,
        profile_url = escape_html(&profile_url),
        name = escape_html(&display_name),
        win_tally = win_tally,
        engagers = format_number(creator.distinct_positive_engagers),
        reactors = format_number(creator.positive_reactors),
        reposters = format_number(creator.distinct_reposters),
        commenters = format_number(creator.distinct_commenters),
        viewers = format_number(creator.unique_viewers),
        videos = format_number(creator.videos_2026),
        video_reel = video_reel,
        share_reel_link = share_reel_link,
        film = creator_film_actions(creator),
    )
}

fn render_avatar(picture: &str, display_name: &str, wrapper_class: &str) -> String {
    if is_safe_https_image_url(picture) {
        format!(
            r#"<div class="{wrapper_class}"><img src="{src}" alt="" loading="lazy"></div>"#,
            wrapper_class = wrapper_class,
            src = escape_html(picture),
        )
    } else {
        format!(
            r#"<div class="{wrapper_class}"><span class="placeholder">{initial}</span></div>"#,
            wrapper_class = wrapper_class,
            initial = escape_html(&initials(display_name)),
        )
    }
}

fn render_win_tally(creator: &ShowcaseCreator) -> String {
    let mut parts = Vec::new();
    if creator.monthly_wins > 0 {
        parts.push(format!("{} monthly", format_number(creator.monthly_wins)));
    }
    if creator.weekly_wins > 0 {
        parts.push(format!("{} weekly", format_number(creator.weekly_wins)));
    }
    if creator.daily_wins > 0 {
        parts.push(format!("{} daily", format_number(creator.daily_wins)));
    }
    if parts.is_empty() {
        return String::new();
    }
    format!(
        r#"<p class="win-tally">2026 Diviner badges: {}</p>"#,
        escape_html(&parts.join(" · "))
    )
}

fn render_video_reel(creator: &ShowcaseCreator, creator_base_url: &str, is_hero: bool) -> String {
    let creator_name = creator.best_display_name();
    let creator_url =
        creator_link_for_base(creator_base_url, creator.nip05.as_deref(), &creator.pubkey);
    let max_videos = if is_hero {
        SHOWCASE_2026_MAX_TOP_VIDEOS
    } else {
        3
    };
    let reel_url = showcase_reel_path(creator.rank);
    let cards: Vec<String> = creator
        .highlighted_videos()
        .into_iter()
        .take(max_videos)
        .filter_map(|video| {
            let video_url = safe_video_url(creator_base_url, &video.event_id)?;
            let trimmed_title = video.title.trim();
            let label = if trimmed_title.is_empty() {
                "Watch top 2026 video".to_string()
            } else {
                trimmed_title.to_string()
            };
            let media = if is_safe_https_image_url(&video.thumbnail) {
                format!(
                    r#"<img src="{src}" alt="" loading="lazy">"#,
                    src = escape_html(&video.thumbnail),
                )
            } else {
                r#"<div class="reel-fallback" aria-hidden="true"><span>▶</span></div>"#.to_string()
            };
            let media_attrs = if is_safe_https_image_url(&video.media_url) {
                let thumb_attr = if is_safe_https_image_url(&video.thumbnail) {
                    format!(r#" data-thumb-url="{}""#, escape_html(&video.thumbnail))
                } else {
                    String::new()
                };
                let reel_attr = reel_url
                    .as_deref()
                    .map(|href| format!(r#" data-reel-url="{}""#, escape_html(href)))
                    .unwrap_or_default();
                format!(
                    r#" data-media-url="{media}"{thumb_attr} data-video-title="{title}" data-creator-name="{creator}" data-creator-url="{creator_url}" data-period-key="2026"{reel_attr}"#,
                    media = escape_html(&video.media_url),
                    thumb_attr = thumb_attr,
                    title = escape_html(trimmed_title),
                    creator = escape_html(&creator_name),
                    creator_url = escape_html(&creator_url),
                    reel_attr = reel_attr,
                )
            } else {
                String::new()
            };
            Some(format!(
                r#"<a class="reel-card" href="{href}" title="{label}" aria-label="{label}"{media_attrs}>{media}<span class="reel-play" aria-hidden="true">▶</span><span class="reel-title"><span class="reel-title-text">{label}</span></span></a>"#,
                href = escape_html(&video_url),
                label = escape_html(&label),
                media_attrs = media_attrs,
                media = media,
            ))
        })
        .collect();

    if cards.is_empty() {
        return String::new();
    }

    let reel_class = if is_hero {
        "video-reel video-reel--hero"
    } else {
        "video-reel video-reel--card"
    };
    let heading = if is_hero {
        r#"<p class="reel-label">Top 2026 videos</p>"#
    } else {
        ""
    };

    format!(
        r#"<div class="{reel_class}">{heading}<div class="reel-grid">{cards}</div></div>"#,
        reel_class = reel_class,
        heading = heading,
        cards = cards.join(""),
    )
}

fn showcase_reel_path(rank: u8) -> Option<String> {
    (1..=10)
        .contains(&rank)
        .then(|| format!("/reel/2026/{rank}"))
}

fn safe_video_url(creator_base_url: &str, event_id: &str) -> Option<String> {
    if !is_64_ascii_hex(event_id) {
        return None;
    }
    let trimmed_base = creator_base_url.trim().trim_end_matches('/');
    let parsed = Url::parse(trimmed_base).ok()?;
    if !matches!(parsed.scheme(), "https" | "http") || parsed.host_str().is_none() {
        return None;
    }
    Some(format!("{trimmed_base}/video/{event_id}"))
}

fn is_64_ascii_hex(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn is_safe_https_image_url(value: &str) -> bool {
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

fn format_number(value: u64) -> String {
    let digits = value.to_string();
    let mut formatted = String::with_capacity(digits.len() + digits.len() / 3);
    for (idx, ch) in digits.chars().rev().enumerate() {
        if idx > 0 && idx % 3 == 0 {
            formatted.push(',');
        }
        formatted.push(ch);
    }
    formatted.chars().rev().collect()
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
h1,h2,h3,.display{font-family:'Bricolage Grotesque','Inter',sans-serif;font-weight:800;letter-spacing:-.02em;line-height:.96}
.shell{position:relative;z-index:2;max-width:1240px;margin:0 auto;padding:0 clamp(20px,4vw,48px)}
.splat{position:absolute;z-index:0;pointer-events:none;border-radius:50%;filter:blur(.5px)}
.splat--green{top:90px;right:-140px;width:360px;height:360px;background:var(--green);opacity:.85}
.splat--yellow{top:560px;left:-120px;width:240px;height:240px;background:var(--yellow);opacity:.8}
.splat--pink{top:1380px;right:-110px;width:280px;height:280px;background:var(--pink);opacity:.8}
.splat--violet{top:2200px;left:-90px;width:230px;height:230px;background:var(--violet);opacity:.78}
.topbar{display:flex;justify-content:space-between;align-items:center;padding:28px 0;gap:16px;flex-wrap:wrap}
.nav-right{display:inline-flex;align-items:center;gap:12px;flex-wrap:wrap}
.nav-pill{font-family:'Bricolage Grotesque',sans-serif;font-weight:700;font-size:.88rem;color:var(--mint);padding:8px 14px;border:1.5px solid rgba(208,251,203,.5);border-radius:999px;transition:background .15s,color .15s,border-color .15s}
.nav-pill:hover{background:var(--mint);color:var(--dark);border-color:var(--mint)}
.me-link{font-family:'Bricolage Grotesque',sans-serif;font-weight:700;font-size:.88rem;color:var(--off);padding:8px 14px;border:2px solid var(--green);border-radius:999px;transition:background .15s,color .15s}
.me-link:hover{background:var(--green);color:var(--dark)}
.brand{display:inline-flex;align-items:center;gap:12px;color:var(--off);font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:1.35rem;letter-spacing:-.01em}
.preview-banner{display:flex;align-items:center;gap:14px;flex-wrap:wrap;padding:14px 20px;margin:4px 0 12px;background:var(--yellow);color:var(--dark);border:2px solid var(--dark);border-radius:18px;box-shadow:5px 5px 0 var(--orange);font-size:.95rem}
.preview-pill{display:inline-block;padding:4px 12px;border-radius:999px;background:var(--dark);color:var(--yellow);font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:.78rem;letter-spacing:.03em;text-transform:uppercase}
.eyebrow{font-family:'Inter',sans-serif;font-weight:700;font-size:.92rem;color:var(--mint);margin:0}
.eyebrow--mint{color:var(--mint)}
.eyebrow--pink{color:var(--pink)}
.sticker{display:inline-block;padding:10px 18px;border-radius:999px;font-family:'Bricolage Grotesque',sans-serif;font-weight:700;font-size:1rem;color:var(--dark);border:2px solid var(--dark);transform:rotate(-2.5deg);box-shadow:4px 4px 0 var(--dark)}
.sticker--yellow{background:var(--yellow)}
.spotlight{background:var(--mint);color:var(--dark);border:2px solid var(--dark);border-radius:28px;padding:clamp(24px,4vw,40px);box-shadow:8px 8px 0 var(--yellow);margin-bottom:28px}
.spotlight-top{display:grid;grid-template-columns:1fr auto;gap:24px;align-items:center}
.spotlight-id{display:grid;grid-template-columns:auto 1fr;gap:22px;align-items:center;min-width:0}
.spotlight-heading{display:flex;flex-direction:column;gap:8px;min-width:0}
.crown-pill{align-self:flex-start;display:inline-block;padding:5px 14px;border-radius:999px;background:var(--dark);color:var(--yellow);font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:.82rem;letter-spacing:.01em}
.spotlight h2{font-size:clamp(2rem,4.5vw,3.6rem);color:var(--dark);overflow-wrap:anywhere}
.spotlight h2 a:hover{text-decoration:underline;text-decoration-thickness:4px;text-decoration-color:var(--pink);text-underline-offset:5px}
.spotlight-desc{font-size:1.05rem;color:var(--dark);opacity:.85;max-width:52ch}
.badge-art{border-radius:20px;border:2px solid var(--dark);background:var(--dark);object-fit:cover;flex-shrink:0;box-shadow:4px 4px 0 var(--dark)}
.badge-art--hero{width:120px;height:120px}
.badge-art--cta{width:92px;height:92px}
.avatar{flex-shrink:0}
.avatar img,.avatar .placeholder{width:68px;height:68px;border-radius:50%;border:2px solid var(--dark);object-fit:cover;background:var(--green);display:block}
.avatar--hero img,.avatar--hero .placeholder{width:96px;height:96px;border-width:3px}
.avatar .placeholder{display:grid;place-items:center;font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:1.75rem;color:var(--dark)}
.avatar--hero .placeholder{font-size:2.4rem}
.win-tally{font-size:.82rem;line-height:1.35;font-weight:600;color:var(--dark);opacity:.78}
.stats{display:grid;gap:12px;margin-top:24px}
.stats--hero{grid-template-columns:repeat(auto-fit,minmax(145px,1fr))}
.stats--card{grid-template-columns:repeat(3,minmax(0,1fr));gap:8px;margin-top:auto;padding-top:16px}
.stats div{display:flex;flex-direction:column;justify-content:space-between;gap:6px;min-width:0;background:var(--off);border:2px solid var(--dark);border-radius:16px;padding:12px 14px}
.stats dt{font-size:.72rem;font-weight:700;line-height:1.25;text-transform:uppercase;letter-spacing:.025em;opacity:.68;color:var(--dark);overflow-wrap:break-word}
.stats dd{font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:1.35rem;line-height:1.05;color:var(--dark);font-variant-numeric:tabular-nums;margin-top:0}
.stats--hero dd{font-size:1.65rem}
.stats--card div{padding:9px 7px;border-radius:14px}
.stats--card dt{font-size:.6rem;letter-spacing:0;line-height:1.2}
.stats--card dd{font-size:clamp(1.02rem,1.25vw,1.18rem)}
.actions{display:flex;gap:12px;flex-wrap:wrap;margin-top:24px}
.btn{display:inline-flex;align-items:center;justify-content:center;padding:12px 18px;border-radius:999px;border:2px solid var(--dark);font-family:'Bricolage Grotesque',sans-serif;font-weight:700;font-size:.96rem;transition:transform .16s ease,box-shadow .16s ease,background .16s ease,color .16s ease}
.btn:hover{transform:translate(-2px,-2px)}
.btn--primary{background:var(--dark);color:var(--off);box-shadow:4px 4px 0 var(--green)}
.btn--badge{background:var(--yellow);color:var(--dark);box-shadow:4px 4px 0 var(--dark)}
.btn--outline{background:var(--off);color:var(--dark);box-shadow:4px 4px 0 var(--pink)}
.btn--dark{background:var(--dark);color:var(--yellow);box-shadow:4px 4px 0 var(--green);white-space:nowrap}
.follow-cta{display:grid;grid-template-columns:auto 1fr auto;gap:22px;align-items:center;background:var(--yellow);color:var(--dark);border:2px solid var(--dark);border-radius:24px;padding:24px 28px;box-shadow:7px 7px 0 var(--pink);margin-bottom:56px}
.follow-cta-copy{display:flex;flex-direction:column;gap:6px;min-width:0}
.cta-kicker{font-size:.78rem;font-weight:700;text-transform:uppercase;letter-spacing:.04em;opacity:.75}
.follow-cta h3{font-size:clamp(1.45rem,2.4vw,2rem);color:var(--dark)}
.follow-cta p{font-size:.98rem;color:var(--dark);opacity:.88;max-width:58ch}
.roster-section{padding:clamp(36px,6vw,72px) 0;border-top:2px solid rgba(208,251,203,.14)}
.section-head{display:grid;gap:12px;max-width:62ch;margin-bottom:32px}
.section-head h2{color:var(--off);font-size:clamp(2.2rem,5vw,4rem)}
.section-head .deck{color:var(--mint);font-family:'Bricolage Grotesque',sans-serif;font-weight:500;font-size:clamp(1.15rem,1.6vw,1.5rem);line-height:1.3}
.roster{list-style:none;display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:20px}
.creator-card{display:flex;flex-direction:column;background:var(--off);color:var(--dark);border:2px solid var(--dark);border-radius:22px;padding:20px;box-shadow:6px 6px 0 var(--green);transition:transform .18s cubic-bezier(.2,.7,.3,1),box-shadow .18s cubic-bezier(.2,.7,.3,1)}
.creator-card:hover{transform:translate(-3px,-3px)}
.card--gold{background:var(--mint);box-shadow:6px 6px 0 var(--yellow)}
.card--pink{box-shadow:6px 6px 0 var(--pink)}
.card--violet{box-shadow:6px 6px 0 var(--violet)}
.card--orange{box-shadow:6px 6px 0 var(--orange)}
.card--yellow{box-shadow:6px 6px 0 var(--yellow)}
.card--green{box-shadow:6px 6px 0 var(--green)}
.card-head{display:grid;grid-template-columns:auto 1fr;gap:14px;align-items:start}
.rank-pill{align-self:flex-start;display:inline-flex;align-items:center;justify-content:center;height:26px;padding:0 11px;border-radius:999px;background:var(--dark);color:var(--yellow);font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:.82rem;line-height:1;font-variant-numeric:tabular-nums}
.card-id{display:flex;flex-direction:column;gap:5px;min-width:0}
.creator-name{font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:clamp(1.2rem,1.45vw,1.42rem);color:var(--dark);line-height:1.12;overflow-wrap:break-word;text-wrap:balance}
.creator-name:hover{text-decoration:underline;text-decoration-thickness:3px;text-decoration-color:var(--pink);text-underline-offset:3px}
.video-reel{margin-top:18px}
.video-reel--hero{margin-top:24px}
.reel-label{font-size:.78rem;font-weight:700;text-transform:uppercase;letter-spacing:.04em;color:var(--dark);opacity:.72;margin-bottom:10px}
.reel-grid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px}
.video-reel--hero .reel-grid{grid-template-columns:repeat(5,minmax(0,1fr));gap:14px;max-width:none}
.reel-card{position:relative;display:block;aspect-ratio:9/14;border-radius:16px;overflow:hidden;border:2px solid var(--dark);background:var(--dark);box-shadow:4px 4px 0 var(--dark);transition:transform .16s ease,box-shadow .16s ease}
.reel-card:hover{transform:translate(-2px,-2px);box-shadow:6px 6px 0 var(--dark)}
.reel-card img{width:100%;height:100%;object-fit:cover;display:block}
.reel-fallback{width:100%;height:100%;display:grid;place-items:center;background:linear-gradient(155deg,#0c3c2d,var(--dark));color:var(--mint);font-size:1.5rem}
.reel-play{position:absolute;top:8px;right:8px;width:26px;height:26px;border-radius:50%;background:rgba(7,36,27,.84);color:var(--yellow);display:grid;place-items:center;font-size:.7rem;line-height:1;border:1.5px solid rgba(249,247,246,.72)}
.reel-title{position:absolute;left:0;right:0;bottom:0;padding:24px 8px 8px;background:linear-gradient(to top,rgba(7,36,27,.94),rgba(7,36,27,.5) 65%,transparent);color:var(--off);font-size:.74rem;font-weight:600;line-height:1.2}
.reel-title-text{display:-webkit-box;-webkit-line-clamp:2;-webkit-box-orient:vertical;overflow:hidden}
.card-foot{display:flex;gap:10px 16px;flex-wrap:wrap;align-items:center;justify-content:space-between;margin-top:18px;padding-top:14px;border-top:1.5px solid rgba(7,36,27,.14)}
.profile-link{font-family:'Bricolage Grotesque',sans-serif;font-weight:700;font-size:.9rem;color:var(--dark);overflow-wrap:anywhere}
.profile-link:hover{text-decoration:underline;text-decoration-thickness:2.5px;text-decoration-color:var(--purple);text-underline-offset:3px}
.howto{padding:clamp(44px,7vw,96px) 0;border-top:2px solid rgba(208,251,203,.14);position:relative}
.howto h2{color:var(--off);margin:8px 0 32px;font-size:clamp(2rem,3.2vw,3.2rem);max-width:22ch}
.howto ol{list-style:none;display:grid;grid-template-columns:repeat(auto-fit,minmax(260px,1fr));gap:20px}
.howto li{padding:28px;background:var(--off);color:var(--dark);border:2px solid var(--dark);border-radius:22px;position:relative;box-shadow:6px 6px 0 var(--dark)}
.howto li:nth-child(1){box-shadow:6px 6px 0 var(--green)}
.howto li:nth-child(2){box-shadow:6px 6px 0 var(--pink)}
.howto li:nth-child(3){box-shadow:6px 6px 0 var(--yellow)}
.howto li:nth-child(4){box-shadow:6px 6px 0 var(--violet)}
.howto .n{font-family:'Bricolage Grotesque',sans-serif;font-weight:800;font-size:3.2rem;line-height:.85;color:var(--green);display:block;margin-bottom:14px}
.howto li:nth-child(2) .n{color:var(--pink)}
.howto li:nth-child(3) .n{color:var(--orange)}
.howto li:nth-child(4) .n{color:var(--purple)}
.howto li p{font-size:1rem;line-height:1.55;color:var(--dark)}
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
.topbar,.preview-banner,.countdown,.spotlight,.follow-cta,.roster-section,.howto,.foot{animation:rise .65s cubic-bezier(.22,.7,.25,1) both}
.spotlight{animation-delay:.1s}
.follow-cta{animation-delay:.16s}
.roster-section{animation-delay:.22s}
.howto{animation-delay:.28s}
.foot{animation-delay:.32s}
@media (max-width:1200px){
  .roster{grid-template-columns:repeat(2,minmax(0,1fr))}
}
@media (max-width:860px){
  .spotlight-top{grid-template-columns:1fr}
  .badge-art--hero{width:96px;height:96px}
  .video-reel--hero .reel-grid{grid-template-columns:repeat(3,minmax(0,1fr))}
  .follow-cta{grid-template-columns:1fr;text-align:left}
  .btn--dark{white-space:normal}
}
@media (max-width:800px){
  .roster{grid-template-columns:1fr}
}
@media (max-width:640px){
  .topbar{padding:18px 0}
  .spotlight-id{grid-template-columns:1fr}
  .video-reel--hero .reel-grid{grid-template-columns:repeat(2,minmax(0,1fr))}
  .stats--card{grid-template-columns:repeat(2,minmax(0,1fr))}
  .foot{grid-template-columns:1fr}
}
@media (prefers-reduced-motion:reduce){
  .topbar,.preview-banner,.countdown,.spotlight,.follow-cta,.roster-section,.howto,.foot,.creator-card,.btn,.reel-card,.video-modal-reel,.video-modal-open{animation:none;transition:none}
  .creator-card:hover,.btn:hover,.reel-card:hover,.video-modal-reel:hover,.video-modal-open:hover{transform:none}
}"#
}
