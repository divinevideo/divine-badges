# 30 Days of Divine quest service: foundation design

Tracks divinevideo/divine-badges#37. The product plan is divinevideo/divine-mobile#11624.

## Intent

New joiners get one small quest a day for 30 days. Finishing earns NIP-58 badges from this Worker's issuer key. This Worker already issues the Diviner awards, so the quest service lives here and shares the issuer key, the D1 database and the hourly cron.

The API is fixed by the contract in divinevideo/divine-mobile#11636:

- **Spec.** `mobile/docs/THIRTY_DAYS_OF_DIVINE_API.md`.
- **Example requests and responses.** `mobile/packages/quest_api_client/test/fixtures/`.

This design follows that contract. Where they differ, the contract wins.

## Scope of this slice

The service ships in three slices, each as its own PR against #37. This document covers the first. The referral endpoint is #38, a separate PR.

| Slice | Contents |
|---|---|
| **1. Foundation (this doc)** | Schema, the schedule as data, enrollment, the account's quest calendar, `GET /progress`, `POST /reports`, `PUT /featuring`, NIP-98 auth, holdout, the account-protection port, a kill switch |
| 2. Public quests | Checking public quests from relay events on each progress call and from the cron, plus counted targets and spam limits |
| 3. Awards | The five badge definitions and kind 8 awards, using the same "prepare and claim, then publish" flow as the Diviner awards |

After slice 1, public quests show as `open` but never become `done`, and `awards` is always `[]`. Everything stays behind the kill switch until slices 2 and 3 land and the scoped Keycast lookup replaces the stub.

## Goals

- Every response has the shape the contract and its example files define, and the tests prove it.
- Day arithmetic is correct across time zones, daylight-saving changes and a changed `tz`.
- No route or write can affect production until it is turned on deliberately.

## Non-goals

- The referral endpoint (#38).
- Featuring finishers in Explore (divine-mobile#11632).
- Measurement dashboards (divine-mobile#11633). This slice only records which accounts are in the holdout.

## Anti-goals

- Storing message content, recipients or group members. A report stores the quest id, the day and the time only.
- An endpoint that accepts an account in its path or body. The NIP-98 signer is the account.

## Decisions

Each of these is my call, and the reasons follow. Liz confirmed the first two on 2026-12-12.

1. **Who is new.** An account enrolls on its first `GET /progress`. It is eligible only if the relay holds no event by it older than 48 hours. An older account gets `not_eligible`, and that result is stored.
   - *Why:* nothing in Divine records an account's creation time for every kind of account. A user who brings their own key has no Keycast row. "No events older than 48 hours" approximates "new" using data every account has.
   - *Failure:* if the relay query fails, the request returns 503 and nothing is stored, so the next call tries again.
2. **Protected accounts.** These get the alternative quests. A port, `AccountProtection`, answers `Protected`, `NotProtected` or `Unknown`:
   - Until Keycast ships a scoped read endpoint (see #37), the only adapter is a stub that answers `Unknown`.
   - A lookup error is treated as `Protected`, i.e. fail closed.
   - `Unknown` (no Keycast row, or no adapter configured) is treated as `NotProtected`. That matches how the app gates DMs today. Liz confirmed this product decision.
   - Protection is re-checked on every progress call. A day already completed keeps the quest id it was completed under.
3. **Holdout.** An account is in the holdout when `sha256("quest-holdout:" + pubkey)` read as a number is below `QUEST_HOLDOUT_PERCENT` percent (default 10). The result is stored at enrollment, so it never changes.
4. **Days.** The join date is the local calendar date at enrollment in the enrollment `tz`.
   - `today = local_date_now(current tz) − join_date + 1`. It is stored as a running maximum so a day never re-locks, and capped at 45.
   - `deadline` is the start of local day 46 in the enrollment `tz`. It is computed once and never moves.
   - A completion is on time when it is before the local midnight after its day unlocked, in the zone that unlocked it, as the contract requires. The service records cutoffs in `quest_day_unlocks` when it advances the calendar. On a zone change it first records the days that already unlocked in the previous zone, including days the account has not fetched yet.
5. **Schedule.** The schedule lives in D1: `quest_schedule(day, variant, quest_id, confirmation, target, params_json)`, with variant `standard` or `protected`.
   - The migration seeds the draft list from divine-mobile#11626. That list isn't signed off yet; changing it later is an SQL update.
   - A row only for `standard` is used by both variants.
6. **Time zones.** Use `chrono-tz` for IANA zones. An unknown `tz` gets `400 invalid_request`. The plan checks that the worker bundle stays under the size limit with `chrono-tz` included.
7. **Kill switch.** `QUESTS_ENABLED` defaults to `"false"`. While it is off, every `/v1/quests/` route returns 404 before it reads the database.
8. **NIP-98.**
   - The event must be kind 27235, have a valid signature, and have a `created_at` within 60 seconds of now.
   - Its `u` tag must equal the full request URL, and its `method` tag the request method.
   - For POST and PUT, it must carry a `payload` tag equal to the sha256 of the body.
   - Any failure gets `401 unauthorized`.

9. **Featuring consent.** The v1 body has only `optIn`. D1 records the time of every withdrawal, even when the stored value was already false. A signature from a device 60 seconds ahead can still be accepted 60 seconds after its timestamp. D1 therefore accepts an opt-in only if the Worker received it more than 120 seconds after the latest withdrawal, or there has been no withdrawal. The comparison uses the server time of header verification, before reading the body or waiting for D1. The check and write are one SQL statement.
   - A conflicting opt-in returns `409 featuring_conflict`. The mobile client can treat this as an unknown error until it adds specific handling. It must obtain a new choice before sending a new opt-in.

## Data

The new migration is `0010_quests.sql`:

- `quest_accounts`: `pubkey` (primary key), `cohort` (`quest`, `holdout` or `not_eligible`), `tz`, `enroll_tz`, `join_date`, `joined_at`, `deadline`, `max_day`, `featuring_opt_in`, `featuring_withdrawn_at`, `created_at` and `updated_at`.
- `quest_schedule`: as described in decision 5.
- `quest_completions`: `pubkey`, `day`, `quest_id`, `source` (`app`, `public` or `referral`), `on_time`, `completed_at`. The primary key is `(pubkey, day)`, so a completion is written once.
- `quest_day_unlocks`: `pubkey`, `day`, `on_time_until`. Written once per day when it unlocks.

Retention has no expiry. The account table holds one row per account that opens the quest, including holdout and ineligible accounts. Those two cohorts use UTC for the unused calendar fields so the service does not retain their local zones. Completions and unlocks hold at most 30 rows per participating account. The schedule is a fixed seed.

**Production note.** The preview and production Workers share one D1 database, and the deploy workflow refuses to deploy while a migration is unapplied. Someone with D1 access has to apply `0010` before the merge that ships it.

## Testing

The pure logic is tested directly: calendar math, NIP-98 checks, holdout, and response building. The use cases are tested through in-memory fakes of the ports, in the style of `tests/use_case_tests.rs`.

The contract's example files are copied into `tests/fixtures/quests/`, with their source commit recorded. Response shapes are tested against them.
