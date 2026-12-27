#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AwardDefinition {
    pub slug: &'static str,
    pub d_tag: &'static str,
    pub badge_name: &'static str,
    pub description: &'static str,
}

pub const YEAR_2026_BADGE_IMAGE_URL: &str =
    "https://badges.divine.video/badges/diviner-of-the-year-2026.png";
pub const TOP_10_2026_BADGE_IMAGE_URL: &str =
    "https://badges.divine.video/badges/top-10-diviner-2026.png";

pub const DIVINER_OF_THE_YEAR_2026_AWARD: AwardDefinition = AwardDefinition {
    slug: "diviner_of_the_year_2026",
    d_tag: "diviner-of-the-year-2026",
    badge_name: "Diviner of the Year 2026",
    description: "Awarded to the #1 active Divine creator of 2026.",
};

pub const TOP_10_DIVINER_2026_AWARD: AwardDefinition = AwardDefinition {
    slug: "top_10_diviner_2026",
    d_tag: "top-10-diviner-2026",
    badge_name: "Top 10 Diviner 2026",
    description: "Awarded to the Top 10 active Divine creators of 2026.",
};

/// Returns the fixed 2026 year-end showcase badge definitions, kept separate
/// from the recurring Day/Week/Month catalog.
pub fn showcase_2026_awards() -> [AwardDefinition; 2] {
    [DIVINER_OF_THE_YEAR_2026_AWARD, TOP_10_DIVINER_2026_AWARD]
}

pub fn award_catalog() -> Vec<AwardDefinition> {
    vec![
        AwardDefinition {
            slug: "diviner_of_the_day",
            d_tag: "diviner-of-the-day",
            badge_name: "Diviner of the Day",
            description: "Awarded to the top Divine creator of the day across all videos.",
        },
        AwardDefinition {
            slug: "diviner_of_the_week",
            d_tag: "diviner-of-the-week",
            badge_name: "Diviner of the Week",
            description: "Awarded to the top Divine creator of the week across all videos.",
        },
        AwardDefinition {
            slug: "diviner_of_the_month",
            d_tag: "diviner-of-the-month",
            badge_name: "Diviner of the Month",
            description: "Awarded to the top Divine creator of the month across all videos.",
        },
    ]
}

pub fn award_for_period_kind(kind: &str) -> Option<AwardDefinition> {
    match kind {
        "day" => award_catalog()
            .into_iter()
            .find(|award| award.slug == "diviner_of_the_day"),
        "week" => award_catalog()
            .into_iter()
            .find(|award| award.slug == "diviner_of_the_week"),
        "month" => award_catalog()
            .into_iter()
            .find(|award| award.slug == "diviner_of_the_month"),
        _ => None,
    }
}
