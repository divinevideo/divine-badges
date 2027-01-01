use std::collections::HashMap;
use std::sync::Mutex;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use divine_badges::awards::{
    DIVINER_OF_THE_YEAR_2026_AWARD, TOP_10_2026_BADGE_IMAGE_URL, TOP_10_DIVINER_2026_AWARD,
    YEAR_2026_BADGE_IMAGE_URL,
};
use divine_badges::divine_api::PeriodVideoThumb;
use divine_badges::eligibility::{CREATOR_ACCOUNT_MIGRATIONS, DIVINER_AWARD_HIDDEN_PUBKEYS};
use divine_badges::error::AppError;
use divine_badges::landing_page::AwardVideoThumb;
use divine_badges::models::{AwardRun, BadgeDefinitionRecord, DiscordDeliveryClaim};
use divine_badges::nostr::SignedNostrEvent;
use divine_badges::ports::{AwardRepository, PeriodTopVideosClient};
use divine_badges::public_routes::{parse_admin_award_reel_mp4_path, parse_award_reel_api_path};
use divine_badges::reel_page::{
    build_award_reel_view, build_showcase_2026_reel_view, render_reel_page,
    showcase_2026_reel_is_public, validate_reel_mp4_url, HighlightReelView,
};
use divine_badges::showcase_2026::{embedded_showcase_2026, ShowcaseStatus};
use futures::executor::block_on;

const TEST_ISSUER_PUBKEY: &str = "e21369e63b98f58de8aa171ec9794006eb0118891ae70895106d44525b718d2b";
const TEST_CREATOR_BASE_URL: &str = "https://divine.video";
const TEST_PUBLIC_BASE_URL: &str = "https://badges.divine.video";

struct StubReelRepo {
    runs_by_key: HashMap<(String, String), AwardRun>,
}

#[async_trait(?Send)]
impl AwardRepository for StubReelRepo {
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
        _award_slug: &str,
        _limit: usize,
    ) -> Result<Vec<AwardRun>, AppError> {
        unimplemented!()
    }
    async fn load_completed_run_for_period(
        &self,
        award_slug: &str,
        period_key: &str,
    ) -> Result<Option<AwardRun>, AppError> {
        Ok(self
            .runs_by_key
            .get(&(award_slug.to_string(), period_key.to_string()))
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

struct MigratedFallbackVideosClient {
    calls: Mutex<Vec<(String, DateTime<Utc>, DateTime<Utc>, usize)>>,
    active_pubkey: String,
}

#[async_trait(?Send)]
impl PeriodTopVideosClient for MigratedFallbackVideosClient {
    async fn top_videos_for_period(
        &self,
        author_pubkey: &str,
        start: DateTime<Utc>,
        end: DateTime<Utc>,
        limit: usize,
    ) -> Result<Vec<PeriodVideoThumb>, AppError> {
        self.calls
            .lock()
            .unwrap()
            .push((author_pubkey.to_string(), start, end, limit));
        // Return empty for the narrow 2026-06 window, and a video on the wide
        // UNIX_EPOCH fallback window for the active account.
        if author_pubkey.eq_ignore_ascii_case(&self.active_pubkey)
            && start == DateTime::<Utc>::UNIX_EPOCH
        {
            return Ok(vec![PeriodVideoThumb {
                event_id: "1111111111111111111111111111111111111111111111111111111111111111".into(),
                title: "Active account loop".into(),
                thumbnail: "https://media.divine.video/active-thumb.jpg".into(),
                media_url: Some("https://media.divine.video/active-clip.mp4".into()),
            }]);
        }
        Ok(Vec::new())
    }
}

#[test]
fn award_reel_hides_hidden_pubkeys_and_remaps_migrated_creator_with_active_fallback_videos() {
    let migration = CREATOR_ACCOUNT_MIGRATIONS[0];
    let hidden = DIVINER_AWARD_HIDDEN_PUBKEYS[0];

    let mut hidden_run = AwardRun::completed("diviner_of_the_month", "2026-07", "monthly", "e1");
    hidden_run.winner_pubkey = Some(hidden.to_ascii_uppercase());
    hidden_run.winner_display_name = Some("Hidden Winner".into());

    let mut migrated_run = AwardRun::completed("diviner_of_the_month", "2026-06", "monthly", "e2");
    migrated_run.winner_pubkey = Some(migration.old_pubkey.to_string());
    migrated_run.winner_display_name = Some("old_imrdavis".into());
    migrated_run.winner_nip05 = Some("_@oldimrdavis.divine.video".into());
    migrated_run.winner_picture = Some("https://media.divine.video/old-avatar.png".into());
    migrated_run.reel_mp4_url = Some("https://media.divine.video/reel-2026-06.mp4".into());

    let mut hostile_mp4_run =
        AwardRun::completed("diviner_of_the_day", "2026-12-26", "daily", "e3");
    hostile_mp4_run.winner_pubkey =
        Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into());
    hostile_mp4_run.winner_display_name = Some("Safe Creator".into());
    hostile_mp4_run.reel_mp4_url = Some("javascript:alert(1)".into());

    let mut runs_by_key = HashMap::new();
    runs_by_key.insert(
        ("diviner_of_the_month".into(), "2026-07".into()),
        hidden_run,
    );
    runs_by_key.insert(
        ("diviner_of_the_month".into(), "2026-06".into()),
        migrated_run,
    );
    runs_by_key.insert(
        ("diviner_of_the_day".into(), "2026-12-26".into()),
        hostile_mp4_run,
    );

    let repo = StubReelRepo { runs_by_key };
    let videos = MigratedFallbackVideosClient {
        calls: Mutex::new(Vec::new()),
        active_pubkey: migration.new_pubkey.to_string(),
    };

    // Hidden pubkey must return None (404).
    let hidden_view = block_on(build_award_reel_view(
        &repo,
        &videos,
        "diviner_of_the_month",
        "2026-07",
        TEST_CREATOR_BASE_URL,
        TEST_PUBLIC_BASE_URL,
    ))
    .unwrap();
    assert_eq!(hidden_view, None);

    // Unknown slug, invalid period key, and missing run must return None.
    assert_eq!(
        block_on(build_award_reel_view(
            &repo,
            &videos,
            "unknown_award",
            "2026-06",
            TEST_CREATOR_BASE_URL,
            TEST_PUBLIC_BASE_URL,
        ))
        .unwrap(),
        None
    );
    assert_eq!(
        block_on(build_award_reel_view(
            &repo,
            &videos,
            "diviner_of_the_month",
            "not-a-period",
            TEST_CREATOR_BASE_URL,
            TEST_PUBLIC_BASE_URL,
        ))
        .unwrap(),
        None
    );
    assert_eq!(
        block_on(build_award_reel_view(
            &repo,
            &videos,
            "diviner_of_the_month",
            "2026-05",
            TEST_CREATOR_BASE_URL,
            TEST_PUBLIC_BASE_URL,
        ))
        .unwrap(),
        None
    );

    // Migrated account remaps profile, avatar, link, and uses active-account fallback videos.
    let migrated_view = block_on(build_award_reel_view(
        &repo,
        &videos,
        "diviner_of_the_month",
        "2026-06",
        TEST_CREATOR_BASE_URL,
        TEST_PUBLIC_BASE_URL,
    ))
    .unwrap()
    .expect("migrated monthly winner should produce a reel view");

    assert_eq!(migrated_view.award_title, "Diviner of the Month");
    assert_eq!(migrated_view.award_slug, "diviner_of_the_month");
    assert_eq!(migrated_view.period_label, "2026-06");
    assert_eq!(migrated_view.creator_name, "𝖎𝖒𝖗𝖉𝖆𝖛𝖎𝖎𝖘 💀");
    assert_eq!(
        migrated_view.creator_profile_url,
        "https://imrdaviis.divine.video"
    );
    assert_eq!(
        migrated_view.creator_picture.as_deref(),
        Some(migration.picture)
    );
    assert_eq!(
        migrated_view.reel_canonical_url,
        "https://badges.divine.video/reel/diviner_of_the_month/2026-06"
    );
    assert_eq!(
        migrated_view.reel_mp4_url.as_deref(),
        Some("https://media.divine.video/reel-2026-06.mp4")
    );
    assert!(!migrated_view.preview);
    assert_eq!(migrated_view.videos.len(), 1);
    assert_eq!(migrated_view.videos[0].title, "Active account loop");
    assert_eq!(
        migrated_view.videos[0].media_url.as_deref(),
        Some("https://media.divine.video/active-clip.mp4")
    );
    assert_eq!(
        migrated_view.videos[0].video_url,
        "https://divine.video/video/1111111111111111111111111111111111111111111111111111111111111111"
    );

    {
        let recorded_calls = videos.calls.lock().unwrap();
        assert_eq!(recorded_calls.len(), 2);
        assert_eq!(recorded_calls[0].0, migration.new_pubkey);
        assert_eq!(recorded_calls[1].0, migration.new_pubkey);
        assert_eq!(recorded_calls[1].1, DateTime::<Utc>::UNIX_EPOCH);
    }

    let serialized = serde_json::to_value(&migrated_view).expect("view should serialize to JSON");
    assert_eq!(serialized["award_slug"], "diviner_of_the_month");
    assert_eq!(serialized["period_label"], "2026-06");
    assert_eq!(serialized["creator_name"], "𝖎𝖒𝖗𝖉𝖆𝖛𝖎𝖎𝖘 💀");
    assert_eq!(
        serialized["reel_mp4_url"],
        "https://media.divine.video/reel-2026-06.mp4"
    );

    // Hostile non-HTTPS reel_mp4_url is dropped by the view builder.
    let hostile_view = block_on(build_award_reel_view(
        &repo,
        &videos,
        "diviner_of_the_day",
        "2026-12-26",
        TEST_CREATOR_BASE_URL,
        TEST_PUBLIC_BASE_URL,
    ))
    .unwrap()
    .expect("safe creator run should produce a view");
    assert_eq!(hostile_view.reel_mp4_url, None);
}

#[test]
fn showcase_2026_reel_builds_rank_1_and_rank_10_with_correct_titles_and_rejects_invalid_rank() {
    let mut snapshot = embedded_showcase_2026().expect("embedded 2026 snapshot should be valid");
    snapshot.status = ShowcaseStatus::Preview;
    snapshot.entries[0].reel_mp4_url = "https://media.divine.video/2026-rank1.mp4".into();

    assert_eq!(
        build_showcase_2026_reel_view(
            &snapshot,
            0,
            TEST_CREATOR_BASE_URL,
            TEST_PUBLIC_BASE_URL,
            Some(TEST_ISSUER_PUBKEY),
        ),
        None
    );
    assert_eq!(
        build_showcase_2026_reel_view(
            &snapshot,
            11,
            TEST_CREATOR_BASE_URL,
            TEST_PUBLIC_BASE_URL,
            Some(TEST_ISSUER_PUBKEY),
        ),
        None
    );

    let rank1 = build_showcase_2026_reel_view(
        &snapshot,
        1,
        TEST_CREATOR_BASE_URL,
        TEST_PUBLIC_BASE_URL,
        Some(TEST_ISSUER_PUBKEY),
    )
    .expect("rank 1 should produce a reel view");
    assert_eq!(rank1.award_title, "Diviner of the Year 2026");
    assert_eq!(rank1.award_slug, DIVINER_OF_THE_YEAR_2026_AWARD.slug);
    assert_eq!(rank1.period_label, "2026");
    assert_eq!(rank1.creator_name, "improvising nate");
    assert_eq!(
        rank1.creator_profile_url,
        "https://improvisingnate.divine.video"
    );
    assert_eq!(
        rank1.reel_canonical_url,
        "https://badges.divine.video/reel/2026/1"
    );
    assert_eq!(
        rank1.badge_url.as_deref(),
        Some(
            format!(
                "{TEST_PUBLIC_BASE_URL}/b/30009:{TEST_ISSUER_PUBKEY}:{}",
                DIVINER_OF_THE_YEAR_2026_AWARD.d_tag
            )
            .as_str()
        )
    );
    assert_eq!(
        rank1.reel_mp4_url.as_deref(),
        Some("https://media.divine.video/2026-rank1.mp4")
    );
    assert!(rank1.preview);
    assert_eq!(rank1.videos.len(), 3);

    snapshot.status = ShowcaseStatus::Final;
    let rank10 = build_showcase_2026_reel_view(
        &snapshot,
        10,
        TEST_CREATOR_BASE_URL,
        TEST_PUBLIC_BASE_URL,
        Some(TEST_ISSUER_PUBKEY),
    )
    .expect("rank 10 should produce a reel view");
    assert_eq!(rank10.award_title, "#10 · Top 10 Diviner of 2026");
    assert_eq!(rank10.award_slug, TOP_10_DIVINER_2026_AWARD.slug);
    assert_eq!(
        rank10.reel_canonical_url,
        "https://badges.divine.video/reel/2026/10"
    );
    assert_eq!(
        rank10.badge_url.as_deref(),
        Some(
            format!(
                "{TEST_PUBLIC_BASE_URL}/b/30009:{TEST_ISSUER_PUBKEY}:{}",
                TOP_10_DIVINER_2026_AWARD.d_tag
            )
            .as_str()
        )
    );
    assert!(!rank10.preview);

    let rank10_no_issuer = build_showcase_2026_reel_view(
        &snapshot,
        10,
        TEST_CREATOR_BASE_URL,
        TEST_PUBLIC_BASE_URL,
        None,
    )
    .expect("rank 10 without issuer pubkey should still build");
    assert_eq!(rank10_no_issuer.badge_url, None);
}

#[test]
fn render_reel_page_emits_og_tags_download_button_and_escapes_hostile_copy() {
    let view = HighlightReelView {
        award_title: r#"Diviner of the Month <script>alert(1)</script>"#.into(),
        award_slug: "diviner_of_the_month".into(),
        period_label: "2026-06".into(),
        creator_name: r#"<b>"Hostile"</b>"#.into(),
        creator_picture: Some("https://media.divine.video/avatar.png".into()),
        creator_profile_url: "https://imrdaviis.divine.video".into(),
        reel_canonical_url: "https://badges.divine.video/reel/diviner_of_the_month/2026-06".into(),
        badge_url: Some(format!(
            "https://badges.divine.video/b/30009:{TEST_ISSUER_PUBKEY}:diviner-of-the-month"
        )),
        reel_mp4_url: Some("https://media.divine.video/reel-stitched.mp4".into()),
        videos: vec![
            AwardVideoThumb {
                title: r#"Clip 1 <img src=x onerror=alert(1)>"#.into(),
                thumbnail: "https://media.divine.video/thumb-1.jpg".into(),
                video_url: "https://divine.video/video/1111111111111111111111111111111111111111111111111111111111111111".into(),
                media_url: Some("https://media.divine.video/clip-1.mp4".into()),
            },
            AwardVideoThumb {
                title: "Clip 2".into(),
                thumbnail: "https://media.divine.video/thumb-2.jpg".into(),
                video_url: "https://divine.video/video/2222222222222222222222222222222222222222222222222222222222222222".into(),
                media_url: Some("https://media.divine.video/clip-2.mp4".into()),
            },
        ],
        preview: false,
    };

    let html = render_reel_page(&view);

    // OG and Twitter Card metadata.
    assert!(html.contains(r#"<meta property="og:title" content=""#));
    assert!(html.contains(r#"<meta property="og:description" content=""#));
    assert!(html.contains(r#"<meta property="og:type" content="website">"#));
    assert!(html.contains(
        r#"<meta property="og:url" content="https://badges.divine.video/reel/diviner_of_the_month/2026-06">"#
    ));
    assert!(html.contains(
        r#"<meta property="og:image" content="https://media.divine.video/thumb-1.jpg">"#
    ));
    assert!(html.contains(
        r#"<meta property="og:video" content="https://media.divine.video/reel-stitched.mp4">"#
    ));
    assert!(html.contains(r#"<meta property="og:video:type" content="video/mp4">"#));
    assert!(html.contains(r#"<meta name="twitter:card" content="summary_large_image">"#));
    assert!(html.contains(r#"<meta name="twitter:title" content=""#));
    assert!(html.contains(r#"<meta name="twitter:description" content=""#));
    assert!(html.contains(
        r#"<meta name="twitter:image" content="https://media.divine.video/thumb-1.jpg">"#
    ));

    // Required Task 3 DOM hooks.
    assert!(html.contains(r#"<video class="reel-stage-player""#));
    assert!(html.contains(r#"src="https://media.divine.video/clip-1.mp4""#));
    assert!(html.contains(r#"poster="https://media.divine.video/thumb-1.jpg""#));
    // Multi-clip player must NOT set loop on <video> so `ended` advances cleanly.
    let video_tag_start = html.find("<video ").expect("video tag should exist");
    let video_tag_end = html[video_tag_start..]
        .find('>')
        .expect("video tag should close");
    let video_open_tag = &html[video_tag_start..video_tag_start + video_tag_end + 1];
    assert!(video_open_tag.contains("controls"));
    assert!(video_open_tag.contains("autoplay"));
    assert!(video_open_tag.contains("playsinline"));
    assert!(
        !video_open_tag.contains(" loop"),
        "multi-clip reel video must omit loop attribute: {video_open_tag}"
    );

    assert!(html.contains(r#"<p class="reel-stage-title">"#));
    assert!(html.contains(
        r#"<a class="reel-stage-watch" href="https://divine.video/video/1111111111111111111111111111111111111111111111111111111111111111" target="_blank" rel="noopener noreferrer">Open on divine.video ↗</a>"#
    ));
    assert!(html.contains(r#"class="reel-clip-btn reel-clip-btn--active""#));
    assert!(html.contains(r#"data-clip-index="0""#));
    assert!(html.contains(r#"aria-pressed="true""#));
    assert!(html.contains(r#"data-clip-index="1""#));
    assert!(html.contains(r#"data-media-url="https://media.divine.video/clip-2.mp4""#));
    assert!(html.contains(r#"data-thumb-url="https://media.divine.video/thumb-2.jpg""#));
    assert!(html.contains(r#"data-video-title="Clip 2""#));
    assert!(html.contains(
        r#"data-watch-url="https://divine.video/video/2222222222222222222222222222222222222222222222222222222222222222""#
    ));
    assert!(html.contains(r#"class="reel-share-btn""#));
    assert!(html.contains(
        r#"data-share-url="https://badges.divine.video/reel/diviner_of_the_month/2026-06""#
    ));
    assert!(html.contains(r#"data-share-title=""#));
    assert!(html.contains(
        r#"<a class="reel-download-btn" href="https://media.divine.video/reel-stitched.mp4" download>Download reel (MP4)</a>"#
    ));
    assert!(html.contains(r#"<script type="module" src="/app/views/reel.js"></script>"#));

    // Escaping hostile input.
    assert!(!html.contains("<script>alert(1)</script>"));
    assert!(!html.contains("<img src=x"));
    assert!(!html.contains("<b>\"Hostile\"</b>"));
    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(html.contains("&lt;b&gt;&quot;Hostile&quot;&lt;/b&gt;"));
    assert!(html.contains("Clip 1 &lt;img src=x onerror=alert(1)&gt;"));

    // Single playable video sets `loop`.
    let mut single_clip = view.clone();
    single_clip.videos.truncate(1);
    let single_html = render_reel_page(&single_clip);
    let single_start = single_html.find("<video ").expect("single clip video");
    let single_end = single_html[single_start..].find('>').unwrap();
    let single_open_tag = &single_html[single_start..single_start + single_end + 1];
    assert!(
        single_open_tag.contains(" loop"),
        "single-clip reel video must set loop attribute: {single_open_tag}"
    );

    // Hostile or missing reel_mp4_url omits og:video and download button.
    let mut no_mp4 = view.clone();
    no_mp4.reel_mp4_url = None;
    let no_mp4_html = render_reel_page(&no_mp4);
    assert!(!no_mp4_html.contains("og:video"));
    assert!(!no_mp4_html.contains(r#"class="reel-download-btn""#));
    assert!(!no_mp4_html.contains("Download reel (MP4)"));

    for bad_mp4 in [
        "javascript:alert(1)",
        "http://media.divine.video/insecure.mp4",
        "https://user:pass@media.divine.video/creds.mp4",
        "https://media.divine.video/has space.mp4",
        "https://media.divine.video/ctrl\n.mp4",
    ] {
        let mut hostile_mp4 = view.clone();
        hostile_mp4.reel_mp4_url = Some(bad_mp4.into());
        hostile_mp4.creator_picture = Some("javascript:alert(2)".into());
        hostile_mp4.creator_profile_url = "javascript:alert(3)".into();
        hostile_mp4.badge_url = Some("javascript:alert(4)".into());
        let hostile_mp4_html = render_reel_page(&hostile_mp4);
        assert!(!hostile_mp4_html.contains("og:video"), "rejected {bad_mp4}");
        assert!(
            !hostile_mp4_html.contains(r#"class="reel-download-btn""#),
            "rejected {bad_mp4}"
        );
        assert!(!hostile_mp4_html.contains("Download reel (MP4)"));
        assert!(!hostile_mp4_html.contains("javascript:"));
    }

    // Videos with no playable HTTPS media_url omit <video> while still using valid thumbnail for og:image.
    let mut unplayable_videos = view.clone();
    unplayable_videos.videos = vec![AwardVideoThumb {
        title: "Thumb only".into(),
        thumbnail: "https://media.divine.video/thumb-only.jpg".into(),
        video_url: "https://divine.video/video/3333333333333333333333333333333333333333333333333333333333333333".into(),
        media_url: Some("http://insecure.divine.video/clip.mp4".into()),
    }];
    let unplayable_html = render_reel_page(&unplayable_videos);
    assert!(!unplayable_html.contains("<video"));
    assert!(unplayable_html.contains(
        r#"<meta property="og:image" content="https://media.divine.video/thumb-only.jpg">"#
    ));

    // Empty videos falls back og:image to creator_picture when valid HTTPS.
    let mut picture_fallback = view.clone();
    picture_fallback.videos.clear();
    let picture_fallback_html = render_reel_page(&picture_fallback);
    assert!(!picture_fallback_html.contains("<video"));
    assert!(picture_fallback_html
        .contains(r#"<meta property="og:image" content="https://media.divine.video/avatar.png">"#));

    // Empty videos list renders a clean trophy card state without <video>.
    let empty_videos_view = HighlightReelView {
        award_title: "Diviner of the Year 2026".into(),
        award_slug: DIVINER_OF_THE_YEAR_2026_AWARD.slug.into(),
        period_label: "2026".into(),
        creator_name: "No Clips Yet".into(),
        creator_picture: None,
        creator_profile_url: "https://noclips.divine.video".into(),
        reel_canonical_url: "https://badges.divine.video/reel/2026/1".into(),
        badge_url: None,
        reel_mp4_url: None,
        videos: vec![],
        preview: true,
    };
    let empty_html = render_reel_page(&empty_videos_view);
    assert!(!empty_html.contains("<video"));
    assert!(empty_html.contains(r#"class="reel-share-btn""#));
    assert!(empty_html.contains(r#"<script type="module" src="/app/views/reel.js"></script>"#));
    assert!(empty_html.contains(&format!(
        r#"<meta property="og:image" content="{YEAR_2026_BADGE_IMAGE_URL}">"#
    )));
    assert!(empty_html.contains("Preview"));

    // Top 10 fallback OG image when no thumbnails or picture exist.
    let mut top10_empty = empty_videos_view.clone();
    top10_empty.award_slug = TOP_10_DIVINER_2026_AWARD.slug.into();
    top10_empty.award_title = "#10 · Top 10 Diviner of 2026".into();
    top10_empty.preview = false;
    let top10_html = render_reel_page(&top10_empty);
    assert!(top10_html.contains(&format!(
        r#"<meta property="og:image" content="{TOP_10_2026_BADGE_IMAGE_URL}">"#
    )));
    assert!(!top10_html.contains("Preview"));

    // Recurring award fallback OG image when no thumbnails or picture exist.
    let mut daily_empty = empty_videos_view;
    daily_empty.award_slug = "diviner_of_the_day".into();
    daily_empty.award_title = "Diviner of the Day".into();
    daily_empty.period_label = "2026-12-26".into();
    daily_empty.preview = false;
    let daily_html = render_reel_page(&daily_empty);
    assert!(
        daily_html.contains(r#"<meta property="og:image" content="https://divine.video/og.png">"#)
    );
    assert!(daily_html.contains("prefers-reduced-motion"));
}

#[test]
fn reel_api_and_admin_mp4_path_parsers_extract_valid_slugs_and_reject_invalid_paths() {
    assert_eq!(
        parse_award_reel_api_path("/api/reels/diviner_of_the_day/2026-12-26"),
        Some(("diviner_of_the_day", "2026-12-26"))
    );
    assert_eq!(
        parse_award_reel_api_path("/api/reels/diviner_of_the_week/2026-W51"),
        Some(("diviner_of_the_week", "2026-W51"))
    );
    assert_eq!(
        parse_award_reel_api_path("/api/reels/diviner_of_the_month/2026-11"),
        Some(("diviner_of_the_month", "2026-11"))
    );
    for bad_api in [
        "/api/reels/unknown/2026-12-26",
        "/api/reels/diviner_of_the_day/",
        "/api/reels/diviner_of_the_day/..",
        "/api/reels/diviner_of_the_day/2026-12-26/extra",
        "/api/reels/diviner_of_the_day/2026_12_26",
        "/reel/diviner_of_the_day/2026-12-26",
    ] {
        assert_eq!(
            parse_award_reel_api_path(bad_api),
            None,
            "expected None for {bad_api}"
        );
    }

    assert_eq!(
        parse_admin_award_reel_mp4_path("/admin/awards/diviner_of_the_day/2026-12-26/reel-mp4"),
        Some(("diviner_of_the_day", "2026-12-26"))
    );
    assert_eq!(
        parse_admin_award_reel_mp4_path("/admin/awards/diviner_of_the_week/2026-W51/reel-mp4"),
        Some(("diviner_of_the_week", "2026-W51"))
    );
    assert_eq!(
        parse_admin_award_reel_mp4_path("/admin/awards/diviner_of_the_month/2026-11/reel-mp4"),
        Some(("diviner_of_the_month", "2026-11"))
    );
    for bad_admin in [
        "/admin/awards/unknown/2026-12-26/reel-mp4",
        "/admin/awards/diviner_of_the_day//reel-mp4",
        "/admin/awards/diviner_of_the_day/../reel-mp4",
        "/admin/awards/diviner_of_the_day/2026-12-26",
        "/admin/awards/diviner_of_the_day/2026-12-26/reel-mp4/extra",
        "/admin/awards/diviner_of_the_day/a/b/reel-mp4",
        "/admin/publish-profile",
    ] {
        assert_eq!(
            parse_admin_award_reel_mp4_path(bad_admin),
            None,
            "expected None for {bad_admin}"
        );
    }
}

#[test]
fn validate_reel_mp4_url_requires_strict_https_without_whitespace_or_credentials() {
    assert_eq!(
        validate_reel_mp4_url("https://media.divine.video/reels/2026-12-26.mp4").unwrap(),
        "https://media.divine.video/reels/2026-12-26.mp4"
    );
    assert_eq!(
        validate_reel_mp4_url("https://cdn.example.com/reel.mp4?v=1").unwrap(),
        "https://cdn.example.com/reel.mp4?v=1"
    );

    for invalid in [
        "",
        "http://media.divine.video/reel.mp4",
        "javascript:alert(1)",
        "data:video/mp4;base64,AAAA",
        "https://media.divine.video/reel with space.mp4",
        " https://media.divine.video/reel.mp4",
        "https://media.divine.video/reel.mp4 ",
        "https://media.divine.video/reel\n.mp4",
        "https://user:pass@media.divine.video/reel.mp4",
        "https://user@media.divine.video/reel.mp4",
        "https://",
        "not-a-url",
    ] {
        assert!(
            validate_reel_mp4_url(invalid).is_err(),
            "expected error for {invalid:?}"
        );
    }
}

#[test]
fn showcase_2026_reel_launch_gate_matches_snapshot_public_window() {
    let mut snapshot = embedded_showcase_2026().expect("embedded 2026 snapshot should be valid");
    let before_launch: DateTime<Utc> = "2026-12-31T10:59:59Z".parse().unwrap();
    let at_launch: DateTime<Utc> = "2026-12-31T11:00:00Z".parse().unwrap();
    let after_launch: DateTime<Utc> = "2027-01-01T00:00:00Z".parse().unwrap();

    snapshot.status = ShowcaseStatus::Preview;
    for now in [before_launch, at_launch, after_launch] {
        assert!(!showcase_2026_reel_is_public(&snapshot, now));
        assert_eq!(
            showcase_2026_reel_is_public(&snapshot, now),
            snapshot.is_public_at(now)
        );
    }

    snapshot.status = ShowcaseStatus::Final;
    assert!(!showcase_2026_reel_is_public(&snapshot, before_launch));
    assert!(showcase_2026_reel_is_public(&snapshot, at_launch));
    assert!(showcase_2026_reel_is_public(&snapshot, after_launch));
    for now in [before_launch, at_launch, after_launch] {
        assert_eq!(
            showcase_2026_reel_is_public(&snapshot, now),
            snapshot.is_public_at(now)
        );
    }
}

#[test]
fn annual_films_have_a_matching_player_poster_and_download_for_each_creator() {
    let mut snapshot = embedded_showcase_2026().unwrap();
    for rank in 1..=10 {
        let filename = format!("diviner-2026-{rank}");
        let url = format!("{TEST_PUBLIC_BASE_URL}/films/{filename}.mp4");
        let idx = usize::from(rank - 1);
        snapshot.entries[idx].reel_mp4_url = url.clone();
        let view = build_showcase_2026_reel_view(
            &snapshot,
            rank,
            TEST_CREATOR_BASE_URL,
            TEST_PUBLIC_BASE_URL,
            None,
        )
        .unwrap();
        let html = render_reel_page(&view);
        assert!(html.contains(&format!(
            r#"src="/films/{filename}.mp4" poster="/films/{filename}.jpg""#
        )));
        assert!(html.contains(&format!(r#"download="{filename}.mp4""#)));
        assert!(!html.contains("data-copy="));
        assert!(!html.contains(r#"class="reel-share-btn""#));
        assert!(html.contains("data-send"));
        assert!(html.contains(&format!("/2026#creator-{rank}")));
        // The clip switcher clears relative sources on .reel-stage-player.
        assert!(html.contains(r#"class="annual-film" controls playsinline preload="none""#));
        assert!(!html.contains(r#"class="reel-clip-btn""#));
    }
    snapshot.entries[0].reel_mp4_url = snapshot.entries[1].reel_mp4_url.clone();
    let wrong = build_showcase_2026_reel_view(
        &snapshot,
        1,
        TEST_CREATOR_BASE_URL,
        TEST_PUBLIC_BASE_URL,
        None,
    )
    .unwrap();
    assert!(wrong.reel_mp4_url.is_none());
}
