use divine_badges::awards::{
    DIVINER_OF_THE_YEAR_2026_AWARD, TOP_10_2026_BADGE_IMAGE_URL, TOP_10_DIVINER_2026_AWARD,
    YEAR_2026_BADGE_IMAGE_URL,
};
use divine_badges::showcase_2026::{embedded_showcase_2026, ShowcaseStatus, TopVideoHighlight};
use divine_badges::showcase_page::{
    render_showcase_2026_page, render_showcase_2026_preview_page, NOINDEX_ROBOTS_DIRECTIVE,
    PREVIEW_TOP_10_2026_BADGE_IMAGE_PATH, PREVIEW_YEAR_2026_BADGE_IMAGE_PATH, ROBOTS_TXT_BODY,
};

const TEST_ISSUER_PUBKEY: &str = "e21369e63b98f58de8aa171ec9794006eb0118891ae70895106d44525b718d2b";
const TEST_CREATOR_BASE_URL: &str = "https://divine.video";

#[test]
fn renders_winner_hero_all_ten_creators_badge_links_and_methodology() {
    let snapshot = embedded_showcase_2026().expect("embedded 2026 snapshot should be valid");
    let html =
        render_showcase_2026_page(&snapshot, Some(TEST_ISSUER_PUBKEY), TEST_CREATOR_BASE_URL);

    assert!(html.contains("<title>Diviner of the Year 2026 · Divine</title>"));
    assert!(html.contains("improvising nate"));

    let year_badge_href = format!(
        "/b/30009:{TEST_ISSUER_PUBKEY}:{}",
        DIVINER_OF_THE_YEAR_2026_AWARD.d_tag
    );
    let top10_badge_href = format!(
        "/b/30009:{TEST_ISSUER_PUBKEY}:{}",
        TOP_10_DIVINER_2026_AWARD.d_tag
    );
    assert!(
        html.contains(&year_badge_href),
        "expected #1 badge link {year_badge_href}"
    );
    assert!(
        html.contains(&top10_badge_href),
        "expected Top 10 badge CTA link {top10_badge_href}"
    );

    for rank in 1..=10 {
        let marker = format!("#{rank}");
        assert!(html.contains(&marker), "expected rank marker {marker}");
    }

    for expected_url in [
        "https://improvisingnate.divine.video",
        "https://returnthemap.divine.video",
        "https://slopaganda.divine.video",
        "https://ogab.divine.video",
        "https://bennygoboom.divine.video",
        "https://ryguy.divine.video",
        "https://breezyboy.divine.video",
        "https://paranoidguy.divine.video",
        "https://imrdaviis.divine.video",
        "https://retrashhh.divine.video",
    ] {
        assert!(
            html.contains(expected_url),
            "expected creator link {expected_url}"
        );
    }

    assert!(html.contains(&format!(
        r#"<meta property="og:image" content="{YEAR_2026_BADGE_IMAGE_URL}">"#
    )));
    assert!(html.contains(TOP_10_2026_BADGE_IMAGE_URL));
    assert!(html.contains("5,461"));
    assert!(html.contains("40,185"));
    assert!(html.contains(
        "https://divine.video/video/eee071679240ed0cec08a21e57a4da83a0a7afe81009e305227dea5672bca50d"
    ));
    assert!(html.contains("How to use Divine"));
    assert!(html.contains("A lot of new users today!"));
    assert!(html.contains("Thank you Divine Team!"));
    assert!(html.contains("grid-template-columns:repeat(5,minmax(0,1fr))"));
    assert!(html.contains(
        "https://media.divine.video/3f89fe85ce40acee67099992af2aee7da04a66d8038854d8e5b7cb85bebd433c"
    ));
    assert!(html.contains(r#"class="reel-card""#));
    assert!(html.contains(
        r#"data-media-url="https://media.divine.video/717e1d5a6e07e48f53d0ff500fc389106f8d0f3b4f07a920d7d48e95baf51144""#
    ));
    assert!(html.contains(r#"src="/app/views/landing.js""#));
    assert!(html.contains("How 2026 was scored"));
    assert!(html.contains("prefers-reduced-motion"));
}

#[test]
fn preview_status_shows_preview_banner_and_final_hides_it() {
    let mut snapshot = embedded_showcase_2026().expect("embedded 2026 snapshot should be valid");
    snapshot.status = ShowcaseStatus::Preview;
    let preview_html =
        render_showcase_2026_page(&snapshot, Some(TEST_ISSUER_PUBKEY), TEST_CREATOR_BASE_URL);
    assert!(preview_html.contains("Preview"));
    assert!(preview_html.contains("2027-01-01 00:00 NZDT"));
    assert!(preview_html.contains("2026-12-31 11:00 UTC"));

    snapshot.status = ShowcaseStatus::Final;
    let final_html =
        render_showcase_2026_page(&snapshot, Some(TEST_ISSUER_PUBKEY), TEST_CREATOR_BASE_URL);
    assert!(
        !final_html.contains("Preview"),
        "final showcase page must hide the preview banner"
    );
    assert!(
        !final_html.contains("2027-01-01"),
        "final showcase page must not show the preview lock date banner"
    );
    assert!(
        !final_html.contains("NZDT"),
        "final showcase page must not show the preview timezone notice"
    );
}

#[test]
fn escapes_hostile_html_and_handles_missing_top_video_and_picture() {
    let mut snapshot = embedded_showcase_2026().expect("embedded 2026 snapshot should be valid");
    let removed_video_id = snapshot.entries[1]
        .top_video
        .as_ref()
        .expect("entry 2 has a top video in fixture")
        .event_id
        .clone();

    snapshot.entries[1].display_name = "<script>alert(1)</script>".into();
    snapshot.entries[1].picture = String::new();
    snapshot.entries[1].top_video = None;
    snapshot.entries[1].top_videos.clear();

    snapshot.entries[2].picture = "javascript:alert(1)".into();
    snapshot.entries[2].top_videos.clear();
    snapshot.entries[2].top_video = Some(TopVideoHighlight {
        event_id: "ab".repeat(32),
        title: "   ".into(),
        thumbnail: "javascript:alert(2)".into(),
        media_url: "javascript:alert(3)".into(),
    });
    snapshot.entries[3].top_videos.clear();
    snapshot.entries[3].top_video = Some(TopVideoHighlight {
        event_id: "cbd9a62e30857c904de61339609277f8baab919145c77ac47e46542c189fd0f0".into(),
        title: r#""Best" <img src=x onerror=alert(1)>"#.into(),
        thumbnail: "https://media.divine.video/safe-thumb".into(),
        media_url: "https://media.divine.video/safe-media".into(),
    });
    snapshot.entries[4].top_videos.clear();
    snapshot.entries[4].top_video = Some(TopVideoHighlight {
        event_id: "not-a-64-hex-event-id".into(),
        title: "Should not render".into(),
        thumbnail: String::new(),
        media_url: String::new(),
    });

    let html =
        render_showcase_2026_page(&snapshot, Some(TEST_ISSUER_PUBKEY), TEST_CREATOR_BASE_URL);

    assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
    assert!(!html.contains("<script>"));
    assert!(!html.contains("<img src=x"));
    assert!(html.contains("&quot;Best&quot; &lt;img src=x onerror=alert(1)&gt;"));
    assert!(html.contains(r#"src="https://media.divine.video/safe-thumb""#));
    assert!(!html.contains("javascript:"));
    assert!(!html.contains("not-a-64-hex-event-id"));
    assert!(!html.contains("Should not render"));
    assert!(html.contains(r#"class="placeholder""#));
    assert!(
        !html.contains(&format!("/video/{removed_video_id}")),
        "entry with top_video: None must omit any /video/ link"
    );
    assert!(html.contains("Watch top 2026 video"));

    for entry in &mut snapshot.entries {
        entry.top_video = None;
        entry.top_videos.clear();
    }
    let no_videos_html =
        render_showcase_2026_page(&snapshot, Some(TEST_ISSUER_PUBKEY), TEST_CREATOR_BASE_URL);
    assert!(
        !no_videos_html.contains("/video/"),
        "page must omit all /video/ links when every entry has top_video: None"
    );
}

#[test]
fn omits_badge_links_when_issuer_pubkey_is_none() {
    let snapshot = embedded_showcase_2026().expect("embedded 2026 snapshot should be valid");
    let html = render_showcase_2026_page(&snapshot, None, TEST_CREATOR_BASE_URL);

    assert!(html.contains("<title>Diviner of the Year 2026 · Divine</title>"));
    assert!(!html.contains("/b/30009:"));
}

#[test]
fn preview_route_is_strictly_noindex_omits_social_cards_and_uses_preview_artwork() {
    let snapshot = embedded_showcase_2026().expect("embedded 2026 snapshot should be valid");
    let html = render_showcase_2026_preview_page(
        &snapshot,
        Some(TEST_ISSUER_PUBKEY),
        TEST_CREATOR_BASE_URL,
    );

    assert!(html.contains(&format!(
        r#"<meta name="robots" content="{NOINDEX_ROBOTS_DIRECTIVE}">"#
    )));
    assert!(html.contains(&format!(
        r#"<meta name="googlebot" content="{NOINDEX_ROBOTS_DIRECTIVE}">"#
    )));
    assert!(!html.contains(r#"property="og:"#));
    assert!(!html.contains(r#"name="twitter:"#));
    assert!(html.contains(PREVIEW_YEAR_2026_BADGE_IMAGE_PATH));
    assert!(html.contains(PREVIEW_TOP_10_2026_BADGE_IMAGE_PATH));
    assert!(!html.contains(YEAR_2026_BADGE_IMAGE_URL));
    assert!(!html.contains(TOP_10_2026_BADGE_IMAGE_URL));
    assert!(html.contains("Diviner of the Year 2026"));

    assert!(ROBOTS_TXT_BODY.contains("User-agent: *"));
    assert!(ROBOTS_TXT_BODY.contains("Disallow: /2026-preview"));
    assert!(ROBOTS_TXT_BODY.contains("Disallow: /badges/preview/"));
}

#[test]
fn groups_reel_actions_separately_from_winner_navigation() {
    let snapshot = embedded_showcase_2026().expect("embedded 2026 snapshot should be valid");
    let html =
        render_showcase_2026_page(&snapshot, Some(TEST_ISSUER_PUBKEY), TEST_CREATOR_BASE_URL);

    assert!(
        html.contains(r#"<a class="watch-reel" href="/reel/2026/1">Watch reel</a>"#),
        "expected #1 spotlight Watch reel button"
    );
    assert!(html
        .contains(r#"<div class="winner-foot"><div class="film-actions"><a class="watch-reel""#));
    let links = html
        .split_once(r#"<div class="winner-links">"#)
        .unwrap()
        .1
        .split_once("</div>")
        .unwrap()
        .0;
    assert!(links.contains("View profile"));
    assert!(links.contains("View badge"));
    assert!(!links.contains("download"));
    for rank in 1..=10 {
        let card_link = format!(r#"<a class="watch-reel" href="/reel/2026/{rank}">Watch reel</a>"#);
        assert!(
            html.contains(&card_link),
            "expected Top 10 card Watch reel link for rank #{rank}"
        );
    }
    assert!(
        html.contains(r#"data-reel-url="/reel/2026/1""#),
        "expected playable #1 reel cards to expose data-reel-url"
    );
    assert!(
        html.contains(r#"data-reel-url="/reel/2026/10""#),
        "expected playable #10 reel cards to expose data-reel-url"
    );

    let mut non_playable = snapshot.clone();
    for entry in &mut non_playable.entries {
        if let Some(video) = entry.top_video.as_mut() {
            video.media_url.clear();
        }
        for video in &mut entry.top_videos {
            video.media_url.clear();
        }
    }
    let non_playable_html = render_showcase_2026_page(
        &non_playable,
        Some(TEST_ISSUER_PUBKEY),
        TEST_CREATOR_BASE_URL,
    );
    assert!(
        !non_playable_html.contains("data-reel-url="),
        "non-playable reel cards must omit data-reel-url"
    );
}

#[test]
fn countdown_precedes_results_on_both_showcase_routes() {
    let snapshot = embedded_showcase_2026().unwrap();
    for html in [
        render_showcase_2026_page(&snapshot, None, TEST_CREATOR_BASE_URL),
        render_showcase_2026_preview_page(&snapshot, None, TEST_CREATOR_BASE_URL),
    ] {
        assert!(html.find("<video ").unwrap() < html.find(r#"class="spotlight""#).unwrap());
        assert!(html.contains(r#"controls playsinline preload="none""#));
        assert!(!html.contains("autoplay"));
        assert!(html.contains(r#"<track kind="captions" srclang="en""#));
        assert!(html.contains(r##"href="#creators""##));
        assert!(html.contains(r#"id="creators""#));
        assert!(html.contains(r#"download="countdown.mp4""#));
        assert!(!html.contains("data-copy="));
        assert!(!html.contains("Copy link"));
        assert!(!html.contains("Copy caption"));
        assert!(html.contains("data-send"));
        for asset in [
            "countdown.mp4",
            "countdown.jpg",
            "countdown.vtt",
            "countdown.css",
            "share.css",
            "share.js",
            "divine.svg",
        ] {
            assert!(html.contains(&format!("/films/{asset}")));
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("public/films")
                .join(asset);
            let size = std::fs::metadata(path).unwrap().len();
            assert!(size > 0 && size < 25 * 1024 * 1024);
        }
    }
}

#[test]
fn only_configured_creator_films_offer_video_sharing_on_the_results_page() {
    let mut snapshot = embedded_showcase_2026().unwrap();
    for entry in &mut snapshot.entries {
        entry.reel_mp4_url.clear();
    }
    for rank in [1, 2] {
        snapshot.entries[rank - 1].reel_mp4_url =
            format!("https://badges.divine.video/films/diviner-2026-{rank}.mp4");
    }
    let html = render_showcase_2026_page(&snapshot, None, TEST_CREATOR_BASE_URL);
    for rank in [1, 2] {
        assert!(html.contains(&format!(r#"download="diviner-2026-{rank}.mp4""#)));
        assert!(html.contains(&format!(r#"id="creator-{rank}""#)));
    }
    assert!(!html.contains("diviner-2026-3.mp4"));
    assert!(html.contains(r#"class="watch-reel" href="/reel/2026/3""#));
}
