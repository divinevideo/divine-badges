use async_trait::async_trait;
use chrono::{DateTime, Utc};
use divine_badges::divine_api::{
    build_period_top_videos_url, parse_period_top_videos_response, PeriodVideoThumb,
};
use divine_badges::eligibility::{CREATOR_ACCOUNT_MIGRATIONS, DIVINER_AWARD_HIDDEN_PUBKEYS};
use divine_badges::error::AppError;
use divine_badges::landing_page::{
    build_award_winners_page, build_view_with_videos, deduplicate_runs_by_winner, render_page,
    render_page_with_showcase_2026, route_path, AwardHistoryEntry, AwardHistorySection,
    AwardVideoThumb, LandingPageView, PublicRoute,
};
use divine_badges::models::{AwardRun, BadgeDefinitionRecord, DiscordDeliveryClaim};
use divine_badges::nostr::SignedNostrEvent;
use divine_badges::ports::{AwardRepository, PeriodTopVideosClient};
use divine_badges::profile::DIVINE_BADGES_PROFILE;
use divine_badges::public_routes::{
    classify_public_route, parse_award_reel_path, PublicAppAsset, PublicRouteMatch,
};
use futures::executor::block_on;

#[test]
fn render_page_groups_recent_history_by_award() {
    let html = render_page(&LandingPageView {
        sections: vec![
            AwardHistorySection {
                slug: "diviner_of_the_day",
                title: "Diviner of the Day",
                description: "Daily winners from the closed UTC day.",
                series_url: Some(
                    "https://divine.video/list/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef/diviner-of-the-day"
                        .into(),
                ),
                total_unique: 1,
                entries: vec![AwardHistoryEntry {
                    period_key: "2026-04-12".into(),
                    winner_name: "rabble".into(),
                    winner_picture: Some("https://cdn.divine.video/rabble.png".into()),
                    profile_url: "https://rabble.divine.video".into(),
                    win_count: 1,
                    top_videos: vec![],
                }],
            },
            AwardHistorySection {
                slug: "diviner_of_the_week",
                title: "Diviner of the Week",
                description: "Weekly winners from the closed UTC week.",
                series_url: None,
                total_unique: 0,
                entries: vec![],
            },
            AwardHistorySection {
                slug: "diviner_of_the_month",
                title: "Diviner of the Month",
                description: "Monthly winners from the closed UTC month.",
                series_url: None,
                total_unique: 0,
                entries: vec![],
            },
        ],
    });

    assert!(html.contains("Diviner of the Day"));
    assert!(html.contains("Diviner of the Week"));
    assert!(html.contains("Diviner of the Month"));
    assert!(html.contains("rabble"));
    assert!(html.contains("Nothing here yet. Go make some noise."));
    assert!(html.contains("https://rabble.divine.video"));
    assert!(html.contains("Watch the highlight series &rarr;"));
    assert!(html.contains(
        "https://divine.video/list/0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef/diviner-of-the-day"
    ));
}

#[test]
fn hourly_status_copy_does_not_rewrite_winner_data() {
    let html = render_page(&LandingPageView {
        sections: vec![AwardHistorySection {
            slug: "diviner_of_the_day",
            title: "Diviner of the Day",
            description: "Daily winners from the closed UTC day.",
            series_url: None,
            total_unique: 1,
            entries: vec![AwardHistoryEntry {
                period_key: "2026-04-12".into(),
                winner_name: "updated daily".into(),
                winner_picture: None,
                profile_url: "https://divine.video/example".into(),
                win_count: 1,
                top_videos: vec![],
            }],
        }],
    });

    assert!(html.contains("Live &middot; checked hourly"));
    assert!(html.contains(">updated daily</a>"));
    assert!(!html.contains("Watch the highlight series"));
}

#[test]
fn public_copy_explains_engagement_first_awards_and_exact_utc_periods() {
    let html = render_page(&LandingPageView { sections: vec![] });
    let profile_copy = DIVINE_BADGES_PROFILE.about.to_lowercase();
    let public_copy = format!("{html}\n{profile_copy}").to_lowercase();

    for signal in ["positive reactions", "comments", "reposts"] {
        assert!(
            public_copy.contains(signal),
            "public copy should name {signal}"
        );
        assert!(
            profile_copy.contains(signal),
            "issuer profile should name {signal}"
        );
    }
    assert!(public_copy.contains("positive engagement comes first"));
    assert!(public_copy.contains("reach and loops count for less"));
    assert!(public_copy.contains("repeating the same action does not add more weight"));
    assert!(public_copy.contains("negative reactions do not"));
    assert!(public_copy.contains("if nobody gets positive engagement, reach picks the winner"));

    assert!(public_copy.contains("previous utc day"));
    assert!(public_copy.contains("monday-through-sunday week"));
    assert!(public_copy.contains("calendar month"));

    for loop_only_claim in ["just loops", "most loops", "won with"] {
        assert!(
            !public_copy.contains(loop_only_claim),
            "public copy still contains loop-only claim: {loop_only_claim}"
        );
    }
    assert!(
        !html.contains("<span class=\"unit\">loops</span>"),
        "award cards must not imply that loop count selected the winner"
    );
}

#[test]
fn cron_retries_incomplete_closed_periods_hourly_after_the_first_attempt() {
    let wrangler = include_str!("../wrangler.toml");
    let readme = include_str!("../README.md");

    assert!(wrangler.contains("crons = [\"35 * * * *\", \"*/15 * 1-7 1 *\"]"));
    assert!(readme.contains("00:35Z is the first attempt"));
    assert!(readme.contains("later hourly invocations are idempotent retries"));
    assert!(readme.contains("incomplete closed-period runs"));
    assert!(readme.contains("publishes the Diviner-of-the-day/week/month awards to the relay configured by `DIVINE_RELAY_URL`"));
}

#[test]
fn mobile_winner_cards_do_not_reserve_a_removed_score_row() {
    let html = render_page(&LandingPageView { sections: vec![] });

    assert!(!html.contains("grid-template-rows:auto auto"));
}

#[test]
fn landing_page_hides_2026_showcase_callout_until_public() {
    let view = LandingPageView { sections: vec![] };

    assert!(!render_page(&view).contains(r#"href="/2026""#));
    assert!(!render_page_with_showcase_2026(&view, false).contains(r#"href="/2026""#));
    assert!(!render_page_with_showcase_2026(&view, false).contains("/films/countdown"));
    let published = render_page_with_showcase_2026(&view, true);
    assert!(published.contains(r#"href="/2026""#));
    assert!(published.contains(r#"src="/films/countdown.mp4""#));
    assert!(published.contains(r#"src="/app/views/landing.js""#));
    assert_eq!(published.matches("<h1").count(), 1);
}

#[test]
fn landing_page_renders_safe_period_video_thumbnails_on_winner_cards() {
    let html = render_page(&LandingPageView {
        sections: vec![AwardHistorySection {
            slug: "diviner_of_the_week",
            title: "Diviner of the Week",
            description: "Weekly winners.",
            series_url: None,
            total_unique: 1,
            entries: vec![AwardHistoryEntry {
                period_key: "2026-W51".into(),
                winner_name: "imrdaviis".into(),
                winner_picture: Some("https://media.divine.video/avatar.png".into()),
                profile_url: "https://imrdaviis.divine.video".into(),
                win_count: 1,
                top_videos: vec![
                    AwardVideoThumb {
                        title: "DIY <script>Hammer".into(),
                        thumbnail: "https://media.divine.video/thumb1.png".into(),
                        video_url: "https://divine.video/video/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                        media_url: Some("https://media.divine.video/clip1.mp4".into()),
                    },
                    AwardVideoThumb {
                        title: "Unsafe thumb".into(),
                        thumbnail: "javascript:alert(1)".into(),
                        video_url: "https://divine.video/video/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
                        media_url: Some("javascript:alert(2)".into()),
                    },
                ],
            }],
        }],
    });

    assert!(html.contains(r#"class="winner-thumbs""#));
    assert!(html.contains(r#"src="https://media.divine.video/thumb1.png""#));
    assert!(html.contains(r#"data-media-url="https://media.divine.video/clip1.mp4""#));
    assert!(html.contains(r#"src="/app/views/landing.js""#));
    assert!(html.contains("DIY &lt;script&gt;Hammer"));
    assert!(!html.contains("<script>"));
    assert!(!html.contains("javascript:alert(1)"));
    assert!(!html.contains("javascript:alert(2)"));
    assert!(!html.contains("Unsafe thumb"));
}

#[test]
fn landing_page_renders_share_reel_links_and_video_modal_reel_urls() {
    let html = render_page(&LandingPageView {
        sections: vec![
            AwardHistorySection {
                slug: "diviner_of_the_day",
                title: "Diviner of the Day",
                description: "Daily winners.",
                series_url: None,
                total_unique: 1,
                entries: vec![AwardHistoryEntry {
                    period_key: "2026-04-12".into(),
                    winner_name: "rabble".into(),
                    winner_picture: None,
                    profile_url: "https://rabble.divine.video".into(),
                    win_count: 1,
                    top_videos: vec![],
                }],
            },
            AwardHistorySection {
                slug: "diviner_of_the_week",
                title: "Diviner of the Week",
                description: "Weekly winners.",
                series_url: None,
                total_unique: 1,
                entries: vec![AwardHistoryEntry {
                    period_key: "2026-W51".into(),
                    winner_name: "imrdaviis".into(),
                    winner_picture: Some("https://media.divine.video/avatar.png".into()),
                    profile_url: "https://imrdaviis.divine.video".into(),
                    win_count: 1,
                    top_videos: vec![
                        AwardVideoThumb {
                            title: "Playable loop".into(),
                            thumbnail: "https://media.divine.video/thumb1.png".into(),
                            video_url: "https://divine.video/video/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                            media_url: Some("https://media.divine.video/clip1.mp4".into()),
                        },
                        AwardVideoThumb {
                            title: "Thumbnail only".into(),
                            thumbnail: "https://media.divine.video/thumb2.png".into(),
                            video_url: "https://divine.video/video/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
                            media_url: None,
                        },
                    ],
                }],
            },
            AwardHistorySection {
                slug: "",
                title: "Custom",
                description: "No slug.",
                series_url: None,
                total_unique: 1,
                entries: vec![AwardHistoryEntry {
                    period_key: "2026-04-12".into(),
                    winner_name: "no-slug-winner".into(),
                    winner_picture: None,
                    profile_url: "https://divine.video/example".into(),
                    win_count: 1,
                    top_videos: vec![],
                }],
            },
            AwardHistorySection {
                slug: "diviner_of_the_month",
                title: "Diviner of the Month",
                description: "Monthly winners.",
                series_url: None,
                total_unique: 1,
                entries: vec![AwardHistoryEntry {
                    period_key: "../evil".into(),
                    winner_name: "hostile".into(),
                    winner_picture: None,
                    profile_url: "https://divine.video/example".into(),
                    win_count: 1,
                    top_videos: vec![],
                }],
            },
        ],
    });

    assert!(html.contains(
        r#"<a class="reel-pill-link" href="/reel/diviner_of_the_day/2026-04-12">Share reel →</a>"#
    ));
    assert!(html.contains(
        r#"<a class="reel-pill-link" href="/reel/diviner_of_the_week/2026-W51">Share reel →</a>"#
    ));
    assert_eq!(
        html.matches(r#"class="reel-pill-link""#).count(),
        2,
        "empty slug and unsafe period_key entries must omit Share reel links"
    );
    assert!(html.contains(r#"data-reel-url="/reel/diviner_of_the_week/2026-W51""#));
    assert_eq!(
        html.matches(r#"data-reel-url="/reel/diviner_of_the_week/2026-W51""#)
            .count(),
        1,
        "only playable thumb cards with safe media_url should emit data-reel-url"
    );
    assert!(!html.contains("/reel//"));
    assert!(!html.contains("/reel/diviner_of_the_month/"));
}

#[test]
fn period_top_videos_url_and_parser_scope_by_author_window_and_engagement() {
    let winner = "03c49dd3d68fdd15fc0bc7dff669d652af313408bfd6dde10daf27b02f54eb50";
    let other_creator = "5ab67f7d7fed4f781008c0ec0d26c8113f9fb46094a8346246c70c75e75db9fb";
    let period_start = 1_797_206_400;
    let fallback_start = 1_795_219_200;
    let period_end = 1_797_811_200;

    let url =
        build_period_top_videos_url("https://api.divine.video", winner, period_end, 50).unwrap();
    assert_eq!(
        url.as_str(),
        "https://api.divine.video/api/users/03c49dd3d68fdd15fc0bc7dff669d652af313408bfd6dde10daf27b02f54eb50/videos?sort=recent&before=1797811200&limit=50&view=compact"
    );
    assert!(
        build_period_top_videos_url("https://api.divine.video", "not-hex", period_end, 50).is_err()
    );

    let body = serde_json::json!([
        {
            "id": "1111111111111111111111111111111111111111111111111111111111111111",
            "pubkey": other_creator,
            "created_at": period_start + 100,
            "title": "Someone else's viral video",
            "thumbnail": "https://media.divine.video/other",
            "engagement_score": 9999,
            "views": 50000
        },
        {
            "id": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "pubkey": winner,
            "created_at": period_start + 100,
            "title": "Lower engagement in period",
            "thumbnail": "https://media.divine.video/1",
            "engagement_score": 10,
            "views": 100
        },
        {
            "id": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "pubkey": winner,
            "created_at": period_start + 100,
            "title": "Duplicate",
            "thumbnail": "https://media.divine.video/dup",
            "engagement_score": 999,
            "views": 999
        },
        {
            "id": "not-hex",
            "pubkey": winner,
            "created_at": period_start + 100,
            "title": "Bad id",
            "thumbnail": "https://media.divine.video/bad",
            "engagement_score": 500
        },
        {
            "id": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
            "pubkey": winner,
            "created_at": period_start + 100,
            "title": "Insecure thumb",
            "thumbnail": "http://media.divine.video/insecure",
            "engagement_score": 500
        },
        {
            "id": "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
            "pubkey": winner,
            "created_at": period_start + 200,
            "title": "Top engagement in period",
            "thumbnail": "https://media.divine.video/2",
            "video_url": "https://media.divine.video/2.mp4",
            "engagement_score": 80,
            "views": 200
        },
        {
            "id": "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
            "pubkey": winner,
            "created_at": fallback_start + 100,
            "title": "Fallback within 30d",
            "thumbnail": "https://media.divine.video/3",
            "engagement_score": 250,
            "views": 1000
        },
        {
            "id": "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
            "pubkey": winner,
            "created_at": period_end,
            "title": "Published after period ended",
            "thumbnail": "https://media.divine.video/after",
            "engagement_score": 9999
        },
        {
            "id": "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
            "pubkey": winner,
            "created_at": fallback_start - 10,
            "title": "Older than 30d fallback",
            "thumbnail": "https://media.divine.video/too-old",
            "engagement_score": 9999
        }
    ])
    .to_string();

    let parsed = parse_period_top_videos_response(
        &body,
        winner,
        period_start,
        fallback_start,
        period_end,
        3,
    )
    .unwrap();
    assert_eq!(parsed.len(), 3);
    assert_eq!(
        parsed[0].event_id, "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc",
        "in-period videos must rank before fallback videos and sort by engagement"
    );
    assert_eq!(
        parsed[0].media_url.as_deref(),
        Some("https://media.divine.video/2.mp4")
    );
    assert_eq!(
        parsed[1].event_id,
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    );
    assert_eq!(
        parsed[2].event_id,
        "dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd",
        "30-day fallback tops up remaining slots without leaking other authors or out-of-window videos"
    );
}

#[test]
fn route_path_maps_root_health_and_unknown_paths() {
    assert_eq!(route_path("/"), PublicRoute::LandingPage);
    assert_eq!(route_path("/healthz"), PublicRoute::Health);
    assert_eq!(route_path("/missing"), PublicRoute::NotFound);
}

#[test]
fn classify_public_route_matches_shared_app_assets() {
    assert_eq!(
        classify_public_route("/app/boot.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::BootJs)
    );
    assert_eq!(
        classify_public_route("/app/auth/profile.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::AuthProfileJs)
    );
    assert_eq!(
        classify_public_route("/app/auth/return_to.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::AuthReturnToJs)
    );
    assert_eq!(
        classify_public_route("/app/media/blossom.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::MediaBlossomJs)
    );
    assert_eq!(
        classify_public_route("/app/views/me_empty_state.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::ViewsMeEmptyStateJs)
    );
    assert_eq!(
        classify_public_route("/app/views/new_text_fields.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::ViewsNewTextFieldsJs)
    );
    assert_eq!(
        classify_public_route("/app/nostr/publish.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::NostrPublishJs)
    );
    assert_eq!(
        classify_public_route("/app/nostr/profile_metadata.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::NostrProfileMetadataJs)
    );
    assert_eq!(classify_public_route("/new"), PublicRouteMatch::NewPage);
    assert_eq!(
        classify_public_route("/auth/callback"),
        PublicRouteMatch::AuthCallbackPage
    );
    assert_eq!(
        classify_public_route("/p/npub1example"),
        PublicRouteMatch::ProfilePage
    );
    assert_eq!(
        classify_public_route("/b/naddr1example"),
        PublicRouteMatch::BadgePage
    );
}

#[test]
fn classify_public_route_matches_badge_edit_page() {
    assert_eq!(
        classify_public_route("/b/naddr1example/edit"),
        PublicRouteMatch::BadgeEditPage
    );
    assert_eq!(
        classify_public_route("/b/naddr1example"),
        PublicRouteMatch::BadgePage
    );
    assert_eq!(
        classify_public_route("/app/views/edit_badge.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::ViewsEditBadgeJs)
    );
    assert_eq!(
        classify_public_route("/app/views/markdown.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::ViewsMarkdownJs)
    );
}

#[test]
fn classify_public_route_matches_relays_page_and_asset() {
    assert_eq!(
        classify_public_route("/relays"),
        PublicRouteMatch::RelaysPage
    );
    assert_eq!(
        classify_public_route("/app/views/relays.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::ViewsRelaysJs)
    );
}

#[test]
fn public_routes_classify_2026_showcase_and_badge_artwork() {
    assert_eq!(
        classify_public_route("/2026"),
        PublicRouteMatch::Showcase2026
    );
    assert_eq!(
        classify_public_route("/2026-preview"),
        PublicRouteMatch::Showcase2026Preview
    );
    assert_eq!(
        classify_public_route("/robots.txt"),
        PublicRouteMatch::RobotsTxt
    );
    assert_eq!(
        classify_public_route("/badges/diviner-of-the-year-2026.png"),
        PublicRouteMatch::BadgeArtworkYear2026
    );
    assert_eq!(
        classify_public_route("/badges/top-10-diviner-2026.png"),
        PublicRouteMatch::BadgeArtworkTop10_2026
    );
    assert_eq!(
        classify_public_route("/badges/preview/diviner-of-the-year-2026.png"),
        PublicRouteMatch::PreviewBadgeArtworkYear2026
    );
    assert_eq!(
        classify_public_route("/badges/preview/top-10-diviner-2026.png"),
        PublicRouteMatch::PreviewBadgeArtworkTop10_2026
    );
    assert_eq!(
        classify_public_route("/2026/extra"),
        PublicRouteMatch::NotFound
    );
    assert_eq!(
        classify_public_route("/api/awards/diviner_of_the_day/winners"),
        PublicRouteMatch::AwardWinnersApi
    );
    assert_eq!(
        classify_public_route("/api/awards/diviner_of_the_week/winners"),
        PublicRouteMatch::AwardWinnersApi
    );
    assert_eq!(
        classify_public_route("/api/awards/diviner_of_the_month/winners"),
        PublicRouteMatch::AwardWinnersApi
    );
    assert_eq!(
        classify_public_route("/api/awards/unknown_award/winners"),
        PublicRouteMatch::NotFound
    );
    assert_eq!(
        classify_public_route("/app/views/landing.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::ViewsLandingJs)
    );
}

#[test]
fn classify_public_route_matches_highlight_reel_routes() {
    assert_eq!(
        classify_public_route("/reel/diviner_of_the_day/2026-12-26"),
        PublicRouteMatch::AwardReelPage
    );
    assert_eq!(
        classify_public_route("/reel/diviner_of_the_week/2026-W51"),
        PublicRouteMatch::AwardReelPage
    );
    assert_eq!(
        classify_public_route("/reel/diviner_of_the_month/2026-11"),
        PublicRouteMatch::AwardReelPage
    );
    assert_eq!(
        parse_award_reel_path("/reel/diviner_of_the_day/2026-12-26"),
        Some(("diviner_of_the_day", "2026-12-26"))
    );
    assert_eq!(
        parse_award_reel_path("/reel/diviner_of_the_week/2026-W51"),
        Some(("diviner_of_the_week", "2026-W51"))
    );
    assert_eq!(
        parse_award_reel_path("/reel/diviner_of_the_month/2026-11"),
        Some(("diviner_of_the_month", "2026-11"))
    );
    assert_eq!(
        classify_public_route("/reel/2026/1"),
        PublicRouteMatch::Showcase2026ReelPage(1)
    );
    assert_eq!(
        classify_public_route("/reel/2026/10"),
        PublicRouteMatch::Showcase2026ReelPage(10)
    );

    for invalid in [
        "/reel/2026/0",
        "/reel/2026/01",
        "/reel/2026/+1",
        "/reel/2026/11",
        "/reel/2026/abc",
        "/reel/2026/1/extra",
        "/reel/2026/",
        "/reel/unknown/2026-12-26",
        "/reel/diviner_of_the_day/",
        "/reel/diviner_of_the_day/..",
        "/reel/diviner_of_the_day/2026-12-26/extra",
    ] {
        assert_eq!(
            classify_public_route(invalid),
            PublicRouteMatch::NotFound,
            "expected NotFound for {invalid}"
        );
        assert_eq!(
            parse_award_reel_path(invalid),
            None,
            "expected None from parse_award_reel_path for {invalid}"
        );
    }

    assert_eq!(
        classify_public_route("/app/views/reel.js"),
        PublicRouteMatch::AppAsset(PublicAppAsset::ViewsReelJs)
    );
    assert_eq!(
        classify_public_route("/api/reels/diviner_of_the_day/2026-12-26"),
        PublicRouteMatch::AwardReelApi
    );
    assert_eq!(
        classify_public_route("/api/reels/diviner_of_the_week/2026-W51"),
        PublicRouteMatch::AwardReelApi
    );
    assert_eq!(
        classify_public_route("/api/reels/diviner_of_the_month/2026-11"),
        PublicRouteMatch::AwardReelApi
    );
    for invalid_api in [
        "/api/reels/unknown/2026-12-26",
        "/api/reels/2026/1",
        "/api/reels/diviner_of_the_day/",
        "/api/reels/diviner_of_the_day/..",
        "/api/reels/diviner_of_the_day/2026-12-26/extra",
    ] {
        assert_eq!(
            classify_public_route(invalid_api),
            PublicRouteMatch::NotFound,
            "expected NotFound for {invalid_api}"
        );
    }
}

fn completed_winner_run(slug: &str, period_key: &str, pubkey: &str, name: &str) -> AwardRun {
    let mut run = AwardRun::completed(slug, period_key, "daily", "evt1");
    run.winner_pubkey = Some(pubkey.to_string());
    run.winner_display_name = Some(name.to_string());
    run.winner_nip05 = Some(format!("{name}@divine.video"));
    run
}

struct StubRunsRepo {
    runs_by_slug: std::collections::HashMap<String, Vec<AwardRun>>,
}

#[async_trait(?Send)]
impl AwardRepository for StubRunsRepo {
    async fn insert_badge_definition_seed(
        &self,
        _record: &BadgeDefinitionRecord,
    ) -> Result<(), AppError> {
        unimplemented!()
    }
    async fn load_badge_definition(
        &self,
        _award_slug: &str,
    ) -> Result<Option<BadgeDefinitionRecord>, AppError> {
        unimplemented!()
    }
    async fn save_badge_definition(&self, _record: &BadgeDefinitionRecord) -> Result<(), AppError> {
        unimplemented!()
    }
    async fn upsert_award_run(&self, _run: AwardRun) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn claim_winner(&self, _proposed: &AwardRun) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn claim_prepared_award(
        &self,
        _award_slug: &str,
        _period_key: &str,
        _proposed: &SignedNostrEvent,
    ) -> Result<AwardRun, AppError> {
        unimplemented!()
    }
    async fn load_recent_completed_runs(
        &self,
        award_slug: &str,
        limit: usize,
    ) -> Result<Vec<AwardRun>, AppError> {
        Ok(self
            .runs_by_slug
            .get(award_slug)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .take(limit)
            .collect())
    }
    async fn load_completed_run_for_period(
        &self,
        award_slug: &str,
        period_key: &str,
    ) -> Result<Option<AwardRun>, AppError> {
        Ok(self
            .runs_by_slug
            .get(award_slug)
            .and_then(|runs| runs.iter().find(|run| run.period_key == period_key))
            .cloned())
    }
    async fn record_reel_mp4_url(&self, _: &str, _: &str, _: &str) -> Result<bool, AppError> {
        unimplemented!()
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

struct StubVideosClient;

#[async_trait(?Send)]
impl PeriodTopVideosClient for StubVideosClient {
    async fn top_videos_for_period(
        &self,
        author_pubkey: &str,
        _start: DateTime<Utc>,
        _end: DateTime<Utc>,
        _limit: usize,
    ) -> Result<Vec<PeriodVideoThumb>, AppError> {
        Ok(vec![PeriodVideoThumb {
            event_id: format!("{:0<64}", author_pubkey.chars().take(8).collect::<String>()),
            title: format!("Clip for {}", &author_pubkey[..4]),
            thumbnail: format!("https://media.divine.video/{}.jpg", &author_pubkey[..4]),
            media_url: Some(format!(
                "https://media.divine.video/{}.mp4",
                &author_pubkey[..4]
            )),
        }])
    }
}

#[test]
fn deduplicate_runs_by_winner_keeps_latest_win_and_counts_repeats_case_insensitively() {
    let pk_a = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let pk_b = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let hidden = DIVINER_AWARD_HIDDEN_PUBKEYS[0];
    let mut empty_run = AwardRun::completed("diviner_of_the_day", "2026-12-21", "daily", "e0");
    empty_run.winner_pubkey = None;

    let runs = vec![
        completed_winner_run("diviner_of_the_day", "2026-12-26", pk_a, "imrdaviis"),
        completed_winner_run("diviner_of_the_day", "2026-12-25", pk_b, "nate"),
        completed_winner_run(
            "diviner_of_the_day",
            "2026-12-25",
            &hidden.to_ascii_uppercase(),
            "hidden_creator",
        ),
        completed_winner_run(
            "diviner_of_the_day",
            "2026-12-24",
            &pk_a.to_ascii_uppercase(),
            "imrdaviis",
        ),
        empty_run,
        completed_winner_run("diviner_of_the_day", "2026-12-23", pk_a, "imrdaviis"),
    ];

    let deduped = deduplicate_runs_by_winner(runs);
    assert_eq!(deduped.len(), 2);
    assert_eq!(deduped[0].0.period_key, "2026-12-26");
    assert_eq!(deduped[0].1, 3);
    assert_eq!(deduped[1].0.period_key, "2026-12-25");
    assert_eq!(deduped[1].1, 1);
}

#[test]
fn build_view_and_winners_page_deduplicate_and_paginate_unique_winners() {
    let mut daily_runs = Vec::new();
    // Creator 0 wins twice, creators 1..=7 win once -> 8 unique winners across 9 runs.
    daily_runs.push(completed_winner_run(
        "diviner_of_the_day",
        "2026-12-26",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "creator0",
    ));
    daily_runs.push(completed_winner_run(
        "diviner_of_the_day",
        "2026-12-25",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "creator0",
    ));
    for idx in 1..=7u8 {
        let pk = format!("{idx:064x}");
        let day = 25 - idx;
        daily_runs.push(completed_winner_run(
            "diviner_of_the_day",
            &format!("2026-12-{day:02}"),
            &pk,
            &format!("creator{idx}"),
        ));
    }

    let mut runs_by_slug = std::collections::HashMap::new();
    runs_by_slug.insert("diviner_of_the_day".to_string(), daily_runs);
    let repo = StubRunsRepo { runs_by_slug };
    let videos = StubVideosClient;

    let view = block_on(build_view_with_videos(
        &repo,
        &videos,
        "https://divine.video",
    ))
    .unwrap();
    let daily = &view.sections[0];
    assert_eq!(daily.slug, "diviner_of_the_day");
    assert_eq!(daily.total_unique, 8);
    assert_eq!(daily.entries.len(), 5);
    assert_eq!(daily.entries[0].winner_name, "creator0");
    assert_eq!(daily.entries[0].win_count, 2);
    assert_eq!(daily.entries[0].top_videos.len(), 1);
    assert_eq!(daily.entries[4].winner_name, "creator4");

    let html = render_page(&view);
    assert!(html.contains("2026-12-26 &middot; 2 wins"));
    assert!(html.contains(r#"class="load-more-btn""#));
    assert!(html.contains("Explore more winners (5 of 8 shown) →"));
    assert!(html.contains(r#"src="/app/views/landing.js""#));

    // Page 2 from offset 5 with limit 2 returns creators 5 and 6 with next_offset = Some(7).
    let page2 = block_on(build_award_winners_page(
        &repo,
        &videos,
        "diviner_of_the_day",
        "https://divine.video",
        5,
        2,
    ))
    .unwrap();
    assert_eq!(page2.total_unique, 8);
    assert_eq!(page2.entries.len(), 2);
    assert_eq!(page2.entries[0].winner_name, "creator5");
    assert_eq!(page2.entries[1].winner_name, "creator6");
    assert_eq!(page2.entries[0].top_videos.len(), 1);
    assert_eq!(page2.next_offset, Some(7));

    // Final page from offset 7 returns creator 7 with next_offset = None.
    let page3 = block_on(build_award_winners_page(
        &repo,
        &videos,
        "diviner_of_the_day",
        "https://divine.video",
        7,
        6,
    ))
    .unwrap();
    assert_eq!(page3.entries.len(), 1);
    assert_eq!(page3.entries[0].winner_name, "creator7");
    assert_eq!(page3.next_offset, None);

    // Unknown slug returns Config error.
    let bad = block_on(build_award_winners_page(
        &repo,
        &videos,
        "not_an_award",
        "https://divine.video",
        0,
        6,
    ));
    assert!(matches!(bad, Err(AppError::Config(_))));
}

#[test]
fn landing_page_omits_explore_more_button_and_script_when_all_unique_winners_are_shown() {
    let html = render_page(&LandingPageView {
        sections: vec![AwardHistorySection {
            slug: "diviner_of_the_month",
            title: "Diviner of the Month",
            description: "Monthly winners.",
            series_url: None,
            total_unique: 1,
            entries: vec![AwardHistoryEntry {
                period_key: "2026-11".into(),
                winner_name: "rabble".into(),
                winner_picture: None,
                profile_url: "https://rabble.divine.video".into(),
                win_count: 1,
                top_videos: vec![],
            }],
        }],
    });

    assert!(!html.contains(r#"class="load-more-btn""#));
    assert!(!html.contains("/app/views/landing.js"));
}

struct MigratedVideosClient {
    new_pubkey: String,
}

#[async_trait(?Send)]
impl PeriodTopVideosClient for MigratedVideosClient {
    async fn top_videos_for_period(
        &self,
        author_pubkey: &str,
        start: DateTime<Utc>,
        _end: DateTime<Utc>,
        _limit: usize,
    ) -> Result<Vec<PeriodVideoThumb>, AppError> {
        if author_pubkey == self.new_pubkey && start == DateTime::<Utc>::UNIX_EPOCH {
            return Ok(vec![PeriodVideoThumb {
                event_id: "1".repeat(64),
                title: "Active account clip".into(),
                thumbnail: "https://media.divine.video/active.jpg".into(),
                media_url: Some("https://media.divine.video/active.mp4".into()),
            }]);
        }
        Ok(Vec::new())
    }
}

#[test]
fn migrated_creator_remaps_old_slot_merges_wins_and_keeps_all_three_award_categories() {
    let migration = CREATOR_ACCOUNT_MIGRATIONS[0];
    let mut runs_by_slug = std::collections::HashMap::new();
    // Daily: won under both new and old accounts -> merged into one Daily entry with 2 wins.
    runs_by_slug.insert(
        "diviner_of_the_day".to_string(),
        vec![
            completed_winner_run(
                "diviner_of_the_day",
                "2026-12-26",
                migration.new_pubkey,
                migration.display_name,
            ),
            completed_winner_run(
                "diviner_of_the_day",
                "2026-06-27",
                migration.old_pubkey,
                "imrdavis",
            ),
        ],
    );
    // Weekly: won under new account -> still appears in Weekly independently of Daily.
    runs_by_slug.insert(
        "diviner_of_the_week".to_string(),
        vec![completed_winner_run(
            "diviner_of_the_week",
            "2026-W51",
            migration.new_pubkey,
            migration.display_name,
        )],
    );
    // Monthly: won only under old deleted account -> remapped to new account + active fallback video.
    runs_by_slug.insert(
        "diviner_of_the_month".to_string(),
        vec![completed_winner_run(
            "diviner_of_the_month",
            "2026-06",
            migration.old_pubkey,
            "imrdavis",
        )],
    );

    let repo = StubRunsRepo { runs_by_slug };
    let videos = MigratedVideosClient {
        new_pubkey: migration.new_pubkey.to_string(),
    };
    let view = block_on(build_view_with_videos(
        &repo,
        &videos,
        "https://divine.video",
    ))
    .unwrap();

    // Appears once in Daily (merged wins = 2), once in Weekly (1 win), once in Monthly (remapped).
    let daily = &view.sections[0];
    assert_eq!(daily.entries.len(), 1);
    assert_eq!(daily.entries[0].winner_name, migration.display_name);
    assert_eq!(daily.entries[0].win_count, 2);

    let weekly = &view.sections[1];
    assert_eq!(weekly.entries.len(), 1);
    assert_eq!(weekly.entries[0].winner_name, migration.display_name);
    assert_eq!(weekly.entries[0].win_count, 1);

    let monthly = &view.sections[2];
    assert_eq!(monthly.entries.len(), 1);
    assert_eq!(monthly.entries[0].period_key, "2026-06");
    assert_eq!(monthly.entries[0].winner_name, migration.display_name);
    assert_eq!(
        monthly.entries[0].profile_url,
        "https://imrdaviis.divine.video"
    );
    assert_eq!(
        monthly.entries[0].winner_picture.as_deref(),
        Some(migration.picture)
    );
    assert_eq!(monthly.entries[0].top_videos.len(), 1);
    assert_eq!(
        monthly.entries[0].top_videos[0].title,
        "Active account clip"
    );
}
