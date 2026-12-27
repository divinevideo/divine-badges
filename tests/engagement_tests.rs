use divine_badges::engagement::{
    broadcast_campaign, showcase_2026_broadcast_campaign, showcase_2026_top10_campaign,
    winner_campaign, SHOWCASE_2026_PUSH_EXPIRES_AT,
};
use divine_badges::models::AwardRun;
use divine_badges::showcase_2026::embedded_showcase_2026;

mod support;
use support::completed_run;

#[test]
fn winner_campaign_addresses_the_winner_by_name() {
    let run = completed_run(Some("KingBach"), Some(&"a".repeat(64)));
    let campaign = winner_campaign(&run).expect("campaign");

    assert_eq!(campaign.segment_type, "explicit_pubkey_list");
    assert_eq!(campaign.recipients, vec!["a".repeat(64)]);
    assert!(campaign.body.contains("Diviner"));
    assert!(campaign.automation_key.contains(&run.period_key));
}

#[test]
fn broadcast_campaign_names_the_winner_and_targets_the_opt_in_audience() {
    let run = completed_run(Some("KingBach"), Some(&"a".repeat(64)));
    let campaign = broadcast_campaign(&run).expect("campaign");

    assert_eq!(campaign.segment_type, "opted_in_push_audience");
    assert!(campaign.recipients.is_empty());
    assert!(campaign.body.contains("KingBach"));
    assert!(campaign.tap_target_value.contains(&"a".repeat(64)));
}

#[test]
fn diviner_payloads_carry_no_personalized_recipients_field() {
    // The digest added personalizedRecipients to the shared campaign body.
    // An empty list must stay absent from the wire, not arrive as [].
    let run = completed_run(Some("KingBach"), Some(&"a".repeat(64)));

    for campaign in [
        winner_campaign(&run).expect("winner campaign"),
        broadcast_campaign(&run).expect("broadcast campaign"),
    ] {
        let payload = serde_json::to_value(&campaign).expect("payload");
        assert!(payload.get("personalizedRecipients").is_none(), "{payload}");
    }
}

#[test]
fn a_run_without_a_winner_produces_no_campaigns() {
    // Review Focus 5.
    let run = completed_run(Some("KingBach"), None);
    assert!(winner_campaign(&run).is_none());
    assert!(broadcast_campaign(&run).is_none());
}

#[test]
fn a_winner_without_a_display_name_gets_neutral_copy() {
    // Review Focus 5: never render an empty name or a raw pubkey to users.
    let run = completed_run(None, Some(&"a".repeat(64)));
    let campaign = broadcast_campaign(&run).expect("campaign");

    assert!(!campaign.body.contains(&"a".repeat(64)));
    assert!(!campaign.body.contains("  "));
    assert!(campaign.body.contains("Today's Diviner"));
}

#[test]
fn campaigns_expire_at_the_end_of_the_day_they_are_announced() {
    // The 2026-09-22 award is decided after that day closes, so it is
    // announced on 2026-09-23 and must still be deliverable through it.
    let run = completed_run(Some("KingBach"), Some(&"a".repeat(64)));
    assert_eq!(run.period_key, "2026-09-22");

    for campaign in [winner_campaign(&run), broadcast_campaign(&run)] {
        assert_eq!(
            campaign.expect("campaign").expires_at,
            "2026-09-24T00:00:00Z"
        );
    }
}

#[test]
fn week_and_month_awards_produce_no_campaigns() {
    let day = completed_run(Some("KingBach"), Some(&"a".repeat(64)));
    for (period_key, period_type) in [("2026-W39", "week"), ("2026-09", "month")] {
        let run = AwardRun {
            period_key: period_key.to_string(),
            period_type: period_type.to_string(),
            ..day.clone()
        };
        assert!(winner_campaign(&run).is_none(), "{period_type}");
        assert!(broadcast_campaign(&run).is_none(), "{period_type}");
    }
}

#[test]
fn showcase_2026_top10_campaign_personalizes_winner_and_runners_up() {
    let snapshot = embedded_showcase_2026().expect("embedded snapshot");
    let campaign = showcase_2026_top10_campaign(&snapshot);

    assert_eq!(SHOWCASE_2026_PUSH_EXPIRES_AT, "2027-01-08T00:00:00Z");
    assert_eq!(campaign.automation_key, "diviner-year-2026-top10");
    assert_eq!(campaign.category, "engagement");
    assert_eq!(campaign.segment_type, "explicit_pubkey_list");
    assert_eq!(campaign.tap_target_type, "app_route");
    assert_eq!(campaign.tap_target_value, "/following/new");
    assert_eq!(campaign.expires_at, "2027-01-08T00:00:00Z");
    assert_eq!(campaign.holdout_basis_points, 0);
    assert!(campaign.recipients.is_empty());
    assert_eq!(campaign.personalized_recipients.len(), 10);

    let winner_recipient = &campaign.personalized_recipients[0];
    assert_eq!(winner_recipient.pubkey, snapshot.entries[0].pubkey);
    assert_eq!(
        winner_recipient.title.as_deref(),
        Some("You're Diviner of the Year 2026!")
    );
    assert!(
        winner_recipient.body.contains("#1"),
        "{}",
        winner_recipient.body
    );
    assert!(
        winner_recipient.body.contains("badges.divine.video/2026"),
        "{}",
        winner_recipient.body
    );

    for (entry, recipient) in snapshot.entries[1..]
        .iter()
        .zip(campaign.personalized_recipients[1..].iter())
    {
        assert_eq!(recipient.pubkey, entry.pubkey);
        assert_eq!(
            recipient.title.as_deref(),
            Some("You made the 2026 Top 10!")
        );
        assert!(
            recipient.body.contains(&format!("#{}", entry.rank)),
            "{}",
            recipient.body
        );
        assert!(
            recipient.body.contains("badges.divine.video/2026"),
            "{}",
            recipient.body
        );
    }

    let payload = serde_json::to_value(&campaign).expect("payload");
    assert_eq!(payload["category"], "engagement");
    assert_eq!(payload["tapTargetType"], "app_route");
    assert_eq!(payload["holdoutBasisPoints"], 0);
    assert_eq!(payload["expiresAt"], "2027-01-08T00:00:00Z");
    assert_eq!(
        payload["personalizedRecipients"].as_array().unwrap().len(),
        10
    );
}

#[test]
fn showcase_2026_broadcast_campaign_targets_opted_in_audience_and_winner_profile() {
    let snapshot = embedded_showcase_2026().expect("embedded snapshot");
    let winner = snapshot.winner();
    let campaign = showcase_2026_broadcast_campaign(&snapshot);

    assert_eq!(campaign.automation_key, "diviner-year-2026-broadcast");
    assert_eq!(campaign.category, "engagement");
    assert_eq!(campaign.segment_type, "opted_in_push_audience");
    assert_eq!(campaign.tap_target_type, "app_route");
    assert_eq!(
        campaign.tap_target_value,
        format!("/profile/{}", winner.pubkey)
    );
    assert_eq!(campaign.expires_at, "2027-01-08T00:00:00Z");
    assert_eq!(campaign.holdout_basis_points, 0);
    assert!(campaign.recipients.is_empty());
    assert!(campaign.personalized_recipients.is_empty());
    assert!(
        campaign.body.contains(&winner.best_display_name()),
        "{}",
        campaign.body
    );
    assert!(
        campaign.body.contains("badges.divine.video/2026"),
        "{}",
        campaign.body
    );

    let payload = serde_json::to_value(&campaign).expect("payload");
    assert_eq!(payload["category"], "engagement");
    assert_eq!(payload["tapTargetType"], "app_route");
    assert!(payload.get("personalizedRecipients").is_none(), "{payload}");
}
