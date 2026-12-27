use divine_badges::nostr::{
    build_badge_award_tags, build_multi_badge_award_event, build_multi_badge_award_tags,
    SignedNostrEvent,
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
