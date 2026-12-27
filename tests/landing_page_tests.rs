use divine_badges::divine_api::{build_period_top_videos_url, parse_period_top_videos_response};
use divine_badges::landing_page::{
    render_page, render_page_with_showcase_2026, route_path, AwardHistoryEntry,
    AwardHistorySection, AwardVideoThumb, LandingPageView, PublicRoute,
};
use divine_badges::profile::DIVINE_BADGES_PROFILE;
use divine_badges::public_routes::{classify_public_route, PublicAppAsset, PublicRouteMatch};

#[test]
fn render_page_groups_recent_history_by_award() {
    let html = render_page(&LandingPageView {
        sections: vec![
            AwardHistorySection {
                title: "Diviner of the Day",
                description: "Daily winners from the closed UTC day.",
                entries: vec![AwardHistoryEntry {
                    period_key: "2026-04-12".into(),
                    winner_name: "rabble".into(),
                    winner_picture: Some("https://cdn.divine.video/rabble.png".into()),
                    profile_url: "https://rabble.divine.video".into(),
                    top_videos: vec![],
                }],
            },
            AwardHistorySection {
                title: "Diviner of the Week",
                description: "Weekly winners from the closed UTC week.",
                entries: vec![],
            },
            AwardHistorySection {
                title: "Diviner of the Month",
                description: "Monthly winners from the closed UTC month.",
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
}

#[test]
fn hourly_status_copy_does_not_rewrite_winner_data() {
    let html = render_page(&LandingPageView {
        sections: vec![AwardHistorySection {
            title: "Diviner of the Day",
            description: "Daily winners from the closed UTC day.",
            entries: vec![AwardHistoryEntry {
                period_key: "2026-04-12".into(),
                winner_name: "updated daily".into(),
                winner_picture: None,
                profile_url: "https://divine.video/example".into(),
                top_videos: vec![],
            }],
        }],
    });

    assert!(html.contains("Live &middot; checked hourly"));
    assert!(html.contains(">updated daily</a>"));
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

    assert!(wrangler.contains("crons = [\"35 * * * *\"]"));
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
    assert!(render_page_with_showcase_2026(&view, true).contains(r#"href="/2026""#));
}

#[test]
fn landing_page_renders_safe_period_video_thumbnails_on_winner_cards() {
    let html = render_page(&LandingPageView {
        sections: vec![AwardHistorySection {
            title: "Diviner of the Week",
            description: "Weekly winners.",
            entries: vec![AwardHistoryEntry {
                period_key: "2026-W51".into(),
                winner_name: "imrdaviis".into(),
                winner_picture: Some("https://media.divine.video/avatar.png".into()),
                profile_url: "https://imrdaviis.divine.video".into(),
                top_videos: vec![
                    AwardVideoThumb {
                        title: "DIY <script>Hammer".into(),
                        thumbnail: "https://media.divine.video/thumb1.png".into(),
                        video_url: "https://divine.video/video/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                    },
                    AwardVideoThumb {
                        title: "Unsafe thumb".into(),
                        thumbnail: "javascript:alert(1)".into(),
                        video_url: "https://divine.video/video/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
                    },
                ],
            }],
        }],
    });

    assert!(html.contains(r#"class="winner-thumbs""#));
    assert!(html.contains(r#"src="https://media.divine.video/thumb1.png""#));
    assert!(html.contains("DIY &lt;script&gt;Hammer"));
    assert!(!html.contains("<script>"));
    assert!(!html.contains("javascript:alert(1)"));
    assert!(!html.contains("Unsafe thumb"));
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
        classify_public_route("/badges/diviner-of-the-year-2026.png"),
        PublicRouteMatch::BadgeArtworkYear2026
    );
    assert_eq!(
        classify_public_route("/badges/top-10-diviner-2026.png"),
        PublicRouteMatch::BadgeArtworkTop10_2026
    );
    assert_eq!(
        classify_public_route("/2026/extra"),
        PublicRouteMatch::NotFound
    );
}
