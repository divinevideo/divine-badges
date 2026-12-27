use divine_badges::config::{
    creator_link_for_base, series_playlist_url_for_base, validate_base_url,
};
use url::Url;

const PUBKEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const NPUB_LINK: &str =
    "https://divine.video/npub1qy352euf40x77qfrg4ncn27dauqjx3t83x4ummcpydzk0zdtehhstefp92";

#[test]
fn config_requires_non_empty_api_base_url() {
    let result = validate_base_url("");
    assert!(result.is_err());
}

#[test]
fn divine_nip05_uses_divine_subdomain_link() {
    let url = creator_link_for_base("https://divine.video", Some("rabble@divine.video"), PUBKEY);

    assert_eq!(url, "https://rabble.divine.video");
}

#[test]
fn missing_nip05_falls_back_to_npub_link() {
    let url = creator_link_for_base("https://divine.video", None, PUBKEY);

    assert_eq!(url, NPUB_LINK);
}

#[test]
fn unsafe_divine_nip05_local_parts_fall_back_to_the_full_npub_link() {
    let hostile_or_invalid = [
        "evil.example#@divine.video",
        "evil.example/path@divine.video",
        "-leading@divine.video",
        "trailing-@divine.video",
        "has space@divine.video",
        "evil@divine.video@attacker.example",
        "åda@divine.video",
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa@divine.video",
    ];

    for nip05 in hostile_or_invalid {
        let link = creator_link_for_base("https://divine.video", Some(nip05), PUBKEY);
        assert_eq!(link, NPUB_LINK, "unsafe NIP-05 was accepted: {nip05}");
    }
}

#[test]
fn accepted_divine_nip05_links_have_the_exact_validated_divine_host() {
    let link = creator_link_for_base("https://divine.video", Some("Ada-2@DIVINE.VIDEO"), PUBKEY);
    let parsed = Url::parse(&link).unwrap();

    assert_eq!(link, "https://ada-2.divine.video");
    assert_eq!(parsed.host_str(), Some("ada-2.divine.video"));
    assert_eq!(parsed.scheme(), "https");
    assert_eq!(parsed.path(), "/");
    assert_eq!(parsed.query(), None);
    assert_eq!(parsed.fragment(), None);
}

mod quest_config {
    use divine_badges::config::QuestConfig;

    #[test]
    fn quests_disabled_by_default() {
        let config = QuestConfig::parse(None, None).unwrap();
        assert!(!config.enabled);
        assert_eq!(config.holdout_percent, 10);
        for value in ["false", "", "yes", "TRUE "] {
            assert!(
                !QuestConfig::parse(Some(value), None).unwrap().enabled,
                "{value:?}"
            );
        }
        assert!(QuestConfig::parse(Some("true"), None).unwrap().enabled);
    }

    #[test]
    fn disabled_quests_ignore_invalid_holdout_settings() {
        let config = QuestConfig::parse(Some("false"), Some("invalid")).unwrap();
        assert!(!config.enabled);
    }

    #[test]
    fn holdout_percent_parses_and_rejects_over_100() {
        assert_eq!(
            QuestConfig::parse(Some("true"), Some("25"))
                .unwrap()
                .holdout_percent,
            25
        );
        assert_eq!(
            QuestConfig::parse(Some("true"), Some("0"))
                .unwrap()
                .holdout_percent,
            0
        );
        assert_eq!(
            QuestConfig::parse(Some("true"), Some("100"))
                .unwrap()
                .holdout_percent,
            100
        );
        assert!(QuestConfig::parse(Some("true"), Some("101")).is_err());
        assert!(QuestConfig::parse(Some("true"), Some("ten")).is_err());
        assert!(QuestConfig::parse(Some("true"), Some("-1")).is_err());
    }
}

mod quest_routes {
    use divine_badges::quests::routes::{classify_quest_route, error_body, QuestRoute};

    #[test]
    fn quest_paths_route_by_method() {
        let cases = [
            (
                "/v1/quests/thirty-days/progress",
                "GET",
                Some(QuestRoute::Progress),
            ),
            (
                "/v1/quests/thirty-days/reports",
                "POST",
                Some(QuestRoute::Reports),
            ),
            (
                "/v1/quests/thirty-days/featuring",
                "PUT",
                Some(QuestRoute::Featuring),
            ),
            (
                "/v1/quests/thirty-days/progress",
                "POST",
                Some(QuestRoute::MethodNotAllowed),
            ),
            (
                "/v1/quests/thirty-days/reports",
                "GET",
                Some(QuestRoute::MethodNotAllowed),
            ),
            (
                "/v1/quests/thirty-days/featuring",
                "DELETE",
                Some(QuestRoute::MethodNotAllowed),
            ),
            (
                "/v1/quests/thirty-days/referral",
                "POST",
                Some(QuestRoute::NotFound),
            ),
            (
                "/v1/quests/thirty-days/progress/extra",
                "GET",
                Some(QuestRoute::NotFound),
            ),
            ("/v1/quests/other", "GET", Some(QuestRoute::NotFound)),
            ("/v1/quests", "GET", Some(QuestRoute::NotFound)),
            ("/healthz", "GET", None),
            ("/v1/questsx", "GET", None),
        ];
        for (path, method, expected) in cases {
            assert_eq!(
                classify_quest_route(path, method),
                expected,
                "{method} {path}"
            );
        }
    }

    #[test]
    fn error_body_matches_the_contract_shape() {
        assert_eq!(
            error_body("quest_locked", "Day 12 unlocks tomorrow"),
            serde_json::json!({"error": {"code": "quest_locked", "message": "Day 12 unlocks tomorrow"}})
        );
    }
}

#[test]
fn divine_subdomain_nip05_uses_divine_subdomain_link() {
    let url = creator_link_for_base(
        "https://divine.video",
        Some("_@ImprovisingNate.DIVINE.VIDEO"),
        PUBKEY,
    );

    assert_eq!(url, "https://improvisingnate.divine.video");
}

#[test]
fn unsafe_subdomain_nip05_values_fall_back_to_npub_link() {
    let hostile_or_invalid = [
        "_@a.b.divine.video",
        "_@-bad.divine.video",
        "_@bad-.divine.video",
        "_@divine.video",
        "bob@alice.divine.video",
        "_@evil.example",
        "_@has space.divine.video",
        "_@evil.divine.video/path",
    ];

    for nip05 in hostile_or_invalid {
        let link = creator_link_for_base("https://divine.video", Some(nip05), PUBKEY);
        assert_eq!(
            link, NPUB_LINK,
            "unsafe subdomain NIP-05 was accepted: {nip05}"
        );
    }
}

#[test]
fn series_playlist_url_builds_native_divine_list_link_for_valid_curator() {
    let url = series_playlist_url_for_base(
        "https://divine.video/",
        Some(&PUBKEY.to_ascii_uppercase()),
        "diviner-of-the-week",
    );

    assert_eq!(
        url.as_deref(),
        Some(format!("https://divine.video/list/{PUBKEY}/diviner-of-the-week").as_str())
    );
}

#[test]
fn series_playlist_url_rejects_missing_or_invalid_curator_or_d_tag() {
    assert_eq!(
        series_playlist_url_for_base("https://divine.video", None, "diviner-of-the-day"),
        None
    );
    assert_eq!(
        series_playlist_url_for_base(
            "https://divine.video",
            Some("not-hex"),
            "diviner-of-the-day"
        ),
        None
    );
    assert_eq!(
        series_playlist_url_for_base("https://divine.video", Some(PUBKEY), "../evil"),
        None
    );
}
