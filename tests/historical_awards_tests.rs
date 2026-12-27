use std::collections::HashSet;

use divine_badges::eligibility::is_diviner_award_excluded_creator;
use divine_badges::historical_awards::{
    embedded_historical_awards, historical_runs_for_slug, merge_completed_runs,
    HistoricalAwardEntry,
};
use divine_badges::models::AwardRun;
use divine_badges::period::period_bounds_for_key;
use divine_badges::showcase_2026::DIVINE_HQ_PUBKEY;
use url::Url;

fn validate_entries(slug: &str, entries: &[HistoricalAwardEntry], min_key: &str, max_key: &str) {
    assert!(!entries.is_empty(), "{slug} archive must not be empty");
    let mut seen = HashSet::new();
    for window in entries.windows(2) {
        assert!(
            window[0].period_key > window[1].period_key,
            "{slug} entries must be strictly descending: {} vs {}",
            window[0].period_key,
            window[1].period_key
        );
    }
    for entry in entries {
        assert!(
            seen.insert(entry.period_key.as_str()),
            "duplicate period_key {} in {slug}",
            entry.period_key
        );
        assert!(
            entry.period_key.as_str() >= min_key && entry.period_key.as_str() <= max_key,
            "{slug} period_key {} out of expected backfill bounds {min_key}..={max_key}",
            entry.period_key
        );
        assert!(
            period_bounds_for_key(slug, &entry.period_key).is_some(),
            "{slug} period_key {} must parse cleanly",
            entry.period_key
        );
        assert_eq!(entry.winner_pubkey.len(), 64);
        assert!(entry
            .winner_pubkey
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
        assert!(
            !is_diviner_award_excluded_creator(&entry.winner_pubkey),
            "excluded/hidden pubkey {} must not appear in {slug} archive",
            entry.winner_pubkey
        );
        assert!(
            !entry.winner_pubkey.eq_ignore_ascii_case(DIVINE_HQ_PUBKEY),
            "Divine HQ pubkey must not appear in {slug} archive"
        );
        if let Some(pic) = entry.winner_picture.as_deref() {
            let parsed = Url::parse(pic).expect("picture must be a valid URL");
            assert_eq!(parsed.scheme(), "https");
            assert!(parsed.host_str().is_some());
            assert!(parsed.username().is_empty());
            assert!(parsed.password().is_none());
        }
    }
}

#[test]
fn embedded_historical_awards_cover_launch_to_pre_badge_cutoff_and_are_valid() {
    let archive = embedded_historical_awards().expect("embedded historical archive should parse");

    validate_entries(
        "diviner_of_the_day",
        &archive.diviner_of_the_day,
        "2025-11-13",
        "2026-04-11",
    );
    validate_entries(
        "diviner_of_the_week",
        &archive.diviner_of_the_week,
        "2025-W46",
        "2026-W14",
    );
    validate_entries(
        "diviner_of_the_month",
        &archive.diviner_of_the_month,
        "2025-11",
        "2026-03",
    );

    assert_eq!(
        archive.diviner_of_the_day.last().unwrap().period_key,
        "2025-11-13"
    );
    assert_eq!(
        archive.diviner_of_the_week.last().unwrap().period_key,
        "2025-W46"
    );
    assert_eq!(
        archive.diviner_of_the_month.last().unwrap().period_key,
        "2025-11"
    );
    assert_eq!(archive.diviner_of_the_month.len(), 5);
}

#[test]
fn merge_completed_runs_prefers_d1_over_historical_and_orders_descending() {
    let mut d1_april = AwardRun::completed("diviner_of_the_month", "2026-04", "monthly", "evt-apr");
    d1_april.winner_display_name = Some("live-april".into());

    let mut d1_march = AwardRun::completed("diviner_of_the_month", "2026-03", "monthly", "evt-mar");
    d1_march.winner_display_name = Some("d1-override-march".into());

    let historical = historical_runs_for_slug("diviner_of_the_month");
    let merged = merge_completed_runs(vec![d1_april, d1_march], historical, 100);

    let keys: Vec<&str> = merged.iter().map(|r| r.period_key.as_str()).collect();
    assert_eq!(
        keys,
        vec!["2026-04", "2026-03", "2026-02", "2026-01", "2025-12", "2025-11"]
    );
    assert_eq!(
        merged[1].winner_display_name.as_deref(),
        Some("d1-override-march"),
        "D1 row must win over historical archive for the same period_key"
    );
}
