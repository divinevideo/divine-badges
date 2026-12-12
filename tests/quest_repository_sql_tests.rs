use std::collections::{BTreeMap, BTreeSet};

use chrono::{NaiveDate, TimeZone, Utc};
use divine_badges::quests::model::{Cohort, Completion, Confirmation, QuestAccount, Variant};
use divine_badges::quests::repository::{
    account_insert_bindings, completion_insert_bindings, insert_account_if_absent_sql,
    insert_completion_if_absent_sql, load_account_sql, load_completions_sql, load_schedule_sql,
    load_unlocks_sql, record_unlock_sql, save_calendar_sql, set_featuring_sql, QuestSqlValue,
};

const MIGRATION: &str = include_str!("../migrations/0009_quests.sql");

/// (day, variant) -> quest_id for every seeded schedule row.
fn seeded_rows() -> BTreeMap<(u8, String), String> {
    MIGRATION
        .lines()
        .map(str::trim)
        .filter(|line| {
            line.starts_with('(') && (line.contains("'standard'") || line.contains("'protected'"))
        })
        .map(|line| {
            let fields: Vec<&str> = line
                .trim_start_matches('(')
                .split(',')
                .map(|field| field.trim().trim_matches('\''))
                .collect();
            (
                (fields[0].parse::<u8>().unwrap(), fields[1].to_string()),
                fields[2].to_string(),
            )
        })
        .collect()
}

fn account() -> QuestAccount {
    QuestAccount {
        pubkey: "a".repeat(64),
        cohort: Cohort::Quest,
        tz: "America/New_York".into(),
        enroll_tz: "America/New_York".into(),
        join_date: NaiveDate::from_ymd_opt(2026, 11, 20).unwrap(),
        joined_at: Utc.with_ymd_and_hms(2026, 11, 20, 13, 0, 0).unwrap(),
        deadline: Utc.with_ymd_and_hms(2027, 1, 4, 5, 0, 0).unwrap(),
        max_day: 1,
        featuring_opt_in: false,
    }
}

#[test]
fn insert_account_uses_on_conflict_do_nothing() {
    let sql = insert_account_if_absent_sql();
    assert!(sql.starts_with("INSERT INTO quest_accounts"));
    assert!(sql.ends_with("ON CONFLICT(pubkey) DO NOTHING"));
    assert_eq!(
        account_insert_bindings(&account(), "2026-11-20T13:00:00Z"),
        vec![
            QuestSqlValue::Text("a".repeat(64)),
            QuestSqlValue::Text("quest".into()),
            QuestSqlValue::Text("America/New_York".into()),
            QuestSqlValue::Text("America/New_York".into()),
            QuestSqlValue::Text("2026-11-20".into()),
            QuestSqlValue::Text("2026-11-20T13:00:00Z".into()),
            QuestSqlValue::Text("2027-01-04T05:00:00Z".into()),
            QuestSqlValue::Integer(1),
            QuestSqlValue::Integer(0),
            QuestSqlValue::Text("2026-11-20T13:00:00Z".into()),
            QuestSqlValue::Text("2026-11-20T13:00:00Z".into()),
        ]
    );
}

#[test]
fn insert_completion_uses_on_conflict_do_nothing() {
    let sql = insert_completion_if_absent_sql();
    assert!(sql.starts_with("INSERT INTO quest_completions"));
    assert!(sql.ends_with("ON CONFLICT(pubkey, day) DO NOTHING"));
    let completion = Completion {
        day: 11,
        quest_id: "send_message".into(),
        source: Confirmation::App,
        on_time: true,
        completed_at: Utc.with_ymd_and_hms(2026, 11, 30, 9, 0, 0).unwrap(),
    };
    assert_eq!(
        completion_insert_bindings(&"b".repeat(64), &completion),
        vec![
            QuestSqlValue::Text("b".repeat(64)),
            QuestSqlValue::Integer(11),
            QuestSqlValue::Text("send_message".into()),
            QuestSqlValue::Text("app".into()),
            QuestSqlValue::Integer(1),
            QuestSqlValue::Text("2026-11-30T09:00:00Z".into()),
        ]
    );
}

#[test]
fn reads_and_updates_are_scoped_to_one_pubkey() {
    assert!(load_account_sql().ends_with("FROM quest_accounts WHERE pubkey = ?1"));
    assert!(load_completions_sql().contains("FROM quest_completions WHERE pubkey = ?1"));
    assert!(save_calendar_sql().contains("WHERE pubkey = ?4 AND tz = ?5 AND max_day = ?6"));
    assert!(save_calendar_sql().contains("MAX(max_day, ?2)"));
    assert!(set_featuring_sql().contains("WHERE pubkey = ?3"));
    assert!(load_schedule_sql().contains("FROM quest_schedule"));
}

#[test]
fn schedule_seed_has_thirty_standard_days() {
    let standard: Vec<u8> = seeded_rows()
        .keys()
        .filter(|(_, variant)| variant == "standard")
        .map(|(day, _)| *day)
        .collect();
    assert_eq!(standard, (1..=30).collect::<Vec<u8>>());
}

#[test]
fn protected_rows_only_replace_invite_message_group_and_room_days() {
    let protected: BTreeSet<u8> = seeded_rows()
        .keys()
        .filter(|(_, variant)| variant == "protected")
        .map(|(day, _)| *day)
        .collect();
    assert_eq!(protected, BTreeSet::from([7, 11, 15, 16, 21, 22, 25]));
}

#[test]
fn model_enums_round_trip_their_stored_names() {
    for (cohort, name) in [
        (Cohort::Quest, "quest"),
        (Cohort::Holdout, "holdout"),
        (Cohort::NotEligible, "not_eligible"),
    ] {
        assert_eq!(cohort.as_str(), name);
        assert_eq!(Cohort::parse(name), Some(cohort));
    }
    for (confirmation, name) in [
        (Confirmation::Public, "public"),
        (Confirmation::App, "app"),
        (Confirmation::Referral, "referral"),
    ] {
        assert_eq!(confirmation.as_str(), name);
        assert_eq!(Confirmation::parse(name), Some(confirmation));
    }
    for (variant, name) in [
        (Variant::Standard, "standard"),
        (Variant::Protected, "protected"),
    ] {
        assert_eq!(variant.as_str(), name);
        assert_eq!(Variant::parse(name), Some(variant));
    }
    assert_eq!(Cohort::parse("other"), None);
}

#[test]
fn unlock_cutoffs_are_written_once_per_day() {
    assert!(record_unlock_sql().starts_with("INSERT INTO quest_day_unlocks"));
    assert!(record_unlock_sql().contains("WHERE pubkey = ?1 AND tz = ?4 AND max_day = ?5"));
    assert!(record_unlock_sql().ends_with("ON CONFLICT(pubkey, day) DO NOTHING"));
    assert!(load_unlocks_sql().contains("FROM quest_day_unlocks WHERE pubkey = ?1"));
    assert!(MIGRATION.contains("CREATE TABLE quest_day_unlocks"));
}
