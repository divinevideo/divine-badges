# 2026 Year-End Showcase Design

## Intent & Why

With four days left in 2026, Divine does not yet have an automated yearly award: `divine-badges` only schedules Day, Week, and Month awards, Funnelcake's `GET /api/awards/diviner-candidates` rejects year-long windows, and `nostr.diviner_daily_engagement` only starts on `2026-08-02`. Rather than rushing a full-year ClickHouse backfill and cron migration before January 1, we want to ship a memorable, verifiable **2026 Year-End Showcase** celebrating **Diviner of the Year 2026** (#1) and the **Top 10 Diviners of 2026** right as 2026 closes.

## Goals

- Celebrate the #1 creator (**Diviner of the Year 2026**) and the full **Top 10 active community creators of 2026** using the same positive-engagement philosophy as Divine's daily/weekly/monthly awards (real people reacting, commenting, and reposting; active in the final 30 days of 2026; Divine personnel and Divine HQ excluded).
- Issue two real NIP-58 badges from the official `badges.divine.video` issuer on January 1, 2027 UTC:
  - `diviner-of-the-year-2026` — **Diviner of the Year 2026** (awarded to #1).
  - `top-10-diviner-2026` — **Top 10 Diviner 2026** (one multi-recipient `kind:8` award to all 10, enabling one-click **Follow all awardees** on `/b/30009:<issuer>:top-10-diviner-2026`).
- Serve a dedicated public celebration page at `GET /2026` on `badges.divine.video` (with a callout banner on `GET /`) showing #1, the Top 10 cards, their 2026 highlights (videos made, positive reactors, commenters, reposters, unique viewers, 2026 Diviner badge tallies, and top video links), and direct links to both NIP-58 badge pages.
- Provide an authenticated, idempotent publish trigger (`POST /admin/publish-showcase-2026`) that publishes the Nostr badges, posts a summary announcement to Discord, and creates personalized Top 10 + broadcast push campaigns via `divine-engagement`.
- Support building, testing, and previewing everything before January 1 using a clearly marked `"preview"` snapshot while strictly refusing live publication until the snapshot is `"final"`.

## Non-Goals & Anti-Goals

- **Non-goal:** Automated recurring annual cron scheduling or Funnelcake `/api/awards/diviner-candidates` year-range support (deferred to a clean January follow-up for 2027).
- **Non-goal:** Modifying `divine-engagement` or `divine-mobile` to ship this showcase; push campaigns use `divine-engagement`'s existing `POST /api/internal/campaigns` contract as-is.
- **Anti-goal:** Accidentally publishing preview winners before `2026-12-31T11:00:00Z` (midnight `2027-01-01 00:00 NZDT`), double-awarding badges or double-posting Discord/push on retry, or awarding Divine staff / Divine HQ / inactive archived Vine accounts.

## Approaches Considered

1. **Full automated annual award (Funnelcake backfill + API year window + badges cron):** Requires backfilling `nostr.diviner_daily_engagement` for Jan–Jul 2026, adding calendar-year validation to Funnelcake, migrating `divine-badges` periods/awards, and still wouldn't produce a Top 10 badge or dedicated `/2026` showcase page. Too risky across two repos with 4 days left.
2. **Manual badges via `/new` UI + static blog post:** Fast, but bypasses the official `badges.divine.video` issuer key (unless signed manually offline), has no interactive `/2026` showcase on `badges.divine.video`, and has no automated push/Discord receipt.
3. **Frozen snapshot + dedicated `/2026` page + idempotent admin publish endpoint (Chosen):** Keeps all work inside `divine-badges`. A version-controlled ClickHouse query produces a reproducible JSON snapshot (`data/showcase_2026.json`) embedded in the Worker. The Worker serves `/2026` and badge artwork PNGs directly, and `POST /admin/publish-showcase-2026` uses the existing issuer signer, Discord client, `divine-engagement` client, and an additive D1 table for exact per-step idempotency.

## Design

### 1. Frozen 2026 Snapshot & Reproducible Query

- **`scripts/export-showcase-2026.sql`**: Read-only ClickHouse query computing 2026 (`2026-01-01T00:00:00Z` to `2026-12-31T11:00:00Z`, i.e. midnight `2027-01-01 00:00 NZDT`) positive-engagement percentile scores across raw `nostr.relay_events_by_kind_time` (kinds 6, 7, 16, 1111 using the exact 12 positive reaction symbols) and `nostr.creator_daily_stats`, requiring at least one eligible non-archived video published in the final 30 days (`period_end - 30 days` to `period_end`), excluding all 10 pubkeys in `DIVINER_AWARD_EXCLUDED_PUBKEYS` plus Divine HQ (`c4a39f1291291d452405cd8ddd798c4a29a3858c52cd0d843f1f6852cf17682e`). Also joins 2026 Daily/Weekly/Monthly kind-8 win counts and each creator's top 3 2026 public videos with thumbnails.
- **`data/showcase_2026.json`**: Embedded via `include_str!` into `src/showcase_2026.rs`. Fields:
  - `year`: `2026`
  - `status`: `"preview"` or `"final"`
  - `as_of_utc`: RFC3339 UTC timestamp of the export boundary (e.g. `"2026-12-27T00:00:00Z"` for preview, `"2026-12-31T11:00:00Z"` for final)
  - `period_start_utc`: `"2026-01-01T00:00:00Z"`
  - `period_end_utc`: `"2026-12-31T11:00:00Z"` (midnight `2027-01-01 00:00 NZDT`, UTC+13)
  - `entries`: exactly 10 `ShowcaseCreator` objects ranked `1..=10`, each with `rank`, `pubkey`, `display_name`, `name`, `nip05`, `picture`, `score`, `positive_reactors`, `distinct_reposters`, `distinct_commenters`, `distinct_positive_engagers`, `unique_viewers`, `views`, `loops`, `videos_2026`, `daily_wins`, `weekly_wins`, `monthly_wins`, and optional `top_video` (`{ event_id, title }`).
- **Validation**: `parse_and_validate_showcase_snapshot` enforces `year == 2026`, exact 10 entries ranked `1..=10`, valid 64-char hex secp256k1 pubkeys, unique pubkeys, no excluded personnel or Divine HQ pubkeys, finite non-negative `score` (`0.0..=100.0`) and `loops`, valid RFC3339 timestamps, `https://` URLs for `picture` when non-empty, and valid 64-char hex `top_video.event_id` when present.

### 2. Two Official NIP-58 Badges & Static Artwork

- Defined via `showcase_2026_awards()` in `src/awards.rs` (kept separate from `award_catalog()` so the hourly cron never touches them):
  - Slug `diviner_of_the_year_2026`, `d` tag `diviner-of-the-year-2026`, name `"Diviner of the Year 2026"`, description `"Awarded to the #1 active Divine creator of 2026."`
  - Slug `top_10_diviner_2026`, `d` tag `top-10-diviner-2026`, name `"Top 10 Diviner 2026"`, description `"Awarded to the Top 10 active Divine creators of 2026."`
- Multi-recipient award helper `build_multi_badge_award_tags` / `build_multi_badge_award_event` in `src/nostr.rs` produces `kind:8` with `["a", coord]`, one `["p", pk]` per unique pubkey in rank order, and `["period", "2026"]`.
- Static PNG badge artwork committed under `assets/badges/diviner-of-the-year-2026.png` and `assets/badges/top-10-diviner-2026.png`, served from the Worker at `/badges/diviner-of-the-year-2026.png` and `/badges/top-10-diviner-2026.png` (`image/png`, `cache-control: public, max-age=86400, immutable`). Badge definitions use `https://badges.divine.video/badges/<d_tag>.png` for both `image` and `thumb`.
- Update `BADGE_META` in `assets/app/views/badge.js` and `assets/app/views/profile.js` so both 2026 badges render with year-end labels on badge and profile views.

### 3. `/2026` Celebration Page & Landing Page Callout

- **`GET /2026` & badge PNGs visibility gate**: Public access to `/2026`, `/badges/diviner-of-the-year-2026.png`, `/badges/top-10-diviner-2026.png`, and the `/2026` callout on `GET /` opens only once `snapshot.status == Final && now >= 2026-12-31T11:00:00Z` (midnight `2027-01-01 00:00 NZDT`). Before that boundary, unauthenticated requests return `404 Not Found` (`cache-control: no-store, max-age=0`) and `GET /` hides the `/2026` callout. Operators can still preview `/2026` and the badge PNGs privately with `Authorization: Bearer <ADMIN_TOKEN>` (`cache-control: private, no-store, max-age=0`, `vary: authorization`).
- **`GET /2026`** (`src/showcase_page.rs`, routed via `PublicRouteMatch::Showcase2026`):
  - Uses the existing Divine visual language (`Bricolage Grotesque` + `Inter`, `#07241B` / `#27C58B` / `#FFF140` / `#FF7FAF`).
  - When `status == Preview` (in admin preview), shows a clear banner noting preview data through `as_of_utc` and that final results lock on January 1, 2027 UTC.
  - Spotlights **#1 Diviner of the Year 2026** in a hero card with avatar, display name, creator profile link, 2026 stats, award tally, a 3-video thumbnail reel of their top 2026 videos, and link to `/b/30009:<issuer>:diviner-of-the-year-2026`.
  - Lists all **Top 10** creators (#1–#10) with avatar (or initial placeholder), rank stamp, creator profile link, positive-engagement stats, videos made in 2026, Diviner award tally, and a 3-video thumbnail reel linking directly to `https://divine.video/video/<event_id>`.
  - Includes a prominent CTA linking to `/b/30009:<issuer>:top-10-diviner-2026` ("View Top 10 badge & follow all 10 →") so logged-in users can follow the cohort in one click.
  - All creator names, titles, URLs, and attributes are HTML-escaped.
- **Period top-video thumbnails on `GET /` (`src/landing_page.rs`, `src/divine_api.rs`, `src/period.rs`)**: Each Diviner of the Day / Week / Month card on `GET /` fetches up to 50 recent videos for that creator before the period end via the author-scoped endpoint (`GET /api/users/<pubkey>/videos?sort=recent&before=<end>&limit=50&view=compact`), verifies `pubkey` matches the winner, and picks up to 3 top engaged videos from that period (topping up from the 30-day eligibility window when fewer than 3 videos were published inside that exact period) to render clickable 9:16 portrait thumbnails inside the card. Per-row fetches are best-effort with a 4s timeout covering both request and body read so `/` degrades cleanly if upstream is slow.
- **Creator links (`src/config.rs`)**: Extend `safe_divine_profile_link` so both `handle@divine.video` and `_@handle.divine.video` resolve to `https://<handle>.divine.video` under the same strict DNS label validation and URL round-trip checks.
- **Landing page callout (`src/landing_page.rs`)**: Add a compact `/2026` banner in the hero/top of `GET /` linking to `/2026`.

### 4. Idempotent Publish Endpoint, Discord & Push Notifications

- **Additive D1 migration (`migrations/0009_showcase_publications.sql`)**:
  - Creates `showcase_publications (showcase_key TEXT PRIMARY KEY, year_definition_event_id TEXT, prepared_year_award_event TEXT, year_award_event_id TEXT, top10_definition_event_id TEXT, prepared_top10_award_event TEXT, top10_award_event_id TEXT, discord_sent_at TEXT, winner_push_sent_at TEXT, broadcast_push_sent_at TEXT, updated_at TEXT NOT NULL)`.
- **Admin route (`POST /admin/publish-showcase-2026`)**:
  - Authenticated with `Authorization: Bearer <ADMIN_TOKEN>` (constant-time comparison, matching `POST /admin/publish-profile`).
  - Supports `?dry_run=1`: validates the snapshot and returns HTTP 200 JSON containing the exact badge definitions/award tags, Discord message, and push campaign payloads without executing side effects or mutating D1.
  - Refuses live execution (`dry_run == false`) with HTTP 409 if `snapshot.status != Final`.
  - Executes steps idempotently against `showcase_publications`:
    1. Publish `diviner-of-the-year-2026` `kind:30009` definition (if `year_definition_event_id IS NULL`) and `kind:8` award to #1 (if `year_award_event_id IS NULL`).
    2. Publish `top-10-diviner-2026` `kind:30009` definition (if `top10_definition_event_id IS NULL`) and single multi-recipient `kind:8` award to all 10 (if `top10_award_event_id IS NULL`).
    3. Post celebratory Discord summary (if `discord_sent_at IS NULL`) via `DiscordClient`, respecting Discord's 2,000 UTF-16 code unit limit and sanitizing display names.
    4. If `config.engagement_api().is_some()`:
       - Send personalized Top 10 push campaign (`automationKey: "diviner-year-2026-top10"`, `segmentType: "explicit_pubkey_list"`, `tapTargetType: "app_route"`, `tapTargetValue: "/following/new"`, `expiresAt: "2027-01-08T00:00:00Z"`, custom title/body for #1 vs #2–#10) if `winner_push_sent_at IS NULL`.
       - Send broadcast push campaign (`automationKey: "diviner-year-2026-broadcast"`, `segmentType: "opted_in_push_audience"`, `tapTargetType: "app_route"`, `tapTargetValue: "/profile/<winner1_pubkey>"`, `expiresAt: "2027-01-08T00:00:00Z"`) if `broadcast_push_sent_at IS NULL`.
       - Note: `divine-engagement`'s live `validCampaignTarget` only allows `/following/new` for `app_route` (and remaps `/profile/<64-hex>` to `creator_profile`); copy references `badges.divine.video/2026` while tapping routes cleanly inside the app.
       - If `config.engagement_api()` is `None`, push steps are skipped cleanly and NOT recorded as sent.

## Jan 1 Rollout Runbook

1. Before merging this PR: apply `migrations/0009_showcase_publications.sql` to remote D1 (`npm run d1:migrate:remote && node scripts/check-remote-migrations.mjs`).
2. Merge PR with `"status": "preview"` snapshot so `/2026` and artwork are live and dry-run verified (`POST /admin/publish-showcase-2026?dry_run=1`).
3. After `2026-12-31T11:00:00Z` (midnight `2027-01-01 00:00 NZDT`): run `scripts/export-showcase-2026.sql` against production ClickHouse, update `data/showcase_2026.json` with final 2026 numbers and `"status": "final"`, `"as_of_utc": "2026-12-31T11:00:00Z"`, merge & verify deploy.
4. Run `POST /admin/publish-showcase-2026?dry_run=1` to inspect final payloads, then `POST /admin/publish-showcase-2026` to issue both NIP-58 badges, post to Discord, and schedule both push campaigns.
5. Optional (out-of-repo): pin a curated "Best of 2026" list from the Top 10 creators in the Featured tab for the first week of January.

## Constraints & Verification

- Native checks (`npm run check`: JS tests, `cargo fmt --check`, `cargo test --lib --tests`) and wasm check (`npm run check:wasm`) must pass.
- No secrets, credentials, or private data committed to the repo.
- Keep existing recurring Day/Week/Month award logic and tests unaffected.
