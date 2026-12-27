# Day-one replay check

This isolated check covers two different ways a retry could count twice.

- The SQLite test runs the quest migration in memory. It writes the public
  day-one completion from the contract fixture twice using the Worker’s insert
  statement. The first write adds one row and the second adds zero.
- The optional mobile test runs the Dart providers, client, and repository
  with an in-memory HTTP client and test doubles for platform services.
  It swaps the app-confirmed message quest into day one in memory so two
  concurrent actions exercise the reporting path. The public schedule stays
  unchanged in a separate control. No messages are sent.

From the badges repo root, run the storage check with Python 3 and SQLite 3.24+
or run both checks with a local mobile checkout and Dart SDK.

```sh
python3 tests/quest_day_one/run.py
python3 tests/quest_day_one/run.py --mobile ../divine-mobile
```

The mobile checkout needs commit `636837ed4710f490dc234d9107b676494cc337c3`
and an already resolved mobile workspace. The runner reads the source with
Git and the dependency locations from `mobile/.dart_tool/package_config.json`.
It builds a temporary package map and uses the standalone Dart SDK.
Pass `--dart` with the path to the SDK executable if it is outside PATH.
The flag override applies to one test process only.

| Two actions per case | Mobile flag on | Mobile flag off |
| --- | --- | --- |
| Active, app-confirmed fixture | One report, one completed day | No effects |
| Ineligible, unknown progress status, or holdout | Progress read only, zero reports | No effects |
| Public profile quest | Stays open, zero reports | No effects |

The disabled cases check client creation, time-zone resolution, signing,
HTTP requests, detached reports and cache writes. The Worker is never started.

## Remaining contract

The public fixture starts after verification. The service still needs a rule
for which indexed profile event qualifies and how its timestamp relates to
enrollment. Replay that same event twice through the verifier when it exists.
Expect one credited day for an eligible account, zero for excluded or
unresolved enrollment, and no reads or writes with the service disabled.

Unknown progress status is separate from age protection. The current account
protection stub returns unknown, which selects the standard schedule.
This check makes no assertion that an unknown age excludes an account.
