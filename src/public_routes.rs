#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicAppAsset {
    BootJs,
    AuthProfileJs,
    AuthReturnToJs,
    AuthSessionJs,
    MediaBlossomJs,
    NostrBadgesJs,
    NostrConstantsJs,
    NostrIdentityJs,
    NostrProfileMetadataJs,
    NostrPublishJs,
    NostrRelayJs,
    ViewsCommonJs,
    ViewsBadgeJs,
    ViewsEditBadgeJs,
    ViewsLandingJs,
    ViewsMarkdownJs,
    ViewsMeJs,
    ViewsMeEmptyStateJs,
    ViewsNewJs,
    ViewsNewTextFieldsJs,
    ViewsProfileJs,
    ViewsReelJs,
    ViewsRelaysJs,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicRouteMatch {
    LandingPage,
    Health,
    RobotsTxt,
    Avatar,
    MePage,
    NewPage,
    ProfilePage,
    BadgePage,
    BadgeEditPage,
    RelaysPage,
    AuthCallbackPage,
    IssuerPubkey,
    Showcase2026,
    Showcase2026Preview,
    Showcase2026ReelPage(u8),
    AwardReelPage,
    AwardReelApi,
    BadgeArtworkYear2026,
    BadgeArtworkTop10_2026,
    PreviewBadgeArtworkYear2026,
    PreviewBadgeArtworkTop10_2026,
    AwardWinnersApi,
    AppAsset(PublicAppAsset),
    NotFound,
}

fn parse_award_slug_and_period(rest: &str) -> Option<(&str, &str)> {
    let (slug, period_key) = rest.split_once('/')?;
    if !matches!(
        slug,
        "diviner_of_the_day" | "diviner_of_the_week" | "diviner_of_the_month"
    ) {
        return None;
    }
    if period_key.is_empty()
        || period_key.contains('/')
        || period_key.contains("..")
        || !period_key
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return None;
    }
    Some((slug, period_key))
}

pub fn parse_award_reel_path(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("/reel/")?;
    parse_award_slug_and_period(rest)
}

pub fn parse_award_reel_api_path(path: &str) -> Option<(&str, &str)> {
    let rest = path.strip_prefix("/api/reels/")?;
    parse_award_slug_and_period(rest)
}

pub fn parse_admin_award_reel_mp4_path(path: &str) -> Option<(&str, &str)> {
    let rest = path
        .strip_prefix("/admin/awards/")?
        .strip_suffix("/reel-mp4")?;
    parse_award_slug_and_period(rest)
}

fn parse_showcase_2026_reel_rank(path: &str) -> Option<u8> {
    let rest = path.strip_prefix("/reel/2026/")?;
    if rest.is_empty() || rest.starts_with('0') || !rest.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let rank: u8 = rest.parse().ok()?;
    (1..=10).contains(&rank).then_some(rank)
}

pub fn classify_public_route(path: &str) -> PublicRouteMatch {
    if let Some(rank) = parse_showcase_2026_reel_rank(path) {
        return PublicRouteMatch::Showcase2026ReelPage(rank);
    }
    if parse_award_reel_path(path).is_some() {
        return PublicRouteMatch::AwardReelPage;
    }
    if parse_award_reel_api_path(path).is_some() {
        return PublicRouteMatch::AwardReelApi;
    }
    if path.starts_with("/p/") && path.len() > 3 {
        return PublicRouteMatch::ProfilePage;
    }
    if path.starts_with("/b/") && path.ends_with("/edit") && path.len() > "/b//edit".len() {
        return PublicRouteMatch::BadgeEditPage;
    }
    if path.starts_with("/b/") && path.len() > 3 {
        return PublicRouteMatch::BadgePage;
    }
    match path {
        "/" => PublicRouteMatch::LandingPage,
        "/healthz" => PublicRouteMatch::Health,
        "/robots.txt" => PublicRouteMatch::RobotsTxt,
        "/avatar.png" => PublicRouteMatch::Avatar,
        "/me" => PublicRouteMatch::MePage,
        "/new" => PublicRouteMatch::NewPage,
        "/relays" => PublicRouteMatch::RelaysPage,
        "/auth/callback" => PublicRouteMatch::AuthCallbackPage,
        "/pubkey" => PublicRouteMatch::IssuerPubkey,
        "/2026" => PublicRouteMatch::Showcase2026,
        "/2026-preview" => PublicRouteMatch::Showcase2026Preview,
        "/badges/diviner-of-the-year-2026.png" => PublicRouteMatch::BadgeArtworkYear2026,
        "/badges/top-10-diviner-2026.png" => PublicRouteMatch::BadgeArtworkTop10_2026,
        "/badges/preview/diviner-of-the-year-2026.png" => {
            PublicRouteMatch::PreviewBadgeArtworkYear2026
        }
        "/badges/preview/top-10-diviner-2026.png" => {
            PublicRouteMatch::PreviewBadgeArtworkTop10_2026
        }
        "/api/awards/diviner_of_the_day/winners"
        | "/api/awards/diviner_of_the_week/winners"
        | "/api/awards/diviner_of_the_month/winners" => PublicRouteMatch::AwardWinnersApi,
        "/app/boot.js" => PublicRouteMatch::AppAsset(PublicAppAsset::BootJs),
        "/app/auth/profile.js" => PublicRouteMatch::AppAsset(PublicAppAsset::AuthProfileJs),
        "/app/auth/return_to.js" => PublicRouteMatch::AppAsset(PublicAppAsset::AuthReturnToJs),
        "/app/auth/session.js" => PublicRouteMatch::AppAsset(PublicAppAsset::AuthSessionJs),
        "/app/media/blossom.js" => PublicRouteMatch::AppAsset(PublicAppAsset::MediaBlossomJs),
        "/app/nostr/badges.js" => PublicRouteMatch::AppAsset(PublicAppAsset::NostrBadgesJs),
        "/app/nostr/constants.js" => PublicRouteMatch::AppAsset(PublicAppAsset::NostrConstantsJs),
        "/app/nostr/identity.js" => PublicRouteMatch::AppAsset(PublicAppAsset::NostrIdentityJs),
        "/app/nostr/profile_metadata.js" => {
            PublicRouteMatch::AppAsset(PublicAppAsset::NostrProfileMetadataJs)
        }
        "/app/nostr/publish.js" => PublicRouteMatch::AppAsset(PublicAppAsset::NostrPublishJs),
        "/app/nostr/relay.js" => PublicRouteMatch::AppAsset(PublicAppAsset::NostrRelayJs),
        "/app/views/badge.js" => PublicRouteMatch::AppAsset(PublicAppAsset::ViewsBadgeJs),
        "/app/views/common.js" => PublicRouteMatch::AppAsset(PublicAppAsset::ViewsCommonJs),
        "/app/views/edit_badge.js" => PublicRouteMatch::AppAsset(PublicAppAsset::ViewsEditBadgeJs),
        "/app/views/landing.js" => PublicRouteMatch::AppAsset(PublicAppAsset::ViewsLandingJs),
        "/app/views/markdown.js" => PublicRouteMatch::AppAsset(PublicAppAsset::ViewsMarkdownJs),
        "/app/views/me.js" => PublicRouteMatch::AppAsset(PublicAppAsset::ViewsMeJs),
        "/app/views/me_empty_state.js" => {
            PublicRouteMatch::AppAsset(PublicAppAsset::ViewsMeEmptyStateJs)
        }
        "/app/views/new.js" => PublicRouteMatch::AppAsset(PublicAppAsset::ViewsNewJs),
        "/app/views/new_text_fields.js" => {
            PublicRouteMatch::AppAsset(PublicAppAsset::ViewsNewTextFieldsJs)
        }
        "/app/views/profile.js" => PublicRouteMatch::AppAsset(PublicAppAsset::ViewsProfileJs),
        "/app/views/reel.js" => PublicRouteMatch::AppAsset(PublicAppAsset::ViewsReelJs),
        "/app/views/relays.js" => PublicRouteMatch::AppAsset(PublicAppAsset::ViewsRelaysJs),
        _ => PublicRouteMatch::NotFound,
    }
}
