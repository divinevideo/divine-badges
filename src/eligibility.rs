use chrono::{DateTime, Duration, Utc};

// Divine personnel accounts; Diviner awards should go to community creators, not the team.
pub const DIVINER_AWARD_EXCLUDED_PUBKEYS: [&str; 10] = [
    "d95aa8fc0eff8e488952495b8064991d27fb96ed8652f12cdedc5a4e8b5ae540",
    "9cfa7d570af5dde1d79b476ac2c8b543b1970065d5488f4d86faf3c34c167e31",
    "fc7031a810ce4b02b6195a7e477cfe3d08c0386038bd45b4431f82d9b3f5ffb0",
    "0edc2f474484769bc9bf6d471d180e4e280b0bcd719b6da791001beb730cff1b",
    "a7e9d5d90b17fad6e4526ce58f0af997b8c14826ecbdbc2c3955e6e258f4000c",
    "ae35ec87e49f3ca2c92a0bbb40c507ae4a6a8e01de29eb9518bc941ed285f943",
    "42f065722892770a07a894cd9c0a3956709785d50c553796e1f70ba6bd3e239f",
    "d8448393e3b69c7ab5511ca3b53b672e587d6f93d6d03553cbf228313f1c30a0",
    "89ef92b9ebe6dc1e4ea398f6477f227e95429627b0a33dc89b640e137b256be5",
    "295dbec79ee785496f703c9648f246665d46839c1d5f582c0342b4583da5ccb4",
];

// Accounts omitted from public Diviner winner displays and future award eligibility.
pub const DIVINER_AWARD_HIDDEN_PUBKEYS: [&str; 1] =
    ["3d8a667b6defd4906700a55f64fb26b004f8681fde6d8f2f7501903bac0d4a58"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CreatorAccountMigration {
    pub old_pubkey: &'static str,
    pub new_pubkey: &'static str,
    pub display_name: &'static str,
    pub nip05: &'static str,
    pub picture: &'static str,
}

/// Historical award winners who deleted their original account and returned on a
/// new Nostr keypair, so public winner displays credit their active account and
/// merge their historical win counts.
pub const CREATOR_ACCOUNT_MIGRATIONS: [CreatorAccountMigration; 1] = [CreatorAccountMigration {
    old_pubkey: "5d0a22dac50cd8e682f232351580b3be5365dee2205b22ce5a0f20e4c7f4d9a5",
    new_pubkey: "03c49dd3d68fdd15fc0bc7dff669d652af313408bfd6dde10daf27b02f54eb50",
    display_name: "𝖎𝖒𝖗𝖉𝖆𝖛𝖎𝖎𝖘 💀",
    nip05: "_@imrdaviis.divine.video",
    picture:
        "https://media.divine.video/50b1af8fcfd1a96c5dc84321e1c986ecaaa04802626049202a3fd1fb25704280",
}];

pub fn migrated_creator_account(pubkey: &str) -> Option<&'static CreatorAccountMigration> {
    let trimmed = pubkey.trim();
    CREATOR_ACCOUNT_MIGRATIONS
        .iter()
        .find(|migration| migration.old_pubkey.eq_ignore_ascii_case(trimmed))
}

pub fn is_candidate_active_for_period(
    latest_eligible_publication_at: DateTime<Utc>,
    period_end: DateTime<Utc>,
) -> bool {
    let Some(active_since) = period_end.checked_sub_signed(Duration::days(30)) else {
        return false;
    };

    latest_eligible_publication_at >= active_since && latest_eligible_publication_at < period_end
}

pub fn is_diviner_award_hidden_creator(pubkey: &str) -> bool {
    let trimmed = pubkey.trim();
    DIVINER_AWARD_HIDDEN_PUBKEYS
        .iter()
        .any(|hidden| hidden.eq_ignore_ascii_case(trimmed))
}

pub fn is_diviner_award_excluded_creator(pubkey: &str) -> bool {
    let trimmed = pubkey.trim();
    DIVINER_AWARD_EXCLUDED_PUBKEYS
        .iter()
        .any(|excluded| excluded.eq_ignore_ascii_case(trimmed))
        || is_diviner_award_hidden_creator(trimmed)
}
