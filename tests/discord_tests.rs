use divine_badges::discord::{
    build_announcement_message, build_showcase_2026_discord_message, build_webhook_payload,
};
use divine_badges::showcase_2026::embedded_showcase_2026;

#[test]
fn announcement_message_explains_the_persisted_engagement_receipt() {
    let text = build_announcement_message(
        "Diviner of the Day",
        "Ada",
        42,
        9,
        7,
        318,
        "https://divine.video/ada",
    )
    .unwrap();

    assert_eq!(
        text,
        "Diviner of the Day: Ada — 42 positive reactors, 9 commenters, 7 reposts, and 318 unique viewers.\nhttps://divine.video/ada"
    );
    assert!(!text.contains("won with"));
    assert!(!text.contains("loops"));
}

#[test]
fn announcement_message_removes_injected_lines_and_urls_without_breaking_unicode_names() {
    let text = build_announcement_message(
        "Diviner of the Day",
        "  Åda\nhttps://evil.example/profile\t東京\u{0007}  ",
        42,
        9,
        7,
        318,
        "https://divine.video/ada",
    )
    .unwrap();

    assert_eq!(
        text,
        "Diviner of the Day: Åda 東京 — 42 positive reactors, 9 commenters, 7 reposts, and 318 unique viewers.\nhttps://divine.video/ada"
    );
    assert_eq!(text.lines().count(), 2);
    assert_eq!(text.matches("https://").count(), 1);
    assert!(!text.contains("evil.example"));
}

#[test]
fn announcement_message_uses_a_safe_fallback_when_the_name_sanitizes_empty() {
    let text = build_announcement_message(
        "Diviner of the Day",
        "\nhttps://evil.example\u{0000}",
        1,
        1,
        1,
        1,
        "https://divine.video/ada",
    )
    .unwrap();

    assert!(text.starts_with("Diviner of the Day: Divine creator —"));
    assert!(!text.contains("evil.example"));
}

#[test]
fn webhook_payload_disables_all_discord_mentions() {
    let payload: serde_json::Value =
        serde_json::from_str(&build_webhook_payload("hello @everyone <@123>")).unwrap();

    assert_eq!(payload["content"], "hello @everyone <@123>");
    assert_eq!(payload["allowed_mentions"]["parse"], serde_json::json!([]));
}

#[test]
fn announcement_message_pluralizes_each_engagement_signal_independently() {
    let fixtures = [
        (
            (1, 2, 3, 4),
            "1 positive reactor, 2 commenters, 3 reposts, and 4 unique viewers",
        ),
        (
            (2, 1, 3, 4),
            "2 positive reactors, 1 commenter, 3 reposts, and 4 unique viewers",
        ),
        (
            (2, 3, 1, 4),
            "2 positive reactors, 3 commenters, 1 repost, and 4 unique viewers",
        ),
        (
            (2, 3, 4, 1),
            "2 positive reactors, 3 commenters, 4 reposts, and 1 unique viewer",
        ),
    ];

    for ((reactors, commenters, reposts, viewers), expected_receipt) in fixtures {
        let text = build_announcement_message(
            "Diviner of the Day",
            "Ada",
            reactors,
            commenters,
            reposts,
            viewers,
            "https://divine.video/ada",
        )
        .unwrap();

        assert_eq!(
            text,
            format!("Diviner of the Day: Ada — {expected_receipt}.\nhttps://divine.video/ada")
        );
    }
}

#[test]
fn announcement_bounds_oversized_ascii_name_around_the_complete_receipt_and_link() {
    let link =
        "https://divine.video/npub1qy352euf40x77qfrg4ncn27dauqjx3t83x4ummcpydzk0zdtehhstefp92";
    let text = build_announcement_message(
        "Diviner of the Day",
        &"A".repeat(10_000),
        u64::MAX,
        u64::MAX,
        u64::MAX,
        u64::MAX,
        link,
    )
    .unwrap();

    assert!(text.encode_utf16().count() <= 2_000);
    assert_eq!(text.lines().last(), Some(link));
    assert_eq!(text.matches(&u64::MAX.to_string()).count(), 4);
    assert!(text.contains("… — 18446744073709551615 positive reactors"));
}

#[test]
fn announcement_bounds_multibyte_name_without_splitting_a_unicode_scalar() {
    let link =
        "https://divine.video/npub1qy352euf40x77qfrg4ncn27dauqjx3t83x4ummcpydzk0zdtehhstefp92";
    let text = build_announcement_message(
        "Diviner of the Day",
        &"Å🚀東".repeat(3_000),
        42,
        9,
        7,
        318,
        link,
    )
    .unwrap();

    assert!(text.encode_utf16().count() <= 2_000);
    assert_eq!(text.lines().last(), Some(link));
    assert!(text.contains("Å🚀東"));
    assert!(text.contains('…'));
}

#[test]
fn showcase_2026_discord_message_names_winner_lists_top_10_and_links_showcase() {
    let snapshot = embedded_showcase_2026().expect("embedded snapshot");
    let showcase_url = "https://badges.divine.video/2026";
    let text = build_showcase_2026_discord_message(&snapshot, showcase_url).unwrap();

    assert!(text.contains("Diviner of the Year 2026"), "{text}");
    assert!(
        text.contains(&snapshot.winner().best_display_name()),
        "{text}"
    );
    for rank in 1..=10 {
        let marker = format!("{rank}. ");
        assert!(text.contains(&marker), "missing {marker} in:\n{text}");
    }
    assert!(text.contains(showcase_url), "{text}");
    assert!(text.encode_utf16().count() <= 2_000);
}

#[test]
fn showcase_2026_discord_message_sanitizes_links_and_bounds_long_unicode_names() {
    let mut snapshot = embedded_showcase_2026().expect("embedded snapshot");
    let long_hostile_name = format!("{} https://evil.example\n\u{0007}", "🚀".repeat(300));
    for entry in &mut snapshot.entries {
        entry.display_name = long_hostile_name.clone();
        entry.name = String::new();
    }

    let showcase_url = "https://badges.divine.video/2026";
    let text = build_showcase_2026_discord_message(&snapshot, showcase_url).unwrap();

    assert!(!text.contains("evil.example"), "{text}");
    assert!(!text.contains('\u{0007}'), "{text}");
    assert!(text.contains(showcase_url), "{text}");
    assert!(text.encode_utf16().count() <= 2_000);
    for rank in 1..=10 {
        let marker = format!("{rank}. ");
        assert!(text.contains(&marker), "missing {marker} in:\n{text}");
    }
}
