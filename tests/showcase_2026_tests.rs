use divine_badges::eligibility::{DIVINER_AWARD_EXCLUDED_PUBKEYS, DIVINER_AWARD_HIDDEN_PUBKEYS};
use divine_badges::error::AppError;
use divine_badges::showcase_2026::{
    embedded_showcase_2026, parse_and_validate_showcase_snapshot, Showcase2026Snapshot,
    ShowcaseStatus, TopVideoHighlight, DIVINE_HQ_PUBKEY, SHOWCASE_2026_COUNT, SHOWCASE_2026_KEY,
};

fn valid_snapshot_json() -> serde_json::Value {
    let raw = include_str!("../data/showcase_2026.json");
    serde_json::from_str(raw).expect("embedded showcase snapshot JSON should parse")
}

#[test]
fn embedded_showcase_2026_snapshot_is_valid() {
    let snapshot =
        embedded_showcase_2026().expect("embedded 2026 showcase snapshot should be valid");

    assert_eq!(SHOWCASE_2026_KEY, "2026");
    assert_eq!(SHOWCASE_2026_COUNT, 10);
    assert_eq!(
        DIVINE_HQ_PUBKEY,
        "c4a39f1291291d452405cd8ddd798c4a29a3858c52cd0d843f1f6852cf17682e"
    );
    assert_eq!(snapshot.year, 2026);
    assert_eq!(snapshot.status, ShowcaseStatus::Final);
    assert_eq!(snapshot.as_of_utc, snapshot.period_end_utc);
    assert!(snapshot.period_start_utc < snapshot.period_end_utc);
    assert_eq!(snapshot.entries.len(), SHOWCASE_2026_COUNT);

    let ranks: Vec<u8> = snapshot.entries.iter().map(|entry| entry.rank).collect();
    assert_eq!(ranks, (1..=10).collect::<Vec<u8>>());

    assert_eq!(snapshot.winner().rank, 1);
    assert_eq!(snapshot.winner().pubkey, snapshot.entries[0].pubkey);
    assert_eq!(snapshot.winner().top_videos.len(), 5);
    assert!(!snapshot.winner().best_display_name().is_empty());
}

#[test]
fn best_display_name_falls_back_from_display_name_to_name_to_pubkey() {
    let snapshot = embedded_showcase_2026().expect("embedded snapshot");
    let mut creator = snapshot.winner().clone();

    creator.display_name = "  Creator One  ".into();
    creator.name = "creator_one".into();
    assert_eq!(creator.best_display_name(), "Creator One");

    creator.display_name = "   ".into();
    creator.name = "  creator_one  ".into();
    assert_eq!(creator.best_display_name(), "creator_one");

    creator.name = "".into();
    assert_eq!(creator.best_display_name(), creator.pubkey);
}

#[test]
fn rejects_wrong_entry_count_and_non_sequential_ranks() {
    let mut nine_entries = valid_snapshot_json();
    nine_entries["entries"].as_array_mut().unwrap().pop();
    assert!(parse_and_validate_showcase_snapshot(&nine_entries.to_string()).is_err());

    let mut swapped_ranks = valid_snapshot_json();
    swapped_ranks["entries"][1]["rank"] = serde_json::json!(3);
    swapped_ranks["entries"][2]["rank"] = serde_json::json!(2);
    assert!(parse_and_validate_showcase_snapshot(&swapped_ranks.to_string()).is_err());

    let mut wrong_year = valid_snapshot_json();
    wrong_year["year"] = serde_json::json!(2025);
    assert!(parse_and_validate_showcase_snapshot(&wrong_year.to_string()).is_err());

    let mut inverted_period = valid_snapshot_json();
    inverted_period["period_start_utc"] = serde_json::json!("2027-01-01T00:00:00Z");
    inverted_period["period_end_utc"] = serde_json::json!("2026-01-01T00:00:00Z");
    assert!(parse_and_validate_showcase_snapshot(&inverted_period.to_string()).is_err());
}

#[test]
fn rejects_duplicate_pubkeys() {
    let mut duplicate = valid_snapshot_json();
    let rank_1_pubkey = duplicate["entries"][0]["pubkey"].clone();
    duplicate["entries"][1]["pubkey"] = rank_1_pubkey;
    assert!(parse_and_validate_showcase_snapshot(&duplicate.to_string()).is_err());

    let mut duplicate_upper = valid_snapshot_json();
    let rank_1_upper = duplicate_upper["entries"][0]["pubkey"]
        .as_str()
        .unwrap()
        .to_ascii_uppercase();
    duplicate_upper["entries"][1]["pubkey"] = serde_json::json!(rank_1_upper);
    assert!(parse_and_validate_showcase_snapshot(&duplicate_upper.to_string()).is_err());
}

#[test]
fn rejects_excluded_personnel_and_divine_hq_pubkeys() {
    let mut excluded_staff = valid_snapshot_json();
    excluded_staff["entries"][4]["pubkey"] = serde_json::json!(DIVINER_AWARD_EXCLUDED_PUBKEYS[0]);
    assert!(parse_and_validate_showcase_snapshot(&excluded_staff.to_string()).is_err());

    let mut excluded_hq = valid_snapshot_json();
    excluded_hq["entries"][7]["pubkey"] = serde_json::json!(DIVINE_HQ_PUBKEY);
    assert!(parse_and_validate_showcase_snapshot(&excluded_hq.to_string()).is_err());

    let mut excluded_hq_upper = valid_snapshot_json();
    excluded_hq_upper["entries"][7]["pubkey"] =
        serde_json::json!(DIVINE_HQ_PUBKEY.to_ascii_uppercase());
    assert!(parse_and_validate_showcase_snapshot(&excluded_hq_upper.to_string()).is_err());
}

#[test]
fn rejects_invalid_pubkey_picture_url_and_top_video_id() {
    let mut malformed_pubkey = valid_snapshot_json();
    malformed_pubkey["entries"][0]["pubkey"] = serde_json::json!("not-hex");
    assert!(parse_and_validate_showcase_snapshot(&malformed_pubkey.to_string()).is_err());

    // 0xff..ff exceeds the secp256k1 field prime and cannot be a valid x-only pubkey.
    let mut non_secp256k1_pubkey = valid_snapshot_json();
    non_secp256k1_pubkey["entries"][0]["pubkey"] =
        serde_json::json!("ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff");
    assert!(parse_and_validate_showcase_snapshot(&non_secp256k1_pubkey.to_string()).is_err());

    let mut js_picture = valid_snapshot_json();
    js_picture["entries"][0]["picture"] = serde_json::json!("javascript:alert(1)");
    assert!(parse_and_validate_showcase_snapshot(&js_picture.to_string()).is_err());

    let mut http_picture = valid_snapshot_json();
    http_picture["entries"][0]["picture"] = serde_json::json!("http://insecure.example/a.png");
    assert!(parse_and_validate_showcase_snapshot(&http_picture.to_string()).is_err());

    let mut empty_picture = valid_snapshot_json();
    empty_picture["entries"][0]["picture"] = serde_json::json!("");
    assert!(parse_and_validate_showcase_snapshot(&empty_picture.to_string()).is_ok());

    let mut bad_video_id = valid_snapshot_json();
    bad_video_id["entries"][0]["top_video"] = serde_json::json!(TopVideoHighlight {
        event_id: "not-hex".into(),
        title: "Clip".into(),
        thumbnail: String::new(),
        media_url: String::new(),
    });
    assert!(parse_and_validate_showcase_snapshot(&bad_video_id.to_string()).is_err());

    let mut bad_thumb = valid_snapshot_json();
    bad_thumb["entries"][0]["top_videos"][0]["thumbnail"] =
        serde_json::json!("javascript:alert(1)");
    assert!(parse_and_validate_showcase_snapshot(&bad_thumb.to_string()).is_err());

    let mut bad_media_url = valid_snapshot_json();
    bad_media_url["entries"][0]["top_videos"][0]["media_url"] =
        serde_json::json!("javascript:alert(1)");
    assert!(parse_and_validate_showcase_snapshot(&bad_media_url.to_string()).is_err());

    let mut dup_video = valid_snapshot_json();
    let first_video = dup_video["entries"][0]["top_videos"][0].clone();
    dup_video["entries"][0]["top_videos"][1] = first_video;
    assert!(parse_and_validate_showcase_snapshot(&dup_video.to_string()).is_err());

    let mut too_many_videos = valid_snapshot_json();
    too_many_videos["entries"][0]["top_videos"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::json!(TopVideoHighlight {
            event_id: "1".repeat(64),
            title: "Sixth video".into(),
            thumbnail: "https://media.divine.video/sixth-thumb".into(),
            media_url: "https://media.divine.video/sixth-media".into(),
        }));
    assert!(parse_and_validate_showcase_snapshot(&too_many_videos.to_string()).is_err());

    let mut missing_top_video = valid_snapshot_json();
    missing_top_video["entries"][0]["top_video"] = serde_json::Value::Null;
    let parsed: Showcase2026Snapshot =
        parse_and_validate_showcase_snapshot(&missing_top_video.to_string())
            .expect("missing top_video should be allowed");
    assert_eq!(parsed.winner().top_video, None);

    let mut out_of_range_score = valid_snapshot_json();
    out_of_range_score["entries"][0]["score"] = serde_json::json!(101.0);
    assert!(parse_and_validate_showcase_snapshot(&out_of_range_score.to_string()).is_err());

    let mut negative_score = valid_snapshot_json();
    negative_score["entries"][0]["score"] = serde_json::json!(-0.1);
    assert!(parse_and_validate_showcase_snapshot(&negative_score.to_string()).is_err());

    let mut nan_score = valid_snapshot_json();
    nan_score["entries"][0]["score"] = serde_json::json!("invalid");
    let raw_nan_score = nan_score.to_string().replace(r#""invalid""#, "NaN");
    assert!(parse_and_validate_showcase_snapshot(&raw_nan_score).is_err());

    let mut negative_loops = valid_snapshot_json();
    negative_loops["entries"][0]["loops"] = serde_json::json!(-1.0);
    assert!(parse_and_validate_showcase_snapshot(&negative_loops.to_string()).is_err());

    let mut final_status = valid_snapshot_json();
    final_status["status"] = serde_json::json!("final");
    final_status["as_of_utc"] = serde_json::json!("2026-12-31T11:00:00Z");
    let parsed_final = parse_and_validate_showcase_snapshot(&final_status.to_string())
        .expect("final status at period_end_utc should be valid");
    assert_eq!(parsed_final.status, ShowcaseStatus::Final);

    let mut bad_status = valid_snapshot_json();
    bad_status["status"] = serde_json::json!("draft");
    assert!(parse_and_validate_showcase_snapshot(&bad_status.to_string()).is_err());

    let mut whitespace_picture = valid_snapshot_json();
    whitespace_picture["entries"][0]["picture"] =
        serde_json::json!(" https://media.divine.video/avatar.png");
    assert!(parse_and_validate_showcase_snapshot(&whitespace_picture.to_string()).is_err());
}

#[test]
fn rejects_uppercase_hex_pubkey_and_top_video_event_id() {
    let mut upper_pubkey = valid_snapshot_json();
    let rank_1_pubkey_upper = upper_pubkey["entries"][0]["pubkey"]
        .as_str()
        .unwrap()
        .to_ascii_uppercase();
    upper_pubkey["entries"][0]["pubkey"] = serde_json::json!(rank_1_pubkey_upper);
    assert!(matches!(
        parse_and_validate_showcase_snapshot(&upper_pubkey.to_string()),
        Err(AppError::Config(_))
    ));

    let mut upper_video_id = valid_snapshot_json();
    let rank_1_video_upper = upper_video_id["entries"][0]["top_video"]["event_id"]
        .as_str()
        .unwrap()
        .to_ascii_uppercase();
    upper_video_id["entries"][0]["top_video"]["event_id"] = serde_json::json!(rank_1_video_upper);
    assert!(matches!(
        parse_and_validate_showcase_snapshot(&upper_video_id.to_string()),
        Err(AppError::Config(_))
    ));
}

#[test]
fn rejects_final_snapshot_with_as_of_before_period_end() {
    let mut premature_final = valid_snapshot_json();
    premature_final["status"] = serde_json::json!("final");
    premature_final["as_of_utc"] = serde_json::json!("2026-12-27T00:00:00Z");
    assert!(matches!(
        parse_and_validate_showcase_snapshot(&premature_final.to_string()),
        Err(AppError::Config(_))
    ));

    let mut one_second_early = valid_snapshot_json();
    one_second_early["status"] = serde_json::json!("final");
    one_second_early["as_of_utc"] = serde_json::json!("2026-12-31T10:59:59Z");
    assert!(matches!(
        parse_and_validate_showcase_snapshot(&one_second_early.to_string()),
        Err(AppError::Config(_))
    ));

    let mut exact_boundary = valid_snapshot_json();
    exact_boundary["status"] = serde_json::json!("final");
    exact_boundary["as_of_utc"] = serde_json::json!("2026-12-31T11:00:00Z");
    assert!(parse_and_validate_showcase_snapshot(&exact_boundary.to_string()).is_ok());
}

#[test]
fn showcase_is_only_public_when_final_and_at_or_after_jan_1_2027_nzdt() {
    let mut preview = embedded_showcase_2026().unwrap();
    preview.status = ShowcaseStatus::Preview;
    let before_midnight_nz = "2026-12-31T10:59:59Z".parse().unwrap();
    let midnight_jan_1_nz = "2026-12-31T11:00:00Z".parse().unwrap();
    let after_midnight_nz = "2026-12-31T11:00:01Z".parse().unwrap();

    assert!(!preview.is_public_at(before_midnight_nz));
    assert!(!preview.is_public_at(midnight_jan_1_nz));
    assert!(!preview.is_public_at(after_midnight_nz));

    let mut final_json = valid_snapshot_json();
    final_json["status"] = serde_json::json!("final");
    final_json["as_of_utc"] = serde_json::json!("2026-12-31T11:00:00Z");
    let final_snapshot = parse_and_validate_showcase_snapshot(&final_json.to_string()).unwrap();

    assert!(!final_snapshot.is_public_at(before_midnight_nz));
    assert!(final_snapshot.is_public_at(midnight_jan_1_nz));
    assert!(final_snapshot.is_public_at(after_midnight_nz));
}

#[test]
fn export_sql_excludes_all_staff_and_divine_hq_pubkeys() {
    let sql = include_str!("../scripts/export-showcase-2026.sql");
    for pubkey in DIVINER_AWARD_EXCLUDED_PUBKEYS {
        assert!(
            sql.contains(pubkey),
            "export-showcase-2026.sql must exclude staff pubkey {pubkey}"
        );
    }
    for pubkey in DIVINER_AWARD_HIDDEN_PUBKEYS {
        assert!(
            sql.contains(pubkey),
            "export-showcase-2026.sql must exclude hidden pubkey {pubkey}"
        );
    }
    assert!(
        sql.contains(DIVINE_HQ_PUBKEY),
        "export-showcase-2026.sql must exclude DIVINE_HQ_PUBKEY"
    );
}

#[test]
fn validates_showcase_creator_reel_mp4_url() {
    let mut missing_url = valid_snapshot_json();
    missing_url["entries"][0]
        .as_object_mut()
        .unwrap()
        .remove("reel_mp4_url");
    let default_snapshot = parse_and_validate_showcase_snapshot(&missing_url.to_string()).unwrap();
    assert_eq!(default_snapshot.winner().reel_mp4_url, "");

    let mut empty_url = valid_snapshot_json();
    empty_url["entries"][0]["reel_mp4_url"] = serde_json::json!("");
    let parsed_empty = parse_and_validate_showcase_snapshot(&empty_url.to_string())
        .expect("empty reel_mp4_url should be allowed");
    assert_eq!(parsed_empty.winner().reel_mp4_url, "");

    let mut valid_url = valid_snapshot_json();
    valid_url["entries"][0]["reel_mp4_url"] =
        serde_json::json!("https://media.divine.video/reels/2026-rank-1.mp4");
    let parsed_valid = parse_and_validate_showcase_snapshot(&valid_url.to_string())
        .expect("https reel_mp4_url should be allowed");
    assert_eq!(
        parsed_valid.winner().reel_mp4_url,
        "https://media.divine.video/reels/2026-rank-1.mp4"
    );

    for bad_url in [
        "javascript:alert(1)",
        "http://media.divine.video/reels/2026-rank-1.mp4",
        " https://media.divine.video/reels/2026-rank-1.mp4",
        "https://media.divine.video/reels/2026 rank 1.mp4",
        "https://user:pass@media.divine.video/reels/2026-rank-1.mp4",
    ] {
        let mut invalid = valid_snapshot_json();
        invalid["entries"][0]["reel_mp4_url"] = serde_json::json!(bad_url);
        assert!(
            matches!(
                parse_and_validate_showcase_snapshot(&invalid.to_string()),
                Err(AppError::Config(_))
            ),
            "expected reel_mp4_url {bad_url:?} to be rejected"
        );
    }
}

#[test]
fn published_reel_files_match_all_ten_final_ranks() {
    let snapshot = embedded_showcase_2026().unwrap();
    for entry in snapshot.entries {
        let stem = format!("diviner-2026-{}", entry.rank);
        assert_eq!(
            entry.reel_mp4_url,
            format!("https://badges.divine.video/films/{stem}.mp4")
        );
        for ext in ["mp4", "jpg"] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("public/films")
                .join(format!("{stem}.{ext}"));
            let size = std::fs::metadata(path).unwrap().len();
            assert!(size > 0 && size < 25 * 1024 * 1024);
        }
    }
}
