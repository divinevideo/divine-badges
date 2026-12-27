# 2026 Year-End Showcase Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship a 2026 Year-End Showcase on `badges.divine.video/2026` with two official NIP-58 badges (`Diviner of the Year 2026` and `Top 10 Diviner 2026`), custom badge artwork, a reproducible ClickHouse snapshot, and an idempotent admin publish endpoint for Nostr, Discord, and `divine-engagement` push notifications.

**Architecture:** Embed a strictly validated JSON snapshot (`data/showcase_2026.json`) produced by a version-controlled ClickHouse query (`scripts/export-showcase-2026.sql`) into the Rust Cloudflare Worker. Serve `/2026` and static PNG badge artwork directly from the Worker, and expose an authenticated `POST /admin/publish-showcase-2026` route backed by an additive D1 table (`showcase_publications`) that publishes both NIP-58 badges, posts a Discord summary, and creates personalized + broadcast push campaigns idempotently.

**Tech Stack:** Rust (`worker`, `serde`, `serde_json`, `chrono`, `k256`, `url`), Cloudflare Workers + D1 SQLite, Nostr NIP-58 (`kind:30009`, `kind:8`), vanilla JS assets (`assets/app/views/`), Node.js test runner (`npm run test:js`).

**Spec:** `docs/superpowers/specs/2026-12-27-year-end-showcase-2026-design.md`

## Global Constraints

- Do not alter recurring Day/Week/Month award catalog, cron scheduling, or existing `award_runs` / `badge_definitions` behavior.
- All user-controlled strings rendered to HTML MUST be escaped (`&`, `<`, `>`, `"`, `'`), and external URLs MUST be validated (`https://` only for images; strict DNS label validation for `divine.video` creator subdomains; 64-char hex event IDs for video links).
- Never allow live publication (`POST /admin/publish-showcase-2026` without `?dry_run=1`) while `snapshot.status` is `"preview"`.
- Exclude all 10 pubkeys in `DIVINER_AWARD_EXCLUDED_PUBKEYS` plus Divine HQ (`c4a39f1291291d452405cd8ddd798c4a29a3858c52cd0d843f1f6852cf17682e`) from the showcase snapshot.
- `divine-engagement` automated campaigns (`POST /api/internal/campaigns`) MUST use `category: "engagement"`, `tap_target_type: "app_route"`, `holdout_basis_points: 0`, and RFC3339 `expires_at` (`"2027-01-08T00:00:00Z"`).
- Native checks (`npm run check`) and wasm check (`npm run check:wasm`) MUST pass; D1 migration `migrations/0009_showcase_publications.sql` MUST be additive (`CREATE TABLE`) and applied remotely before merging Worker code that depends on it.

## Review Focus

- **Live publish on preview snapshot:** Calling `publish_showcase_2026` with `dry_run = false` when `snapshot.status == Preview` must fail closed before calling relay, Discord, or engagement clients. (Tested in Task 7.)
- **Partial failure & idempotent retry:** When badge publication succeeds and Discord or push fails, retrying `publish_showcase_2026` must skip already-recorded Nostr/Discord steps and complete only remaining steps without double-awarding or double-posting. (Tested in Task 7.)
- **Hostile creator profile data:** Display names with `<script>`, `https://` URLs, control chars, or very long emoji strings, hostile `_@` NIP-05 domains, or `javascript:` picture URLs must be rejected at validation or safely escaped/sanitized within Discord's 2,000 UTF-16 limit. (Tested in Tasks 1, 3, 5, 6.)
- **Snapshot refresh mistakes on Jan 1:** A snapshot containing an excluded staff pubkey, Divine HQ, duplicate pubkeys, non-sequential ranks, or != 10 entries must fail `parse_and_validate_showcase_snapshot`. (Tested in Task 3.)
- **Unconfigured engagement credentials or missing `top_video`:** A creator with `top_video: None` renders cleanly without a broken link on `/2026`, and `engagement_api() == None` skips push steps cleanly without failing badge/Discord publication or recording push as sent. (Tested in Tasks 5, 7.)

---

### Task 1: Support `_@<handle>.divine.video` NIP-05 creator links

**Files:**
- Modify: `src/config.rs`
- Test: `tests/config_tests.rs`

**Interfaces:**
- Consumes: existing `creator_link_for_base(base_url: &str, nip05: Option<&str>, pubkey: &str) -> String` in `src/config.rs`.
- Produces: unchanged public signature `creator_link_for_base`, now also mapping `_@<valid-dns-label>.divine.video` (case-insensitive) to `https://<lowercase-label>.divine.video`.

- [ ] **Step 1: Write failing tests in `tests/config_tests.rs`**

Add tests asserting:
- `divine_subdomain_nip05_uses_divine_subdomain_link`: `creator_link_for_base("https://divine.video", Some("_@ImprovisingNate.DIVINE.VIDEO"), PUBKEY)` returns `"https://improvisingnate.divine.video"`.
- `unsafe_subdomain_nip05_values_fall_back_to_npub_link`: `_@a.b.divine.video`, `_@-bad.divine.video`, `_@bad-.divine.video`, `_@divine.video`, `bob@alice.divine.video`, `_@evil.example`, `_@has space.divine.video`, and `_@evil.divine.video/path` all return `NPUB_LINK`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test config_tests`
Expected: FAIL (`divine_subdomain_nip05_uses_divine_subdomain_link` gets `NPUB_LINK` instead of `https://improvisingnate.divine.video`).

- [ ] **Step 3: Extend `safe_divine_profile_link` in `src/config.rs`**

In `safe_divine_profile_link(nip05: Option<&str>) -> Option<String>`, extract the candidate DNS username from either:
- `(local_part, domain)` where `domain.eq_ignore_ascii_case("divine.video")` -> `local_part`, OR
- `(local_part, domain)` where `local_part == "_"` and `domain.to_ascii_lowercase().strip_suffix(".divine.video")` yields a single label without `.` -> that label.
Pass the candidate through the existing `is_valid_dns_username` and `Url::parse` round-trip verification.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --test config_tests`
Expected: PASS (all config tests green).

- [ ] **Step 5: Commit**

```bash
git add src/config.rs tests/config_tests.rs
git commit -m "feat(config): resolve _@handle.divine.video NIP-05 creator links"
```

---

### Task 2: 2026 showcase badge definitions, multi-recipient NIP-58 award builder, and client badge metadata

**Files:**
- Modify: `src/awards.rs`
- Modify: `src/nostr.rs`
- Modify: `assets/app/views/badge.js`
- Modify: `assets/app/views/profile.js`
- Test: `tests/awards_tests.rs`
- Test: `tests/nostr_tests.rs`

**Interfaces:**
- Consumes: `AwardDefinition` in `src/awards.rs`, `UnsignedNostrEvent` in `src/nostr.rs`.
- Produces:
  - `pub const DIVINER_OF_THE_YEAR_2026_AWARD: AwardDefinition` (`slug: "diviner_of_the_year_2026"`, `d_tag: "diviner-of-the-year-2026"`, `badge_name: "Diviner of the Year 2026"`, `description: "Awarded to the #1 active Divine creator of 2026."`) in `src/awards.rs`
  - `pub const TOP_10_DIVINER_2026_AWARD: AwardDefinition` (`slug: "top_10_diviner_2026"`, `d_tag: "top-10-diviner-2026"`, `badge_name: "Top 10 Diviner 2026"`, `description: "Awarded to the Top 10 active Divine creators of 2026."`) in `src/awards.rs`
  - `pub fn showcase_2026_awards() -> [AwardDefinition; 2]` in `src/awards.rs`
  - `pub fn build_multi_badge_award_tags(badge_coordinate: &str, winner_pubkeys: &[&str], period_key: &str) -> Result<Vec<Vec<String>>, String>` in `src/nostr.rs`
  - `pub fn build_multi_badge_award_event(badge_coordinate: &str, winner_pubkeys: &[&str], period_key: &str) -> Result<UnsignedNostrEvent, String>` in `src/nostr.rs`

- [ ] **Step 1: Write failing tests in `tests/awards_tests.rs` and `tests/nostr_tests.rs`**

In `tests/awards_tests.rs`:
- `showcase_2026_awards_are_separate_from_recurring_catalog`: asserts `award_catalog().len() == 3` (unchanged), `award_for_period_kind("year") == None`, and `showcase_2026_awards()` returns `[DIVINER_OF_THE_YEAR_2026_AWARD, TOP_10_DIVINER_2026_AWARD]` with the exact `slug`, `d_tag`, and `badge_name` values.

In `tests/nostr_tests.rs`:
- `multi_badge_award_event_preserves_order_and_deduplicates_pubkeys`: calls `build_multi_badge_award_event("30009:issuer:top-10-diviner-2026", &["pk1", "pk2", "pk1", "pk3"], "2026")` and asserts `kind == 8`, `content == ""`, and `tags == [["a", "30009:issuer:top-10-diviner-2026"], ["p", "pk1"], ["p", "pk2"], ["p", "pk3"], ["period", "2026"]]`.
- `multi_badge_award_event_rejects_empty_recipients`: asserts `build_multi_badge_award_event("30009:issuer:top-10-diviner-2026", &[], "2026").is_err()`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --test awards_tests --test nostr_tests`
Expected: FAIL (missing `showcase_2026_awards`, `build_multi_badge_award_event`).

- [ ] **Step 3: Implement badge definitions, multi-recipient builder, and JS `BADGE_META` entries**

1. Add `DIVINER_OF_THE_YEAR_2026_AWARD`, `TOP_10_DIVINER_2026_AWARD`, and `showcase_2026_awards()` to `src/awards.rs` without modifying `award_catalog()` or `award_for_period_kind()`.
2. Add `build_multi_badge_award_tags` and `build_multi_badge_award_event` to `src/nostr.rs` (reject empty slice or all-empty pubkeys; preserve first-seen order while deduplicating).
3. Add `"diviner-of-the-year-2026"` and `"top-10-diviner-2026"` entries to `BADGE_META` in `assets/app/views/badge.js` (`{ mark: "26", variant: "year", kind: "2026 Award" }` and `{ mark: "10", variant: "top10", kind: "2026 Top 10" }`) and `assets/app/views/profile.js` (`{ name: "Diviner of the Year 2026", emoji: "🏆" }` and `{ name: "Top 10 Diviner 2026", emoji: "★" }`).

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --test awards_tests --test nostr_tests && npm run test:js`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/awards.rs src/nostr.rs assets/app/views/badge.js assets/app/views/profile.js tests/awards_tests.rs tests/nostr_tests.rs
git commit -m "feat(awards): add 2026 showcase badge definitions and multi-recipient NIP-58 builder"
```

---

### Task 3: Frozen 2026 snapshot contract, validator, ClickHouse export script, and initial preview snapshot

**Files:**
- Create: `src/showcase_2026.rs`
- Create: `data/showcase_2026.json`
- Create: `scripts/export-showcase-2026.sql`
- Modify: `src/lib.rs` (export `pub mod showcase_2026;`)
- Test: `tests/showcase_2026_tests.rs`

**Interfaces:**
- Consumes: `AppError` (`src/error.rs`), `is_diviner_award_excluded_creator` (`src/eligibility.rs`), `k256::schnorr::VerifyingKey`, `url::Url`.
- Produces:
  - `pub const DIVINE_HQ_PUBKEY: &str = "c4a39f1291291d452405cd8ddd798c4a29a3858c52cd0d843f1f6852cf17682e";`
  - `pub const SHOWCASE_2026_KEY: &str = "2026";`
  - `pub const SHOWCASE_2026_COUNT: usize = 10;`
  - `pub enum ShowcaseStatus { Preview, Final }` (`#[serde(rename_all = "lowercase")]`)
  - `pub struct TopVideoHighlight { pub event_id: String, pub title: String }`
  - `pub struct ShowcaseCreator { pub rank: u8, pub pubkey: String, pub display_name: String, pub name: String, pub nip05: Option<String>, pub picture: String, pub score: f64, pub positive_reactors: u64, pub distinct_reposters: u64, pub distinct_commenters: u64, pub distinct_positive_engagers: u64, pub unique_viewers: u64, pub views: u64, pub loops: f64, pub videos_2026: u64, pub daily_wins: u64, pub weekly_wins: u64, pub monthly_wins: u64, pub top_video: Option<TopVideoHighlight> }`
  - `impl ShowcaseCreator { pub fn best_display_name(&self) -> String }`
  - `pub struct Showcase2026Snapshot { pub year: u16, pub status: ShowcaseStatus, pub as_of_utc: DateTime<Utc>, pub period_start_utc: DateTime<Utc>, pub period_end_utc: DateTime<Utc>, pub entries: Vec<ShowcaseCreator> }`
  - `impl Showcase2026Snapshot { pub fn winner(&self) -> &ShowcaseCreator }`
  - `pub fn parse_and_validate_showcase_snapshot(raw: &str) -> Result<Showcase2026Snapshot, AppError>`
  - `pub fn embedded_showcase_2026() -> Result<Showcase2026Snapshot, AppError>`

- [ ] **Step 1: Write failing tests in `tests/showcase_2026_tests.rs`**

Add tests asserting:
- `embedded_showcase_2026_snapshot_is_valid`: calls `embedded_showcase_2026().unwrap()`, asserts `year == 2026`, `entries.len() == 10`, ranks `1..=10`, and `winner().rank == 1`.
- `rejects_wrong_entry_count_and_non_sequential_ranks`: 9 entries or swapped ranks `[1, 3, 2, ...]` return `Err`.
- `rejects_duplicate_pubkeys`: duplicating rank 1's pubkey in rank 2 returns `Err`.
- `rejects_excluded_personnel_and_divine_hq_pubkeys`: substituting either `DIVINER_AWARD_EXCLUDED_PUBKEYS[0]` or `DIVINE_HQ_PUBKEY` into an entry returns `Err`.
- `rejects_invalid_pubkey_picture_url_and_top_video_id`: non-secp256k1/malformed pubkey, `picture: "javascript:alert(1)"` or `"http://insecure.example/a.png"`, `top_video.event_id: "not-hex"`, or `score: 101.0` / `NaN` each return `Err`.

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test showcase_2026_tests`
Expected: FAIL (module `showcase_2026` does not exist).

- [ ] **Step 3: Implement `src/showcase_2026.rs`, `scripts/export-showcase-2026.sql`, and initial `data/showcase_2026.json`**

1. Create `src/showcase_2026.rs` with the structs, validation rules (`year == 2026`, `period_start_utc < period_end_utc`, exact 10 entries ranked `1..=10`, valid 64-hex lowercase/ASCII-hex secp256k1 pubkeys, unique pubkeys, none excluded by `is_diviner_award_excluded_creator` or `DIVINE_HQ_PUBKEY`, `picture` empty or `https://` URL, `top_video.event_id` 64 ASCII hex chars when `Some`, finite `score` in `0.0..=100.0`, finite `loops >= 0.0`), and `include_str!("../data/showcase_2026.json")` in `embedded_showcase_2026()`. Export `pub mod showcase_2026;` in `src/lib.rs`.
2. Create `scripts/export-showcase-2026.sql`: reproducible ClickHouse query computing full-year 2026 positive-engagement percentiles, active-in-final-30-days gate, exclusion of the 10 staff pubkeys + `DIVINE_HQ_PUBKEY`, 2026 kind-8 Daily/Weekly/Monthly win counts, and each creator's top 2026 public video event ID & title.
3. Populate `data/showcase_2026.json` with `"status": "preview"` and `"as_of_utc": "2026-12-27T00:00:00Z"` using the real ClickHouse output for the current 2026 YTD Top 10 (with verified profiles, win counts, and top videos).

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --test showcase_2026_tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/lib.rs src/showcase_2026.rs data/showcase_2026.json scripts/export-showcase-2026.sql tests/showcase_2026_tests.rs
git commit -m "feat(showcase): add validated 2026 snapshot contract and export query"
```

---

### Task 4: Badge artwork assets and public route classification

**Files:**
- Create: `assets/badges/diviner-of-the-year-2026.png`
- Create: `assets/badges/top-10-diviner-2026.png`
- Modify: `src/public_routes.rs`
- Test: `tests/landing_page_tests.rs`

**Interfaces:**
- Consumes: `PublicRouteMatch` and `classify_public_route(path: &str) -> PublicRouteMatch` in `src/public_routes.rs`.
- Produces:
  - `PublicRouteMatch::Showcase2026` for `"/2026"`
  - `PublicRouteMatch::BadgeArtworkYear2026` for `"/badges/diviner-of-the-year-2026.png"`
  - `PublicRouteMatch::BadgeArtworkTop10_2026` for `"/badges/top-10-diviner-2026.png"`
  - `pub const YEAR_2026_BADGE_IMAGE_URL: &str = "https://badges.divine.video/badges/diviner-of-the-year-2026.png";` in `src/awards.rs`
  - `pub const TOP_10_2026_BADGE_IMAGE_URL: &str = "https://badges.divine.video/badges/top-10-diviner-2026.png";` in `src/awards.rs`

- [ ] **Step 1: Write failing route tests in `tests/landing_page_tests.rs`**

Add test `public_routes_classify_2026_showcase_and_badge_artwork` asserting:
- `classify_public_route("/2026") == PublicRouteMatch::Showcase2026`
- `classify_public_route("/badges/diviner-of-the-year-2026.png") == PublicRouteMatch::BadgeArtworkYear2026`
- `classify_public_route("/badges/top-10-diviner-2026.png") == PublicRouteMatch::BadgeArtworkTop10_2026`
- `classify_public_route("/2026/extra") == PublicRouteMatch::NotFound`

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test landing_page_tests`
Expected: FAIL (missing `PublicRouteMatch` variants).

- [ ] **Step 3: Generate crisp badge PNG assets and update `src/public_routes.rs` + `src/awards.rs`**

1. Generate two 512×512 PNG badge emblems in Divine's palette (`#07241B` background, `#27C58B` / `#FFF140` / `#FF7FAF` accents, crisp geometric trophy/star motif + `2026` / `TOP 10` mark) at `assets/badges/diviner-of-the-year-2026.png` and `assets/badges/top-10-diviner-2026.png` (keep each file small, < 64 KiB, valid PNG magic bytes).
2. Add the three `PublicRouteMatch` variants and exact match arms in `src/public_routes.rs`.
3. Add `YEAR_2026_BADGE_IMAGE_URL` and `TOP_10_2026_BADGE_IMAGE_URL` constants to `src/awards.rs`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --test landing_page_tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add assets/badges/diviner-of-the-year-2026.png assets/badges/top-10-diviner-2026.png src/public_routes.rs src/awards.rs tests/landing_page_tests.rs
git commit -m "feat(showcase): add 2026 badge artwork assets and public routes"
```

---

### Task 5: `/2026` celebration HTML renderer and `GET /` callout banner

**Files:**
- Create: `src/showcase_page.rs`
- Modify: `src/landing_page.rs`
- Modify: `src/lib.rs` (export `pub mod showcase_page;`)
- Test: `tests/showcase_page_tests.rs`
- Test: `tests/landing_page_tests.rs`

**Interfaces:**
- Consumes: `Showcase2026Snapshot`, `ShowcaseStatus`, `ShowcaseCreator` (`src/showcase_2026.rs`), `DIVINER_OF_THE_YEAR_2026_AWARD`, `TOP_10_DIVINER_2026_AWARD`, `YEAR_2026_BADGE_IMAGE_URL`, `TOP_10_2026_BADGE_IMAGE_URL` (`src/awards.rs`), `creator_link_for_base` (`src/config.rs`).
- Produces:
  - `pub fn render_showcase_2026_page(snapshot: &Showcase2026Snapshot, issuer_pubkey: Option<&str>, creator_base_url: &str) -> String` in `src/showcase_page.rs`

- [ ] **Step 1: Write failing tests in `tests/showcase_page_tests.rs` and `tests/landing_page_tests.rs`**

In `tests/showcase_page_tests.rs`:
- `renders_winner_hero_all_ten_creators_badge_links_and_methodology`: renders the embedded snapshot with `issuer_pubkey = Some("e21369e63b98f58de8aa171ec9794006eb0118891ae70895106d44525b718d2b")`, asserts HTML contains:
  - `<title>Diviner of the Year 2026 · Divine</title>`
  - winner display name, `#1` badge link `/b/30009:e21369e63b98f58de8aa171ec9794006eb0118891ae70895106d44525b718d2b:diviner-of-the-year-2026`
  - Top 10 badge CTA link `/b/30009:e21369e63b98f58de8aa171ec9794006eb0118891ae70895106d44525b718d2b:top-10-diviner-2026`
  - all 10 rank markers and creator links (`https://improvisingnate.divine.video`, etc.)
  - OG metadata referencing `https://badges.divine.video/badges/diviner-of-the-year-2026.png`.
- `preview_status_shows_preview_banner_and_final_hides_it`: asserts `"Preview"` / `"2027-01-01"` banner appears for `ShowcaseStatus::Preview` and does NOT appear for `ShowcaseStatus::Final`.
- `escapes_hostile_html_and_handles_missing_top_video_and_picture`: sets a creator's `display_name` to `<script>alert(1)</script>`, `picture` to `""`, and `top_video` to `None`; asserts output contains `&lt;script&gt;alert(1)&lt;/script&gt;`, contains NO raw `<script>`, renders initial placeholder, and omits any `/video/` link for that entry.

In `tests/landing_page_tests.rs`:
- `landing_page_links_to_2026_showcase`: asserts `render_page(&view)` contains `href="/2026"`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --test showcase_page_tests --test landing_page_tests`
Expected: FAIL (`showcase_page` missing, landing page has no `/2026` link).

- [ ] **Step 3: Implement `src/showcase_page.rs` and add `/2026` callout to `src/landing_page.rs`**

1. Build `src/showcase_page.rs` matching `src/landing_page.rs`'s design tokens (`--green`, `--dark`, `--mint`, `--off`, `--yellow`, `--pink`, `--violet`, `Bricolage Grotesque` + `Inter`), responsive layout, `prefers-reduced-motion`, strict HTML escaping, human-formatted numbers (comma separators), #1 hero spotlight, Top 10 grid/list with optional `https://divine.video/video/<event_id>` highlight link, "Follow all 10" badge CTA when `issuer_pubkey` is `Some`, preview banner when `status == Preview`, and methodology card. Export `pub mod showcase_page;` in `src/lib.rs`.
2. Add a clean callout link/pill to `href="/2026"` in `src/landing_page.rs` (in the hero or nav bar) without breaking any existing landing-page assertions.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --test showcase_page_tests --test landing_page_tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/lib.rs src/showcase_page.rs src/landing_page.rs tests/showcase_page_tests.rs tests/landing_page_tests.rs
git commit -m "feat(showcase): render /2026 celebration page and landing-page link"
```

---

### Task 6: Showcase Discord summary and `divine-engagement` push campaign builders

**Files:**
- Modify: `src/discord.rs`
- Modify: `src/engagement.rs`
- Test: `tests/discord_tests.rs`
- Test: `tests/engagement_tests.rs`

**Interfaces:**
- Consumes: `Showcase2026Snapshot`, `ShowcaseCreator` (`src/showcase_2026.rs`), `AutomatedCampaign`, `PersonalizedRecipient` (`src/engagement.rs`), `AppError` (`src/error.rs`).
- Produces:
  - `pub fn build_showcase_2026_discord_message(snapshot: &Showcase2026Snapshot, showcase_url: &str) -> Result<String, AppError>` in `src/discord.rs`
  - `pub const SHOWCASE_2026_PUSH_EXPIRES_AT: &str = "2027-01-08T00:00:00Z";` in `src/engagement.rs`
  - `pub fn showcase_2026_top10_campaign(snapshot: &Showcase2026Snapshot) -> AutomatedCampaign` in `src/engagement.rs`
  - `pub fn showcase_2026_broadcast_campaign(snapshot: &Showcase2026Snapshot) -> AutomatedCampaign` in `src/engagement.rs`

- [ ] **Step 1: Write failing tests in `tests/discord_tests.rs` and `tests/engagement_tests.rs`**

In `tests/discord_tests.rs`:
- `showcase_2026_discord_message_names_winner_lists_top_10_and_links_showcase`: asserts output mentions `"Diviner of the Year 2026"`, includes all 10 numbered entries (`1.` through `10.`), includes `https://badges.divine.video/2026`, and stays `<= 2_000` UTF-16 code units.
- `showcase_2026_discord_message_sanitizes_links_and_bounds_long_unicode_names`: gives all 10 creators 300-char emoji + `https://evil.example` display names, asserts result succeeds, strips `https://evil.example`, and stays `<= 2_000` UTF-16 code units with `showcase_url` intact.

In `tests/engagement_tests.rs`:
- `showcase_2026_top10_campaign_personalizes_winner_and_runners_up`: asserts:
  - `automation_key == "diviner-year-2026-top10"`
  - `category == "engagement"`, `segment_type == "explicit_pubkey_list"`, `tap_target_type == "app_route"`, `tap_target_value == "/me"`, `expires_at == "2027-01-08T00:00:00Z"`, `holdout_basis_points == 0`
  - `personalized_recipients.len() == 10`
  - rank 1 has title `Some("You're Diviner of the Year 2026!")` and body mentioning `#1` and `badges.divine.video/2026`
  - ranks 2..=10 have title `Some("You made the 2026 Top 10!")` and body mentioning their exact `#rank` and `badges.divine.video/2026`.
- `showcase_2026_broadcast_campaign_targets_opted_in_audience_and_winner_profile`: asserts:
  - `automation_key == "diviner-year-2026-broadcast"`
  - `segment_type == "opted_in_push_audience"`, `tap_target_type == "app_route"`, `tap_target_value == format!("/profile/{}", winner.pubkey)`, `expires_at == "2027-01-08T00:00:00Z"`, `personalized_recipients.is_empty()`
  - `body` includes the winner's name and `badges.divine.video/2026`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --test discord_tests --test engagement_tests`
Expected: FAIL (functions do not exist).

- [ ] **Step 3: Implement Discord builder in `src/discord.rs` and push builders in `src/engagement.rs`**

1. In `src/discord.rs`, implement `build_showcase_2026_discord_message` reusing `sanitized_display_name`, `bounded_display_name`, and `utf16_units` so each creator's display name is sanitized and per-line budgeted within the remaining UTF-16 allowance after reserving the header, winner receipt, rank numbers, and full `showcase_url`.
2. In `src/engagement.rs`, implement `showcase_2026_top10_campaign` and `showcase_2026_broadcast_campaign` using the exact field values tested above. Ensure `AutomatedCampaign` serializes cleanly to `divine-engagement`'s `automatedCampaignSchema`.

- [ ] **Step 4: Run tests to verify pass**

Run: `cargo test --test discord_tests --test engagement_tests`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/discord.rs src/engagement.rs tests/discord_tests.rs tests/engagement_tests.rs
git commit -m "feat(showcase): add 2026 Discord summary and engagement push builders"
```

---

### Task 7: Additive D1 migration, idempotent publish orchestrator, and Worker wiring

**Files:**
- Create: `migrations/0009_showcase_publications.sql`
- Create: `src/showcase_publish.rs`
- Modify: `src/lib.rs` (export `pub mod showcase_publish;`)
- Modify: `src/ports.rs` (add `ShowcaseRepository` trait and `publish_multi_award` method on `BadgePublisher`)
- Modify: `src/repository.rs` (SQL constants + D1 `ShowcaseRepository` impl)
- Modify: `src/relay_client.rs` (implement `publish_multi_award` on `WasmRelayClient`)
- Modify: `src/worker_entry.rs` (wire `GET /2026`, `GET /badges/*.png`, `POST /admin/publish-showcase-2026`)
- Test: `tests/repository_sql_tests.rs`
- Test: `tests/showcase_publish_tests.rs`
- Test: `tests/use_case_tests.rs` (update mock `BadgePublisher` impl for new trait method if required)

**Interfaces:**
- Consumes: `Showcase2026Snapshot`, `ShowcaseStatus`, `SHOWCASE_2026_KEY`, `embedded_showcase_2026` (`src/showcase_2026.rs`), `DIVINER_OF_THE_YEAR_2026_AWARD`, `TOP_10_DIVINER_2026_AWARD`, `YEAR_2026_BADGE_IMAGE_URL`, `TOP_10_2026_BADGE_IMAGE_URL` (`src/awards.rs`), `build_multi_badge_award_event` (`src/nostr.rs`), `build_showcase_2026_discord_message` (`src/discord.rs`), `showcase_2026_top10_campaign`, `showcase_2026_broadcast_campaign` (`src/engagement.rs`), `render_showcase_2026_page` (`src/showcase_page.rs`).
- Produces:
  - `pub struct ShowcasePublicationRecord` (fields: `showcase_key`, `year_definition_event_id`, `year_award_event_id`, `top10_definition_event_id`, `top10_award_event_id`, `discord_sent_at`, `winner_push_sent_at`, `broadcast_push_sent_at`)
  - `pub trait ShowcaseRepository` in `src/ports.rs` (`load_or_create_publication`, `record_year_definition`, `record_year_award`, `record_top10_definition`, `record_top10_award`, `record_discord_sent`, `record_winner_push_sent`, `record_broadcast_push_sent`)
  - `pub enum ShowcasePublishOutcome { DryRun(ShowcaseDryRunPreview), Published(ShowcasePublishReceipt) }` in `src/showcase_publish.rs`
  - `pub async fn publish_showcase_2026<R, P, D, M, C>(snapshot: &Showcase2026Snapshot, issuer_pubkey: &str, dry_run: bool, showcase_url: &str, engagement_enabled: bool, clock: &C, repository: &R, publisher: &P, discord: &D, campaigns: &M) -> Result<ShowcasePublishOutcome, AppError>` in `src/showcase_publish.rs` (derives `30009:{issuer_pubkey}:{d_tag}` so both dry-runs and partial-failure retries know the exact badge coordinates without re-publishing definitions)
  - HTTP routes in `src/worker_entry.rs`:
    - `GET /2026` -> `serve_showcase_2026(env)` (renders `render_showcase_2026_page`, `cache-control: no-store, max-age=0`)
    - `GET /badges/diviner-of-the-year-2026.png` & `GET /badges/top-10-diviner-2026.png` -> `image/png`, `cache-control: public, max-age=86400, immutable`
    - `POST /admin/publish-showcase-2026` -> Bearer `ADMIN_TOKEN` (constant-time eq), `?dry_run=1` support, HTTP 409 when live publish is attempted on a `Preview` snapshot, HTTP 200 JSON receipt on success.

- [ ] **Step 1: Write failing tests in `tests/repository_sql_tests.rs` and `tests/showcase_publish_tests.rs`**

In `tests/repository_sql_tests.rs`:
- `showcase_publications_sql_statements_target_expected_columns`: asserts SQL constants for `showcase_publications` upsert/select/update reference all 8 columns and key on `showcase_key`.

In `tests/showcase_publish_tests.rs`:
- `live_publish_rejects_preview_snapshot_before_any_side_effects`: passes a `Preview` snapshot with `dry_run = false`; asserts `Err`, zero relay calls, zero Discord calls, zero campaign calls.
- `dry_run_succeeds_on_preview_snapshot_with_zero_side_effects`: passes a `Preview` snapshot with `dry_run = true`; asserts `Ok(DryRun(preview))` containing both badge coordinates/d_tags, all 10 recipient pubkeys, Discord message, and both push campaigns, with zero side effects.
- `live_publish_on_final_snapshot_issues_badges_discord_and_pushes_idempotently`: runs once on `Final` snapshot -> asserts 2 definitions + 2 awards (1 single-recipient, 1 10-recipient) + 1 Discord message + 2 push campaigns; runs a second time against the same repository -> asserts `Ok(Published(_))` with ZERO additional relay, Discord, or campaign calls.
- `partial_failure_retry_only_runs_incomplete_steps`: injects a Discord error on run 1 -> asserts badges were recorded and Discord/push were not; clears Discord error and runs run 2 -> asserts badges are NOT republished, Discord posts once, and both push campaigns send once.
- `unconfigured_engagement_skips_push_without_marking_sent`: sets `engagement_enabled = false` -> asserts badges + Discord succeed, zero campaign calls occur, and `winner_push_sent_at` / `broadcast_push_sent_at` remain `None` (so enabling engagement later and re-running sends them).

- [ ] **Step 2: Run tests to verify they fail**

Run: `cargo test --test repository_sql_tests --test showcase_publish_tests`
Expected: FAIL (`showcase_publish` and SQL constants missing).

- [ ] **Step 3: Implement migration, traits, SQL/D1 impl, orchestrator, and Worker routes**

1. Create `migrations/0009_showcase_publications.sql` with `CREATE TABLE showcase_publications (...)`.
2. Add `ShowcasePublicationRecord`, `ShowcaseRepository`, and `BadgePublisher::publish_multi_award(&self, badge_coordinate: &str, winner_pubkeys: &[&str], period_key: &str) -> Result<String, AppError>` in `src/ports.rs` (and update test mocks in `tests/use_case_tests.rs` plus `WasmRelayClient` in `src/relay_client.rs`).
3. Add `showcase_publications` SQL constants and `#[cfg(target_arch = "wasm32")]` `ShowcaseRepository` impl on `D1AwardRepository` in `src/repository.rs`.
4. Implement `src/showcase_publish.rs` (`publish_showcase_2026`, `ShowcaseDryRunPreview`, `ShowcasePublishReceipt`) and export `pub mod showcase_publish;` in `src/lib.rs`.
5. Wire `GET /2026`, `GET /badges/diviner-of-the-year-2026.png`, `GET /badges/top-10-diviner-2026.png`, and `POST /admin/publish-showcase-2026` in `src/worker_entry.rs` (reusing `constant_time_eq` and `ADMIN_TOKEN` auth). For `GET /2026`, derive `issuer_pubkey` from `NOSTR_ISSUER_NSEC` when configured (falling back cleanly to `None` if absent so local dev without secret still renders `/2026`).

- [ ] **Step 4: Run full native, JS, and wasm validation**

Run: `npm run check && npm run check:wasm`
Expected: PASS (JS tests, `cargo fmt --check`, all Rust unit & integration tests, and `wasm32-unknown-unknown` build green).

- [ ] **Step 5: Commit**

```bash
git add migrations/0009_showcase_publications.sql src/lib.rs src/ports.rs src/repository.rs src/relay_client.rs src/showcase_publish.rs src/worker_entry.rs tests/repository_sql_tests.rs tests/showcase_publish_tests.rs tests/use_case_tests.rs
git commit -m "feat(showcase): add D1 publication state, idempotent publish route, and Worker wiring"
```

---

## Pre-Merge & Jan 1 Operational Checklist (Not Automated in CI)

- [ ] Apply additive migration remotely before merging: `npm run d1:migrate:remote && node scripts/check-remote-migrations.mjs`
- [ ] Verify preview deploy on `/2026`, `/badges/diviner-of-the-year-2026.png`, `/badges/top-10-diviner-2026.png`, and `POST /admin/publish-showcase-2026?dry_run=1`
- [ ] After `2027-01-01T00:00:00Z`: run `scripts/export-showcase-2026.sql`, update `data/showcase_2026.json` to `"status": "final"`, merge, verify deploy, run dry-run once, then `POST /admin/publish-showcase-2026`
- [ ] Optional: pin a "Best of 2026" list from the Top 10 creators in the Featured tab for the first week of January
