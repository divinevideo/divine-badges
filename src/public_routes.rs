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
    BadgeArtworkYear2026,
    BadgeArtworkTop10_2026,
    PreviewBadgeArtworkYear2026,
    PreviewBadgeArtworkTop10_2026,
    AwardWinnersApi,
    AppAsset(PublicAppAsset),
    NotFound,
}

pub fn classify_public_route(path: &str) -> PublicRouteMatch {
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
        "/app/views/relays.js" => PublicRouteMatch::AppAsset(PublicAppAsset::ViewsRelaysJs),
        _ => PublicRouteMatch::NotFound,
    }
}
