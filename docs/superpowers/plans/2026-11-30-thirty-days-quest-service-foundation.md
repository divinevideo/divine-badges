# 30 Days of Divine Quest Service: Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Serve the 30 Days of Divine progress, report and featuring endpoints from this Worker, behind a kill switch, with enrollment, holdout, protected-account schedules and correct day arithmetic.

**Architecture:**
- Pure modules hold the logic: the calendar, NIP-98 checks, the holdout and response building.
- Use cases sit on ports, as the award tick does: a quest repository, the earliest-event lookup and account protection.
- D1, relay and stub adapters live behind `cfg(target_arch = "wasm32")`.
- `worker_entry.rs` routes `/v1/quests/thirty-days/*` when `QUESTS_ENABLED` is `"true"`.

**Tech Stack:** Rust (edition 2021), the `worker` 0.8 crate with D1, chrono with chrono-tz, k256 Schnorr and serde_json.

**Spec:** `docs/superpowers/specs/2026-11-30-thirty-days-quest-service-design.md`. The API contract is divinevideo/divine-mobile#11636 (`mobile/docs/THIRTY_DAYS_OF_DIVINE_API.md`).

## Global Constraints

- **Paths.** Base path `/v1/quests/thirty-days`. Endpoints: `GET /progress?tz=`, `POST /reports`, `PUT /featuring`.
- **Wire format.** JSON keys are camelCase, exactly as in the contract fixtures. `version` is `1`.
- **Timestamps.** ISO-8601 UTC with a `Z` suffix and no fractional seconds, for example `2026-11-20T13:00:00Z`.
- **Error body.** `{"error":{"code":"<code>","message":"<developer text>"}}`. The codes and statuses come from the contract's error table.
- **Statuses.** `active`, `completed`, `expired`, `holdout`, `not_eligible`.
- **States and confirmation values.** States are `locked`, `open`, `done`. Confirmation values are `public`, `app`, `referral`.
- **Holdout.** `QUEST_HOLDOUT_PERCENT` defaults to 10. The kill switch `QUESTS_ENABLED` defaults to `"false"`.
- **Limits.** NIP-98 events must be within 60 seconds of now. Eligibility allows no relay event older than 48 hours. Days are capped at 45, and the deadline is the start of local day 46.
- **Never log a full report body.** Pubkeys appear in logs in full, never truncated.
- **`npm run check`** passes, and so does `npm run check:wasm`.

## Review Focus

1. **DST and day boundaries.** A join at 23:59 local, and a DST change between join and today: `today` must follow local calendar dates, not 24-hour blocks. Pinned in Task 2.
2. **A changed `tz` that would move `today` backwards.** The day must not re-lock, and the deadline must not move. Pinned in Task 2.
3. **NIP-98 `u` tag.** A query string in a different order, or a different host, must be rejected. Comparison is exact. Pinned in Task 3.
4. **A report for a quest whose id doesn't match the assigned id for that day,** including a protected account reporting the standard quest id. The service must answer `400 invalid_request`. Pinned in Task 5.
5. **A concurrent first `GET /progress` from two devices.** Enrollment must stay single-row (`INSERT … ON CONFLICT DO NOTHING`, then re-read). Pinned in Task 4.

---

### Task 1: Schema, schedule seed and repository

**Files:**
- Create: `migrations/0010_quests.sql`, `src/quests/mod.rs`, `src/quests/model.rs`, `src/quests/repository.rs`
- Modify: `src/lib.rs` (`pub mod quests;`)
- Test: `tests/quest_repository_sql_tests.rs`, following the existing `tests/repository_sql_tests.rs` style, which asserts the SQL text and binds

**Interfaces:**
- Produces in `quests::model`:
  - `enum Cohort { Quest, Holdout, NotEligible }`
  - `enum Confirmation { Public, App, Referral }`
  - `enum Variant { Standard, Protected }`
  - `struct ScheduleEntry { day: u8, variant: Variant, quest_id: String, confirmation: Confirmation, target: Option<u32>, params: serde_json::Map<String, Value> }`
  - `struct QuestAccount { pubkey, cohort, tz, enroll_tz, join_date: NaiveDate, joined_at: DateTime<Utc>, deadline: DateTime<Utc>, max_day: u8, featuring_opt_in: bool }`
  - `struct Completion { day: u8, quest_id: String, source: Confirmation, on_time: bool, completed_at: DateTime<Utc> }`
- Produces in `ports.rs`, `#[async_trait(?Send)] trait QuestRepository`:
  - `load_account(&str) -> Option<QuestAccount>`
  - `insert_account_if_absent(&QuestAccount) -> QuestAccount`, which returns the stored row
  - `update_tz_and_max_day(&str, &str, u8)`
  - `set_featuring(&str, bool, received_at: DateTime<Utc>)`
  - `load_schedule() -> Vec<ScheduleEntry>`
  - `load_completions(&str) -> Vec<Completion>`
  - `insert_completion_if_absent(&str, &Completion) -> bool`, true when inserted
- Produces `D1QuestRepository` behind the `wasm32` cfg.

- [ ] **Step 1: Write the migration.** Create the three tables from the spec's Data section, with `PRIMARY KEY (pubkey, day)` on `quest_completions` and `PRIMARY KEY (day, variant)` on `quest_schedule`. Seed 30 `standard` rows and 7 `protected` rows (days 7, 11, 15, 16, 21, 22, 25) from the quest table in divine-mobile#11626, comment 7290681289. Store `params_json` as `'{}'`, except days 12, 19 and 27, which are `'{"promptId":null}'` until prompts exist.
- [ ] **Step 2: Write failing SQL tests** in `tests/quest_repository_sql_tests.rs`:
  - `insert_account_uses_on_conflict_do_nothing`
  - `insert_completion_uses_on_conflict_do_nothing`
  - `schedule_seed_has_thirty_standard_days`, which parses the migration file and counts `standard` rows for days 1 to 30, once each
  - `protected_rows_only_replace_invite_message_group_and_room_days`, which asserts the protected days equal `{7, 11, 15, 16, 21, 22, 25}`
- [ ] **Step 3: Run them.** `cargo test --test quest_repository_sql_tests`. Expected: FAIL, because the module is missing.
- [ ] **Step 4: Implement** the model, the port, and `D1QuestRepository`. Follow `src/repository.rs`: build the SQL as `pub fn` builders that the tests can call, plus thin D1 execution.
- [ ] **Step 5: Run them again.** Same command. Expected: PASS.
- [ ] **Step 6: Commit.** `git commit -m "feat(quests): add the quest schema, schedule seed and repository"`

### Task 2: Quest calendar

**Files:**
- Create: `src/quests/calendar.rs`
- Modify: `Cargo.toml` (`chrono-tz = { version = "0.10", default-features = false }`; check crates.io for the latest)
- Test: `tests/quest_calendar_tests.rs`

**Interfaces:**
- Produces:
  - `fn parse_tz(&str) -> Result<chrono_tz::Tz, CalendarError>`
  - `fn join(now: DateTime<Utc>, tz: Tz) -> (NaiveDate, DateTime<Utc> /* deadline */)`
  - `fn today(now: DateTime<Utc>, tz: Tz, join_date: NaiveDate, stored_max: u8) -> u8`, the running maximum capped at 45
  - `fn is_open(day: u8, today: u8) -> bool`
  - `fn is_on_time(day: u8, today_at_completion: u8) -> bool`

- [ ] **Step 1: Write failing tests.**
  - `join_at_2359_local_counts_that_date`: Europe/London, `2026-11-20T23:59:00Z` gives join date `2026-11-20`.
  - `deadline_is_start_of_local_day_46`: New York, joined `2026-11-20` gives deadline `2027-01-04T05:00:00Z`. This matches the contract fixture.
  - `today_counts_calendar_days_across_dst`: New York, joined `2027-03-13`. On `2027-03-14T05:30:00Z`, `today` is 2.
  - `tz_change_never_lowers_today`: stored max 5, and the new zone yields 4. Result is 5.
  - `today_caps_at_45`
  - `unknown_tz_is_rejected`
- [ ] **Step 2: Run them.** `cargo test --test quest_calendar_tests`. Expected: FAIL.
- [ ] **Step 3: Implement** with chrono-tz. Compute the deadline from `join_date + 45 days` at local midnight. For a nonexistent local midnight, use the earliest valid instant at or after it.
- [ ] **Step 4: Run them again.** Same command. Expected: PASS. Then `npm run check:wasm` and `npx wrangler deploy --dry-run --outdir "$TMPDIR/quest-build"`, and record the gzip size from the output. Expected: under 3 MiB.
- [ ] **Step 5: Commit.** `git commit -m "feat(quests): compute quest days, deadline and on-time across time zones"`

### Task 3: NIP-98 verification

**Files:**
- Create: `src/quests/nip98.rs`
- Test: `tests/quest_nip98_tests.rs`

**Interfaces:**
- Produces `fn verify_nip98(header: Option<&str>, method: &str, url: &str, body: &[u8], now: DateTime<Utc>) -> Result<String /* pubkey hex */, Nip98Error>`.
- Tests sign with the existing `CrateNostrSigner`.

- [ ] **Step 1: Write failing tests:**
  - `accepts_valid_get`
  - `accepts_post_with_matching_payload_hash`
  - `rejects_missing_header`
  - `rejects_wrong_kind`
  - `rejects_bad_signature`, with one hex character of the signature flipped
  - `rejects_stale_created_at`, at 61 seconds
  - `rejects_url_with_reordered_query`
  - `rejects_method_mismatch`
  - `rejects_post_without_payload`
  - `rejects_payload_hash_mismatch`
- [ ] **Step 2: Run them.** `cargo test --test quest_nip98_tests`. Expected: FAIL.
- [ ] **Step 3: Implement.**
  - Decode the base64 after `Nostr `.
  - Recompute the event id from the serialized `[0,pubkey,created_at,kind,tags,content]` and require it to equal `id`.
  - Verify the Schnorr signature over the id with `k256::schnorr::VerifyingKey`.
- [ ] **Step 4: Run them again.** Same command. Expected: PASS.
- [ ] **Step 5: Commit.** `git commit -m "feat(quests): verify NIP-98 auth on quest requests"`

### Task 4: Enrollment, holdout and protection

**Files:**
- Create: `src/quests/enrollment.rs`
- Modify: `src/ports.rs`
- Test: `tests/quest_enrollment_tests.rs`

**Interfaces:**
- Consumes `QuestRepository` (Task 1) and `calendar::{parse_tz, join}` (Task 2).
- Produces:
  - `trait EarliestEventLookup { async fn has_event_before(&self, pubkey: &str, before: DateTime<Utc>) -> Result<bool, AppError>; }`
  - `enum Protection { Protected, NotProtected, Unknown }`
  - `trait AccountProtection { async fn protection(&self, pubkey: &str) -> Result<Protection, AppError>; }`
  - `fn in_holdout(pubkey: &str, percent: u8) -> bool`
  - `async fn enroll_or_load(repo, lookup, pubkey, tz, now, holdout_percent) -> Result<QuestAccount, EnrollError /* Unavailable */>`
  - `async fn schedule_variant(protection, pubkey) -> Variant`, where an error maps to `Protected`, `Unknown` to `Standard` and `NotProtected` to `Standard`

- [ ] **Step 1: Write failing tests.**
  - `new_account_enrolls_with_join_date_and_deadline`
  - `account_with_old_event_is_not_eligible_and_stored`
  - `relay_failure_returns_unavailable_and_stores_nothing`
  - `existing_account_is_loaded_not_reenrolled`
  - `concurrent_enroll_returns_stored_row`: the fake inserts a different row first, and the stored row is returned.
  - `holdout_is_deterministic_and_near_percent`: over 10,000 generated pubkeys at 10 percent, the share is between 9 and 11 percent, and repeated calls agree.
  - `protection_error_fails_closed`
  - `unknown_protection_gets_standard`
- [ ] **Step 2: Run them.** `cargo test --test quest_enrollment_tests`. Expected: FAIL.
- [ ] **Step 3: Implement** as the spec's decisions 1 to 3 describe.
- [ ] **Step 4: Run them again.** Same command. Expected: PASS.
- [ ] **Step 5: Commit.** `git commit -m "feat(quests): enroll new accounts with holdout and protected schedules"`

### Task 5: Progress, reports and featuring use cases

**Files:**
- Create: `src/quests/progress.rs`, `src/quests/handlers.rs`, `tests/fixtures/quests/` (copied from divine-mobile `mobile/packages/quest_api_client/test/fixtures/`, with a `SOURCE.md` naming the commit)
- Test: `tests/quest_handler_tests.rs`

**Interfaces:**
- Consumes Tasks 1, 2 and 4.
- Produces:
  - `fn build_progress(account: &QuestAccount, schedule: &[ScheduleEntry], variant: Variant, completions: &[Completion], today: u8, now: DateTime<Utc>) -> serde_json::Value`
  - `async fn get_progress(deps, pubkey, tz, now) -> Result<Value, QuestError>`
  - `async fn post_report(deps, pubkey, body: &[u8], now) -> Result<Value, QuestError>`
  - `async fn put_featuring(deps, pubkey, body: &[u8], received_at: DateTime<Utc>) -> Result<(), QuestError>`
  - `enum QuestError { InvalidRequest, QuestLocked, DeadlinePassed, NotAppReportable, NotFinished, Unavailable }`, with `fn status(&self) -> u16` and `fn code(&self) -> &'static str`

- [ ] **Step 1: Write failing tests.**
  - `active_progress_matches_fixture_shape`: the key sets equal those of `progress_active.json` at the top level and per day.
  - `holdout_and_not_eligible_omit_days`
  - `completed_when_all_thirty_done_before_deadline`
  - `expired_after_deadline_with_open_days`
  - `report_marks_app_day_done_on_time`
  - `rereport_returns_200_unchanged`
  - `report_for_locked_day_is_409_quest_locked`
  - `report_after_deadline_is_410`
  - `report_for_public_quest_is_422`
  - `report_with_wrong_quest_id_is_400`
  - `protected_account_reporting_standard_id_is_400`
  - `report_body_with_extra_fields_is_400`
  - `featuring_before_finished_is_403`
  - `featuring_after_finished_saves_choice`
  - `days_done_under_a_previous_variant_keep_their_quest_id`
- [ ] **Step 2: Run them.** `cargo test --test quest_handler_tests`. Expected: FAIL.
- [ ] **Step 3: Implement.**
  - Status precedence: `not_eligible` and `holdout` come from the cohort. Otherwise `completed` if 30 completions, else `expired` if `now >= deadline`, else `active`.
  - `today` is omitted unless `active`.
  - Each day has `onTime: false` and `completedAt: null` unless done.
  - Reports validate in this order: body shape (400), day in 1 to 30 and quest id matches the assigned id (400), confirmation is `app` (422), deadline (410), unlocked (409).
- [ ] **Step 4: Run them again.** Same command. Expected: PASS.
- [ ] **Step 5: Commit.** `git commit -m "feat(quests): serve progress, app reports and featuring"`

### Task 6: Worker wiring and adapters

**Files:**
- Create: `src/quests/adapters.rs` (wasm only): `RelayEarliestEventLookup` and `StubAccountProtection`, which always answers `Unknown`
- Modify: `src/relay_client.rs` (add `async fn query(&self, filter: serde_json::Value, timeout: Duration) -> Result<Vec<SignedNostrEvent>, AppError>`, reusing the open, AUTH and message loop; it ends on `EOSE` or `CLOSED`), `src/worker_entry.rs`, `src/config.rs` (`quests_enabled`, `quest_holdout_percent`), `wrangler.toml` (`QUESTS_ENABLED = "false"`, `QUEST_HOLDOUT_PERCENT = "10"`), `README.md` (the quest routes, the kill switch, and applying `0010` before the merge)
- Test: `tests/config_tests.rs`, plus `tests/public_routes` if routing is classified there

- [ ] **Step 1: Write failing tests.**
  - `quests_disabled_by_default`
  - `holdout_percent_parses_and_rejects_over_100`
  - Route classification for the three quest paths with their methods: any other method gets 405, and an unknown sub-path gets 404.
- [ ] **Step 2: Run them.** `cargo test --test config_tests`. Expected: FAIL.
- [ ] **Step 3: Implement** the config, the routing and the adapters.
  - With `QUESTS_ENABLED != "true"`, quest routes return 404 before any D1 access.
  - Build the absolute URL for NIP-98 from `req.url()`.
  - Map a `QuestError` to the contract's error body.
  - `has_event_before` queries `{"authors":[pubkey],"until":<before>,"limit":1}`.
- [ ] **Step 4: Run them again.** `npm run check && npm run check:wasm`. Expected: PASS.
- [ ] **Step 5: Smoke test locally.**
  - `npm run d1:migrate:local`, then `npx wrangler dev --local --var QUESTS_ENABLED:true`.
  - Send a signed `GET /v1/quests/thirty-days/progress?tz=Europe/London`. Use a one-off script under `scripts/` that is not committed, or `node --input-type=module` with nostr-tools.
  - Expected: `200` with `status` `active` or `holdout`.
  - Then `curl` without auth. Expected: `401`.
- [ ] **Step 6: Commit.** `git commit -m "feat(quests): route quest endpoints behind QUESTS_ENABLED"`
