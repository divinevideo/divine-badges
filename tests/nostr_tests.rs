use divine_badges::awards::award_for_period_kind;
use divine_badges::nostr::{
    build_badge_award_tags, build_badge_definition_event_with_series,
    build_multi_badge_award_event, build_multi_badge_award_tags, SignedNostrEvent,
};

#[test]
fn badge_award_tags_include_awardee_and_period_key() {
    let tags = build_badge_award_tags(
        "30009:issuerpubkey:diviner-of-the-day",
        "winnerpubkey",
        "2026-04-12",
    );

    assert!(tags.iter().any(|tag| {
        tag == &vec![
            String::from("a"),
            String::from("30009:issuerpubkey:diviner-of-the-day"),
        ]
    }));
    assert!(tags
        .iter()
        .any(|tag| tag == &vec![String::from("p"), String::from("winnerpubkey")]));
    assert!(tags
        .iter()
        .any(|tag| tag == &vec![String::from("period"), String::from("2026-04-12")]));
}

#[test]
fn signed_nostr_event_round_trips_through_persisted_json() {
    let event = SignedNostrEvent {
        id: "a".repeat(64),
        pubkey: "b".repeat(64),
        created_at: 1_787_356_800,
        kind: 8,
        content: String::new(),
        tags: vec![vec!["p".into(), "c".repeat(64)]],
        sig: "d".repeat(128),
    };

    let json = serde_json::to_string(&event).unwrap();
    let decoded: SignedNostrEvent = serde_json::from_str(&json).unwrap();

    assert_eq!(decoded, event);
}

#[test]
fn multi_badge_award_event_preserves_order_and_deduplicates_pubkeys() {
    let event = build_multi_badge_award_event(
        "30009:issuer:top-10-diviner-2026",
        &["pk1", "pk2", "pk1", "pk3"],
        "2026",
    )
    .unwrap();

    assert_eq!(event.kind, 8);
    assert_eq!(event.content, "");
    assert_eq!(
        event.tags,
        vec![
            vec![
                String::from("a"),
                String::from("30009:issuer:top-10-diviner-2026"),
            ],
            vec![String::from("p"), String::from("pk1")],
            vec![String::from("p"), String::from("pk2")],
            vec![String::from("p"), String::from("pk3")],
            vec![String::from("period"), String::from("2026")],
        ]
    );
}

#[test]
fn multi_badge_award_event_rejects_empty_recipients() {
    assert!(
        build_multi_badge_award_event("30009:issuer:top-10-diviner-2026", &[], "2026").is_err()
    );
    assert!(
        build_multi_badge_award_tags("30009:issuer:top-10-diviner-2026", &["", "   "], "2026")
            .is_err()
    );
}

#[test]
fn badge_definition_with_series_appends_kind_30005_series_tag() {
    let award = award_for_period_kind("week").expect("week award");
    let curator = "a".repeat(64);
    let event = build_badge_definition_event_with_series(
        &award,
        "https://divine.video/og.png",
        "https://divine.video/og.png",
        Some((&curator, "wss://relay.divine.video")),
    );

    assert_eq!(event.kind, 30009);
    assert!(event.tags.iter().any(|tag| {
        tag == &vec![
            String::from("a"),
            format!("30005:{curator}:diviner-of-the-week"),
            String::from("wss://relay.divine.video"),
            String::from("series"),
        ]
    }));

    let without_valid = build_badge_definition_event_with_series(
        &award,
        "https://divine.video/og.png",
        "https://divine.video/og.png",
        Some(("not-a-pubkey", "wss://relay.divine.video")),
    );
    assert!(!without_valid
        .tags
        .iter()
        .any(|tag| tag.first().map(String::as_str) == Some("a")));
}
