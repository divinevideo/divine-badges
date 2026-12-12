#[path = "support/quest_fakes.rs"]
mod quest_fakes;

use chrono::{Duration, NaiveDate, TimeZone, Utc};
use divine_badges::ports::Protection;
use divine_badges::quests::calendar::parse_tz;
use divine_badges::quests::enrollment::{
    enroll_or_load, in_holdout, schedule_variant, EnrollError,
};
use divine_badges::quests::model::{Cohort, QuestAccount, Variant};
use futures::executor::block_on;
use quest_fakes::{FakeLookup, FakeProtection, FakeQuestRepo};
use sha2::{Digest, Sha256};

/// A pubkey that is not in a 10 percent holdout.
fn quest_pubkey() -> String {
    (0u32..)
        .map(|n| hex::encode(Sha256::digest(n.to_be_bytes())))
        .find(|pubkey| !in_holdout(pubkey, 10))
        .unwrap()
}

fn holdout_pubkey() -> String {
    (0u32..)
        .map(|n| hex::encode(Sha256::digest(n.to_be_bytes())))
        .find(|pubkey| in_holdout(pubkey, 10))
        .unwrap()
}

fn now() -> chrono::DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, 13, 0, 0).unwrap()
}

#[test]
fn new_account_enrolls_with_join_date_and_deadline() {
    let repo = FakeQuestRepo::default();
    let lookup = FakeLookup::new(Ok(false));
    let pubkey = quest_pubkey();
    let tz = parse_tz("America/New_York").unwrap();

    let account = block_on(enroll_or_load(&repo, &lookup, &pubkey, tz, now(), 10)).unwrap();

    assert_eq!(account.cohort, Cohort::Quest);
    assert_eq!(
        account.join_date,
        NaiveDate::from_ymd_opt(2026, 11, 20).unwrap()
    );
    assert_eq!(
        account.deadline,
        Utc.with_ymd_and_hms(2027, 1, 4, 5, 0, 0).unwrap()
    );
    assert_eq!(account.joined_at, now());
    assert_eq!(account.tz, "America/New_York");
    assert_eq!(account.enroll_tz, "America/New_York");
    assert_eq!(account.max_day, 1);
    assert!(!account.featuring_opt_in);
    assert_eq!(repo.accounts.borrow().get(&pubkey), Some(&account));
    assert_eq!(
        lookup.calls.borrow()[0],
        (pubkey, now() - Duration::hours(48))
    );
}

#[test]
fn holdout_account_is_stored_in_the_holdout_cohort() {
    let repo = FakeQuestRepo::default();
    let lookup = FakeLookup::new(Ok(false));
    let pubkey = holdout_pubkey();
    let account = block_on(enroll_or_load(
        &repo,
        &lookup,
        &pubkey,
        parse_tz("UTC").unwrap(),
        now(),
        10,
    ))
    .unwrap();
    assert_eq!(account.cohort, Cohort::Holdout);
}

#[test]
fn account_with_old_event_is_not_eligible_and_stored() {
    let repo = FakeQuestRepo::default();
    let lookup = FakeLookup::new(Ok(true));
    let pubkey = quest_pubkey();
    let account = block_on(enroll_or_load(
        &repo,
        &lookup,
        &pubkey,
        parse_tz("UTC").unwrap(),
        now(),
        10,
    ))
    .unwrap();
    assert_eq!(account.cohort, Cohort::NotEligible);
    assert_eq!(
        repo.accounts.borrow().get(&pubkey).unwrap().cohort,
        Cohort::NotEligible
    );
}

#[test]
fn relay_failure_returns_unavailable_and_stores_nothing() {
    let repo = FakeQuestRepo::default();
    let lookup = FakeLookup::new(Err("timeout".into()));
    let result = block_on(enroll_or_load(
        &repo,
        &lookup,
        &quest_pubkey(),
        parse_tz("UTC").unwrap(),
        now(),
        10,
    ));
    assert!(matches!(result, Err(EnrollError::Unavailable(_))));
    assert!(repo.accounts.borrow().is_empty());
}

#[test]
fn existing_account_is_loaded_not_reenrolled() {
    let repo = FakeQuestRepo::default();
    let pubkey = quest_pubkey();
    let first = block_on(enroll_or_load(
        &repo,
        &FakeLookup::new(Ok(false)),
        &pubkey,
        parse_tz("UTC").unwrap(),
        now(),
        10,
    ))
    .unwrap();
    let lookup = FakeLookup::new(Ok(true));
    let later = now() + Duration::days(3);
    let second = block_on(enroll_or_load(
        &repo,
        &lookup,
        &pubkey,
        parse_tz("Asia/Tokyo").unwrap(),
        later,
        10,
    ))
    .unwrap();
    assert_eq!(second, first);
    assert!(lookup.calls.borrow().is_empty());
}

#[test]
fn concurrent_enroll_returns_stored_row() {
    let repo = FakeQuestRepo::default();
    let pubkey = quest_pubkey();
    let winner = QuestAccount {
        pubkey: pubkey.clone(),
        cohort: Cohort::Quest,
        tz: "Europe/Paris".into(),
        enroll_tz: "Europe/Paris".into(),
        join_date: NaiveDate::from_ymd_opt(2026, 11, 20).unwrap(),
        joined_at: now() - Duration::seconds(1),
        deadline: Utc.with_ymd_and_hms(2027, 1, 3, 23, 0, 0).unwrap(),
        max_day: 1,
        featuring_opt_in: false,
    };
    *repo.race_winner.borrow_mut() = Some(winner.clone());
    let account = block_on(enroll_or_load(
        &repo,
        &FakeLookup::new(Ok(false)),
        &pubkey,
        parse_tz("UTC").unwrap(),
        now(),
        10,
    ))
    .unwrap();
    assert_eq!(account, winner);
}

#[test]
fn holdout_is_deterministic_and_near_percent() {
    let pubkeys: Vec<String> = (0u32..10_000)
        .map(|n| hex::encode(Sha256::digest(format!("pubkey-{n}"))))
        .collect();
    let held = pubkeys
        .iter()
        .filter(|pubkey| in_holdout(pubkey, 10))
        .count();
    assert!((900..=1100).contains(&held), "{held} of 10000 in holdout");
    assert!(pubkeys
        .iter()
        .all(|pubkey| in_holdout(pubkey, 10) == in_holdout(pubkey, 10)));
    assert!(!pubkeys.iter().any(|pubkey| in_holdout(pubkey, 0)));
    assert!(pubkeys.iter().all(|pubkey| in_holdout(pubkey, 100)));
}

#[test]
fn protection_error_fails_closed() {
    let variant = block_on(schedule_variant(&FakeProtection(Err("down".into())), "p"));
    assert_eq!(variant, Variant::Protected);
}

#[test]
fn unknown_protection_gets_standard() {
    let variant = block_on(schedule_variant(
        &FakeProtection(Ok(Protection::Unknown)),
        "p",
    ));
    assert_eq!(variant, Variant::Standard);
}

#[test]
fn protected_and_not_protected_map_to_their_variants() {
    assert_eq!(
        block_on(schedule_variant(
            &FakeProtection(Ok(Protection::Protected)),
            "p"
        )),
        Variant::Protected
    );
    assert_eq!(
        block_on(schedule_variant(
            &FakeProtection(Ok(Protection::NotProtected)),
            "p"
        )),
        Variant::Standard
    );
}
