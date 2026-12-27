#[path = "support/quest_fakes.rs"]
mod quest_fakes;

use std::collections::BTreeSet;

use chrono::{DateTime, Duration, TimeZone, Utc};
use divine_badges::ports::Protection;
use divine_badges::quests::enrollment::in_holdout;
use divine_badges::quests::handlers::{
    get_progress, post_report, put_featuring, QuestDeps, QuestError,
};
use divine_badges::quests::model::{Cohort, Completion, Confirmation};
use futures::executor::block_on;
use quest_fakes::{seeded_schedule, FakeLookup, FakeProtection, FakeQuestRepo};
use serde_json::Value;
use sha2::{Digest, Sha256};

const TZ: &str = "America/New_York";

struct World {
    repo: FakeQuestRepo,
    lookup: FakeLookup,
    protection: FakeProtection,
    pubkey: String,
}

impl World {
    fn new() -> Self {
        Self::with(Ok(false), Ok(Protection::Unknown))
    }

    fn with(lookup: Result<bool, String>, protection: Result<Protection, String>) -> Self {
        let repo = FakeQuestRepo::default();
        *repo.schedule.borrow_mut() = seeded_schedule();
        Self {
            repo,
            lookup: FakeLookup::new(lookup),
            protection: FakeProtection(protection),
            pubkey: pubkey_where(|pubkey| !in_holdout(pubkey, 10)),
        }
    }

    fn deps(&self) -> QuestDeps<'_> {
        QuestDeps {
            repo: &self.repo,
            lookup: &self.lookup,
            protection: &self.protection,
            holdout_percent: 10,
        }
    }

    fn progress(&self, now: DateTime<Utc>) -> Value {
        block_on(get_progress(&self.deps(), &self.pubkey, TZ, now)).unwrap()
    }

    fn report(&self, body: &str, now: DateTime<Utc>) -> Result<Value, QuestError> {
        block_on(post_report(
            &self.deps(),
            &self.pubkey,
            body.as_bytes(),
            now,
        ))
    }

    fn complete(&self, day: u8, quest_id: &str) {
        self.repo
            .completions
            .borrow_mut()
            .entry(self.pubkey.clone())
            .or_default()
            .push(Completion {
                day,
                quest_id: quest_id.into(),
                source: Confirmation::Public,
                on_time: true,
                completed_at: day_at(day),
            });
    }

    fn complete_all(&self) {
        for entry in seeded_schedule()
            .iter()
            .filter(|e| e.variant.as_str() == "standard")
        {
            self.complete(entry.day, &entry.quest_id);
        }
    }
}

fn pubkey_where(pred: impl Fn(&str) -> bool) -> String {
    (0u32..)
        .map(|n| hex::encode(Sha256::digest(n.to_be_bytes())))
        .find(|pubkey| pred(pubkey))
        .unwrap()
}

/// Joined 2026-11-20 13:00Z (08:00 in New York).
fn joined() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, 13, 0, 0).unwrap()
}

/// Noon in New York on quest day `day`.
fn day_at(day: u8) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 20, 17, 0, 0).unwrap() + Duration::days(i64::from(day) - 1)
}

fn fixture(name: &str) -> Value {
    let path = format!(
        "{}/tests/fixtures/quests/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn keys(value: &Value) -> BTreeSet<String> {
    value.as_object().unwrap().keys().cloned().collect()
}

fn day(progress: &Value, number: u64) -> &Value {
    progress["days"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["day"] == number)
        .unwrap()
}

#[test]
fn active_progress_matches_fixture_shape() {
    let world = World::new();
    world.progress(joined());
    world.complete(1, "profile_basics");
    let progress = world.progress(day_at(3));
    let expected = fixture("progress_active.json");

    assert_eq!(keys(&progress), keys(&expected));
    assert_eq!(progress["version"], 1);
    assert_eq!(progress["status"], "active");
    assert_eq!(progress["today"], 3);
    assert_eq!(progress["joinedAt"], "2026-11-20T13:00:00Z");
    assert_eq!(progress["deadline"], expected["deadline"]);
    assert_eq!(progress["awards"], serde_json::json!([]));
    assert_eq!(progress["featuringOptIn"], false);
    let days = progress["days"].as_array().unwrap();
    assert_eq!(days.len(), 30);
    for number in 1..=30u64 {
        assert_eq!(
            keys(day(&progress, number)),
            keys(day(&expected, number)),
            "day {number}"
        );
    }
    assert_eq!(day(&progress, 1)["state"], "done");
    assert_eq!(day(&progress, 1)["completedAt"], "2026-11-20T17:00:00Z");
    assert_eq!(day(&progress, 3)["state"], "open");
    assert_eq!(day(&progress, 4)["state"], "locked");
    assert_eq!(day(&progress, 3)["target"], 5);
    assert_eq!(day(&progress, 20)["questId"], day(&expected, 20)["questId"]);
}

#[test]
fn incomplete_schedule_returns_unavailable() {
    let world = World::new();
    world
        .repo
        .schedule
        .borrow_mut()
        .retain(|entry| entry.day != 30);
    let result = block_on(get_progress(&world.deps(), &world.pubkey, TZ, joined()));
    assert_eq!(result.unwrap_err(), QuestError::Unavailable);
}

#[test]
fn holdout_and_not_eligible_omit_days() {
    let mut holdout = World::new();
    holdout.pubkey = pubkey_where(|pubkey| in_holdout(pubkey, 10));
    assert_eq!(holdout.progress(joined()), fixture("progress_holdout.json"));

    let old = World::with(Ok(true), Ok(Protection::Unknown));
    assert_eq!(
        old.progress(joined()),
        serde_json::json!({"version": 1, "status": "not_eligible"})
    );
    for world in [holdout, old] {
        let accounts = world.repo.accounts.borrow();
        let account = &accounts[&world.pubkey];
        assert_eq!(account.tz, "UTC");
        assert_eq!(account.enroll_tz, "UTC");
        assert_eq!(
            account.deadline,
            Utc.with_ymd_and_hms(2027, 1, 4, 0, 0, 0).unwrap()
        );
    }
}

#[test]
fn unknown_tz_is_invalid_request() {
    let world = World::new();
    let result = block_on(get_progress(
        &world.deps(),
        &world.pubkey,
        "Nowhere/Land",
        joined(),
    ));
    assert_eq!(result.unwrap_err(), QuestError::InvalidRequest);
    assert!(world.repo.accounts.borrow().is_empty());
}

#[test]
fn relay_failure_is_unavailable() {
    let world = World::with(Err("down".into()), Ok(Protection::Unknown));
    let result = block_on(get_progress(&world.deps(), &world.pubkey, TZ, joined()));
    assert_eq!(result.unwrap_err(), QuestError::Unavailable);
}

#[test]
fn progress_raises_and_stores_max_day() {
    let world = World::new();
    world.progress(joined());
    world.progress(day_at(5));
    assert_eq!(world.repo.accounts.borrow()[&world.pubkey].max_day, 5);
    // A zone far to the west would say day 4 at this instant; the day stays 5.
    let progress = block_on(get_progress(
        &world.deps(),
        &world.pubkey,
        "Pacific/Pago_Pago",
        day_at(5) - Duration::hours(17),
    ))
    .unwrap();
    assert_eq!(progress["today"], 5);
    assert_eq!(
        world.repo.accounts.borrow()[&world.pubkey].tz,
        "Pacific/Pago_Pago"
    );
}

#[test]
fn completed_when_all_thirty_done_before_deadline() {
    let world = World::new();
    world.progress(joined());
    world.complete_all();
    let progress = world.progress(day_at(30));
    assert_eq!(progress["status"], "completed");
    assert!(progress.get("today").is_none());
    assert_eq!(keys(&progress), keys(&fixture("progress_completed.json")));
}

#[test]
fn expired_after_deadline_with_open_days() {
    let world = World::new();
    world.progress(joined());
    world.complete(1, "profile_basics");
    let after = Utc.with_ymd_and_hms(2027, 1, 4, 5, 0, 0).unwrap();
    let progress = world.progress(after);
    assert_eq!(progress["status"], "expired");
    assert!(progress.get("today").is_none());
    assert_eq!(day(&progress, 30)["state"], "open");
    assert_eq!(keys(&progress), keys(&fixture("progress_expired.json")));
}

#[test]
fn report_marks_app_day_done_on_time() {
    let world = World::new();
    world.progress(joined());
    let progress = world
        .report(r#"{"questId":"send_message","day":11}"#, day_at(11))
        .unwrap();
    let entry = day(&progress, 11);
    assert_eq!(entry["state"], "done");
    assert_eq!(entry["onTime"], true);
    assert_eq!(entry["completedAt"], "2026-11-30T17:00:00Z");
    let stored = &world.repo.completions.borrow()[&world.pubkey][0];
    assert_eq!(stored.source, Confirmation::App);
}

#[test]
fn late_report_is_not_on_time() {
    let world = World::new();
    world.progress(joined());
    let progress = world
        .report(r#"{"questId":"invite_friend","day":7}"#, day_at(9))
        .unwrap();
    assert_eq!(day(&progress, 7)["state"], "done");
    assert_eq!(day(&progress, 7)["onTime"], false);
}

#[test]
fn rereport_returns_200_unchanged() {
    let world = World::new();
    world.progress(joined());
    let first = world
        .report(r#"{"questId":"send_message","day":11}"#, day_at(11))
        .unwrap();
    let second = world
        .report(r#"{"questId":"send_message","day":11}"#, day_at(12))
        .unwrap();
    assert_eq!(day(&second, 11), day(&first, 11));
    assert_eq!(world.repo.completions.borrow()[&world.pubkey].len(), 1);
}

#[test]
fn report_for_locked_day_is_409_quest_locked() {
    let world = World::new();
    world.progress(joined());
    let result = world.report(r#"{"questId":"send_message","day":11}"#, day_at(10));
    assert_eq!(result.unwrap_err(), QuestError::QuestLocked);
}

#[test]
fn report_after_deadline_is_410() {
    let world = World::new();
    world.progress(joined());
    let after = Utc.with_ymd_and_hms(2027, 1, 4, 5, 0, 0).unwrap();
    let result = world.report(r#"{"questId":"send_message","day":11}"#, after);
    assert_eq!(result.unwrap_err(), QuestError::DeadlinePassed);
}

#[test]
fn report_for_public_quest_is_422() {
    let world = World::new();
    world.progress(joined());
    let result = world.report(r#"{"questId":"like_videos","day":2}"#, day_at(2));
    assert_eq!(result.unwrap_err(), QuestError::NotAppReportable);
}

#[test]
fn report_with_wrong_quest_id_is_400() {
    let world = World::new();
    world.progress(joined());
    for body in [
        r#"{"questId":"send_message","day":12}"#,
        r#"{"questId":"send_message","day":0}"#,
        r#"{"questId":"send_message","day":31}"#,
    ] {
        assert_eq!(
            world.report(body, day_at(12)).unwrap_err(),
            QuestError::InvalidRequest,
            "{body}"
        );
    }
}

#[test]
fn protected_account_reporting_standard_id_is_400() {
    let world = World::with(Ok(false), Ok(Protection::Protected));
    world.progress(joined());
    let result = world.report(r#"{"questId":"send_message","day":11}"#, day_at(11));
    assert_eq!(result.unwrap_err(), QuestError::InvalidRequest);
    let progress = world.progress(day_at(11));
    assert_eq!(day(&progress, 11)["questId"], "comment_followed_creator");
    assert_eq!(day(&progress, 11)["confirmation"], "public");
}

#[test]
fn report_body_must_match_the_contract_object() {
    let world = World::new();
    world.progress(joined());
    for body in [
        r#"{"questId":"send_message","day":11,"recipient":"x"}"#,
        r#"{"questId":"send_message"}"#,
        r#"{"questId":"send_message","day":"11"}"#,
        r#"["send_message",11]"#,
        "not json",
    ] {
        assert_eq!(
            world.report(body, day_at(11)).unwrap_err(),
            QuestError::InvalidRequest,
            "{body}"
        );
    }
}

#[test]
fn report_from_holdout_or_unenrolled_account_is_rejected() {
    let world = World::new();
    let result = world.report(r#"{"questId":"send_message","day":11}"#, day_at(11));
    assert_eq!(result.unwrap_err(), QuestError::QuestLocked);
    let mut holdout = World::new();
    holdout.pubkey = pubkey_where(|pubkey| in_holdout(pubkey, 10));
    holdout.progress(joined());
    let result = holdout.report(r#"{"questId":"send_message","day":11}"#, day_at(11));
    assert_eq!(result.unwrap_err(), QuestError::QuestLocked);
}

#[test]
fn featuring_before_finished_is_403() {
    let world = World::new();
    world.progress(joined());
    world.complete(1, "profile_basics");
    let result = block_on(put_featuring(
        &world.deps(),
        &world.pubkey,
        br#"{"optIn":true}"#,
        day_at(30),
    ));
    assert_eq!(result.unwrap_err(), QuestError::NotFinished);
}

#[test]
fn featuring_returns_unavailable_when_the_account_read_fails() {
    let world = World::new();
    world.repo.fail_account_reads.set(true);
    let result = block_on(put_featuring(
        &world.deps(),
        &world.pubkey,
        br#"{"optIn":true}"#,
        day_at(30),
    ));
    assert_eq!(result.unwrap_err(), QuestError::Unavailable);
}

#[test]
fn featuring_after_finished_saves_choice() {
    let world = World::new();
    world.progress(joined());
    world.complete_all();
    block_on(put_featuring(
        &world.deps(),
        &world.pubkey,
        br#"{"optIn":true}"#,
        day_at(30),
    ))
    .unwrap();
    assert!(world.repo.accounts.borrow()[&world.pubkey].featuring_opt_in);
    assert_eq!(world.progress(day_at(30))["featuringOptIn"], true);
    for body in [r#"{"optIn":"yes"}"#, "[false]"] {
        let bad = block_on(put_featuring(
            &world.deps(),
            &world.pubkey,
            body.as_bytes(),
            day_at(30),
        ));
        assert_eq!(bad.unwrap_err(), QuestError::InvalidRequest);
    }
}

#[test]
fn featuring_withdrawal_rejects_ambiguous_opt_ins_and_allows_a_fresh_choice() {
    let world = World::new();
    world.progress(joined());
    world.complete_all();
    let save = |opt_in: bool, offset| {
        let body = format!(r#"{{"optIn":{opt_in}}}"#);
        block_on(put_featuring(
            &world.deps(),
            &world.pubkey,
            body.as_bytes(),
            day_at(30) + Duration::seconds(offset),
        ))
    };

    // Even a withdrawal of the default false choice must invalidate pending opt-ins.
    save(false, 0).unwrap();
    for offset in [-10, 0, 1, 120] {
        let error = save(true, offset).unwrap_err();
        assert_eq!(error.status(), 409);
        assert_eq!(error.code(), "featuring_conflict");
        assert_eq!(world.progress(day_at(30))["featuringOptIn"], false);
    }
    save(true, 121).unwrap();
    save(true, 121).unwrap();
    assert_eq!(world.progress(day_at(30))["featuringOptIn"], true);
    save(false, 121).unwrap();
    assert_eq!(world.progress(day_at(30))["featuringOptIn"], false);
}

#[test]
fn days_done_under_a_previous_variant_keep_their_quest_id() {
    // Done day 11 under the standard schedule, then marked protected.
    let world = World::with(Ok(false), Ok(Protection::Protected));
    world.progress(joined());
    world.complete(11, "send_message");
    let progress = world.progress(day_at(12));
    assert_eq!(day(&progress, 11)["questId"], "send_message");
    assert_eq!(day(&progress, 11)["confirmation"], "app");
    assert_eq!(day(&progress, 11)["state"], "done");
    assert_eq!(day(&progress, 7)["questId"], "like_newcomer_videos");
    // Re-reporting the kept id is still a no-op success.
    assert!(world
        .report(r#"{"questId":"send_message","day":11}"#, day_at(12))
        .is_ok());
    assert_eq!(
        world.repo.accounts.borrow()[&world.pubkey].cohort,
        Cohort::Quest
    );
}

#[test]
fn errors_map_to_contract_status_and_code() {
    let table = [
        (QuestError::InvalidRequest, 400, "invalid_request"),
        (QuestError::NotFinished, 403, "not_finished"),
        (QuestError::QuestLocked, 409, "quest_locked"),
        (QuestError::DeadlinePassed, 410, "deadline_passed"),
        (QuestError::NotAppReportable, 422, "not_app_reportable"),
        (QuestError::Unavailable, 503, "unavailable"),
    ];
    for (error, status, code) in table {
        assert_eq!((error.status(), error.code()), (status, code));
    }
}

#[test]
fn on_time_cutoff_stays_in_the_zone_that_unlocked_the_day() {
    // Day 7 unlocks in New York; its cutoff is NY midnight, 2026-11-27T05:00Z.
    // At 01:00 London (20:00 NY) the app switches to London, where it is day 8.
    let world = World::new();
    world.progress(joined());
    world.progress(day_at(7));
    let london_day_8 = Utc.with_ymd_and_hms(2026, 11, 27, 1, 0, 0).unwrap();
    block_on(get_progress(
        &world.deps(),
        &world.pubkey,
        "Europe/London",
        london_day_8,
    ))
    .unwrap();
    let progress = world
        .report(
            r#"{"questId":"invite_friend","day":7}"#,
            london_day_8 + Duration::minutes(30),
        )
        .unwrap();
    assert_eq!(day(&progress, 7)["onTime"], true);
}

#[test]
fn moving_west_does_not_extend_the_cutoff() {
    let world = World::new();
    world.progress(joined());
    world.progress(day_at(7));
    // Still day 7 in both zones when the app switches to Los Angeles.
    let la_day_7 = Utc.with_ymd_and_hms(2026, 11, 26, 20, 0, 0).unwrap();
    block_on(get_progress(
        &world.deps(),
        &world.pubkey,
        "America/Los_Angeles",
        la_day_7,
    ))
    .unwrap();
    // 22:00 LA is 01:00 NY: day 7's NY cutoff (05:00Z) has passed.
    let after_ny_midnight = Utc.with_ymd_and_hms(2026, 11, 27, 6, 0, 0).unwrap();
    let progress = world
        .report(r#"{"questId":"invite_friend","day":7}"#, after_ny_midnight)
        .unwrap();
    assert_eq!(day(&progress, 7)["onTime"], false);
}

#[test]
fn report_persists_a_raised_max_day() {
    let world = World::new();
    world.progress(joined());
    world
        .report(r#"{"questId":"invite_friend","day":7}"#, day_at(9))
        .unwrap();
    assert_eq!(world.repo.accounts.borrow()[&world.pubkey].max_day, 9);
}

#[test]
fn switching_zones_preserves_an_unlock_since_the_last_request() {
    let world = World::new();
    world.progress(joined());
    // New York already reached day 7, but Los Angeles is still on day 6.
    let after_ny_midnight = Utc.with_ymd_and_hms(2026, 11, 26, 6, 0, 0).unwrap();
    let progress = block_on(get_progress(
        &world.deps(),
        &world.pubkey,
        "America/Los_Angeles",
        after_ny_midnight,
    ))
    .unwrap();
    assert_eq!(progress["today"], 7);
    assert_eq!(day(&progress, 7)["state"], "open");

    let before_la_midnight = Utc.with_ymd_and_hms(2026, 11, 27, 6, 0, 0).unwrap();
    let progress = world
        .report(r#"{"questId":"invite_friend","day":7}"#, before_la_midnight)
        .unwrap();
    assert_eq!(day(&progress, 7)["onTime"], false);
}
