# Diviner Highlight Reels Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give every Diviner award winner (Daily, Weekly, Monthly, and 2026 Top 10) a shareable highlight reel page with social OG previews + native Share/Copy controls, plus a reproducible 9:16 MP4 highlight reel renderer (`ffmpeg` + ImageMagick) with optional Blossom upload and one-click MP4 download.

**Architecture:** The Cloudflare Worker adds read-only reel routes (`/reel/<award_slug>/<period_key>` and `/reel/2026/<rank>`) backed by D1 + `HistoricalAwardRepository` + `Showcase2026Snapshot`, rendering an auto-advancing vertical loop player (`assets/app/views/reel.js`) and rich OG/Twitter tags. An additive D1 migration (`0010_award_reel_mp4_url.sql`) and optional `reel_mp4_url` field on `ShowcaseCreator` attach stitched MP4 downloads rendered by a standalone Node + `ffmpeg` + `magick` CLI (`scripts/render-highlight-reel.mjs`).

**Tech Stack:** Rust (`worker`, `serde`, `chrono`, `url`), Cloudflare D1, Vanilla ES modules (`assets/app/views/`), Node.js (`node:test`), `ffmpeg` / `ffprobe`, ImageMagick (`magick`).

**Spec:** `docs/superpowers/specs/2026-12-28-diviner-highlight-reels-design.md`

## Global Constraints

- Stacked branch `feat/diviner-highlight-reels` off PR #40 (`6db9c38`); do not modify `lookup-diviner-of-the-year-2026`.
- `/reel/2026/<rank>` MUST return HTTP `404` (`cache-control: no-store, max-age=0`) publicly until `snapshot.is_public_at(now)` (`status == final` and `now >= 2026-12-31T11:00:00Z`), with `Authorization: Bearer <ADMIN_TOKEN>` private preview bypass (`cache-control: private, no-store, max-age=0`, `vary: authorization`).
- `/reel/<award_slug>/<period_key>` MUST return HTTP `404` for unknown slugs, invalid period keys, missing runs, or runs whose `winner_pubkey` is in `DIVINER_AWARD_HIDDEN_PUBKEYS`; migrated accounts in `CREATOR_ACCOUNT_MIGRATIONS` MUST render with their active profile/avatar/link and active-account video fallback.
- All image, thumbnail, and MP4 URLs MUST pass strict HTTPS validation (no whitespace, control chars, or credentials); all watch/profile URLs MUST pass HTTP(S) validation; all rendered HTML MUST escape user strings; all client JS DOM construction MUST use `createElement`/`textContent` (never `innerHTML`).
- `scripts/render-highlight-reel.mjs` MUST NOT rely on `ffmpeg`'s `drawtext` filter (not compiled in Homebrew `ffmpeg 9.1`); intro/outro bumpers MUST be rendered via `magick` to 1080×1920 PNGs, and clips without an audio stream MUST be padded with `anullsrc` so `concat` never fails.
- Every task must keep `npm run check` (`test:js` + `cargo fmt --check` + `cargo test --lib --tests`) and `npm run check:wasm` green.

## Review Focus

1. **Pre-launch `/reel/2026/<rank>` leak or out-of-range rank (`0`, `11`, `abc`)**: `/reel/2026/1` before `2026-12-31T11:00:00Z` (or while `preview`) must return `404` publicly and `200` only with valid `ADMIN_TOKEN`; `/reel/2026/0` and `/reel/2026/11` must classify as `NotFound`. Pinned in Tasks 1 and 3.
2. **Hidden creator or deleted/migrated creator on `/reel/<award>/<period>`**: Requesting `/reel/diviner_of_the_month/2026-07` (hidden pubkey) must return `404`, while `/reel/diviner_of_the_month/2026-06` (migrated old `imrdavis`) must render `𝖎𝖒𝖗𝖉𝖆𝖛𝖎𝖎𝖘 💀` with `https://imrdaviis.divine.video` and active-account videos. Pinned in Task 2.
3. **Hostile titles, non-HTTPS `reel_mp4_url`, or 0 playable clips on a reel page**: `javascript:` `reel_mp4_url` must be rejected by snapshot validation and omitted from `<meta property="og:video">` and the Download button; a winner with 0 videos must still render a valid shareable trophy card page without broken `<video>` elements. Pinned in Tasks 2, 3, and 4.
4. **Silent source clips or mismatched aspect ratios/frame rates in `ffmpeg` stitching**: Mixing a silent 720×1280 24fps clip with a 1080×1920 60fps audio clip must still produce a valid 1080×1920 30fps H.264/AAC MP4 without `ffmpeg` failing on missing audio streams. Pinned in Task 6.
5. **Share button fallback when `navigator.share` is unavailable (desktop browsers)**: Clicking Share on desktop without `navigator.share` must copy the canonical reel URL via `navigator.clipboard.writeText` and show temporary `"Link copied!"` feedback without throwing. Pinned in Task 4 and Task 5.

---

### Task 1: Schema, Data Model, and Public Route Classification for Highlight Reels

**Files:**
- Create: `migrations/0010_award_reel_mp4_url.sql`
- Modify: `src/models.rs`
- Modify: `src/repository.rs`
- Modify: `src/showcase_2026.rs`
- Modify: `src/public_routes.rs`
- Test: `tests/repository_sql_tests.rs`, `tests/showcase_2026_tests.rs`, `tests/landing_page_tests.rs`

**Interfaces:**
- Produces:
  - `AwardRun.reel_mp4_url: Option<String>` (nullable D1 column `award_runs.reel_mp4_url TEXT`)
  - `AwardRepository::load_completed_run_for_period(&self, award_slug: &str, period_key: &str) -> Result<Option<AwardRun>, AppError>` (implemented on `D1AwardRepository`, `HistoricalAwardRepository`, and test stubs)
  - `ShowcaseCreator.reel_mp4_url: String` (`#[serde(default)]`, validated HTTPS when non-empty)
  - `PublicRouteMatch::AwardReelPage` matching `/reel/{diviner_of_the_day|diviner_of_the_week|diviner_of_the_month}/<period_key>`
  - `PublicRouteMatch::Showcase2026ReelPage(u8)` matching `/reel/2026/<1..=10>`
  - `PublicAppAsset::ViewsReelJs` matching `/app/views/reel.js`

- [ ] **Step 1: Write failing tests for route classification, `reel_mp4_url` validation, and migration SQL**
  - In `tests/landing_page_tests.rs`: add `classify_public_route_matches_highlight_reel_routes` asserting:
    - `/reel/diviner_of_the_day/2026-12-26` -> `PublicRouteMatch::AwardReelPage`
    - `/reel/diviner_of_the_week/2026-W51` -> `PublicRouteMatch::AwardReelPage`
    - `/reel/diviner_of_the_month/2026-11` -> `PublicRouteMatch::AwardReelPage`
    - `/reel/2026/1` -> `PublicRouteMatch::Showcase2026ReelPage(1)`
    - `/reel/2026/10` -> `PublicRouteMatch::Showcase2026ReelPage(10)`
    - `/reel/2026/0`, `/reel/2026/11`, `/reel/2026/abc`, `/reel/unknown/2026-12-26`, `/reel/diviner_of_the_day/` -> `PublicRouteMatch::NotFound`
    - `/app/views/reel.js` -> `PublicRouteMatch::AppAsset(PublicAppAsset::ViewsReelJs)`
  - In `tests/showcase_2026_tests.rs`: assert `reel_mp4_url` accepts empty or valid `https://...` and rejects `javascript:alert(1)` and `http://...`.
  - In `tests/repository_sql_tests.rs`: assert `migrations/0010_award_reel_mp4_url.sql` adds `reel_mp4_url TEXT` and `SELECT_COMPLETED_RUN_BY_PERIOD_SQL` selects `reel_mp4_url`.

- [ ] **Step 2: Run tests to verify they fail**
  - Run: `cargo test --test landing_page_tests --test showcase_2026_tests --test repository_sql_tests`
  - Expected: FAIL (missing variants/fields/migration).

- [ ] **Step 3: Implement migration, model/repository fields, snapshot validation, and route matching**
  - Create `migrations/0010_award_reel_mp4_url.sql`: `ALTER TABLE award_runs ADD COLUMN reel_mp4_url TEXT;`
  - Add `pub reel_mp4_url: Option<String>` to `AwardRun` (default `None` in `AwardRun::pending`).
  - Add `load_completed_run_for_period` to `AwardRepository`, `D1AwardRepository` (including `reel_mp4_url` in `SELECT_RECENT_COMPLETED_RUNS_SQL` and new `SELECT_COMPLETED_RUN_BY_PERIOD_SQL`), `HistoricalAwardRepository` (checks D1 first, falls back to `historical_runs_for_slug`), and test fake repositories.
  - Add `#[serde(default)] pub reel_mp4_url: String` to `ShowcaseCreator` and validate via `validate_https_image_url`.
  - Add `AwardReelPage`, `Showcase2026ReelPage(u8)`, and `ViewsReelJs` to `src/public_routes.rs` (and export `parse_award_reel_path(path: &str) -> Option<(&str, &str)>`).

- [ ] **Step 4: Run tests to verify they pass**
  - Run: `cargo fmt --check && cargo test --lib --tests && npm run check:wasm`
  - Expected: PASS.

- [ ] **Step 5: Commit**
  - `git add migrations/0010_award_reel_mp4_url.sql src/models.rs src/ports.rs src/repository.rs src/historical_awards.rs src/showcase_2026.rs src/public_routes.rs tests/`
  - `git commit -m "feat(reels): add reel_mp4_url schema, period lookup, and reel route classification"`

---

### Task 2: Highlight Reel View Builder & HTML/OG Renderer (`src/reel_page.rs`)

**Files:**
- Create: `src/reel_page.rs`
- Modify: `src/lib.rs`
- Test: `tests/reel_page_tests.rs`

**Interfaces:**
- Consumes:
  - `AwardRepository::load_completed_run_for_period`
  - `PeriodTopVideosClient::top_videos_for_period`
  - `is_diviner_award_hidden_creator`, `migrated_creator_account` (`src/eligibility.rs`)
  - `period_bounds_for_key` (`src/period.rs`)
  - `Showcase2026Snapshot`, `ShowcaseCreator` (`src/showcase_2026.rs`)
  - `AwardVideoThumb` (`src/landing_page.rs`)
- Produces:
  - `pub struct HighlightReelView` (award title, award slug, period label, creator name, creator picture, creator profile URL, reel canonical URL, badge URL, optional `reel_mp4_url`, `videos: Vec<AwardVideoThumb>`, preview flag)
  - `pub async fn build_award_reel_view<R: AwardRepository, V: PeriodTopVideosClient>(repository: &R, videos: &V, award_slug: &str, period_key: &str, creator_base_url: &str, public_base_url: &str) -> Result<Option<HighlightReelView>, AppError>`
  - `pub fn build_showcase_2026_reel_view(snapshot: &Showcase2026Snapshot, rank: u8, creator_base_url: &str, public_base_url: &str, issuer_pubkey: Option<&str>) -> Option<HighlightReelView>`
  - `pub fn render_reel_page(view: &HighlightReelView) -> String`

- [ ] **Step 1: Write failing tests in `tests/reel_page_tests.rs`**
  - `award_reel_hides_hidden_pubkeys_and_remaps_migrated_creator_with_active_fallback_videos`: asserts hidden pubkey returns `Ok(None)`, migrated old `imrdavis` `2026-06` returns `Some(view)` with `𝖎𝖒𝖗𝖉𝖆𝖛𝖎𝖎𝖘 💀`, `https://imrdaviis.divine.video`, and fallback active-account video.
  - `showcase_2026_reel_builds_rank_1_and_rank_10_with_correct_titles_and_rejects_invalid_rank`: asserts rank 1 uses `Diviner of the Year 2026`, rank 10 uses `#10 · Top 10 Diviner of 2026`, rank 0 / 11 return `None`.
  - `render_reel_page_emits_og_tags_download_button_and_escapes_hostile_copy`: asserts `og:title`, `og:description`, `og:image`, `og:url`, `og:video` + `Download reel (MP4)` link when `reel_mp4_url` is safe HTTPS, omits `og:video` and download button when `reel_mp4_url` is `None` or `javascript:`, renders `.reel-share-btn`, `<script type="module" src="/app/views/reel.js">`, and handles `videos: vec![]` cleanly without `<video>`.

- [ ] **Step 2: Run tests to verify they fail**
  - Run: `cargo test --test reel_page_tests`
  - Expected: FAIL (`reel_page` module missing).

- [ ] **Step 3: Implement `src/reel_page.rs` and export in `src/lib.rs`**
  - Implement `build_award_reel_view` (validates slug + `period_bounds_for_key`, checks hidden pubkey, applies `migrated_creator_account`, fetches top 3 period videos with migrated fallback).
  - Implement `build_showcase_2026_reel_view`.
  - Implement `render_reel_page` with Divine's dark-green + yellow/mint/pink visual system: vertical 9:16 video stage, clip switcher pills (`1`, `2`, `3`), auto-advance toggle, creator trophy header, **Share reel** button (`data-share-url`, `data-share-title`), **Download reel (MP4)** button (when `reel_mp4_url` is valid HTTPS), **Open on divine.video ↗** link, and complete OG + Twitter Card `<meta>` tags.

- [ ] **Step 4: Run tests to verify they pass**
  - Run: `cargo fmt --check && cargo test --test reel_page_tests`
  - Expected: PASS.

- [ ] **Step 5: Commit**
  - `git add src/lib.rs src/reel_page.rs tests/reel_page_tests.rs`
  - `git commit -m "feat(reels): add highlight reel view builders and shareable HTML/OG renderer"`

---

### Task 3: Worker Routing & Gating for `/reel/<award>/<period>`, `/reel/2026/<rank>`, and `/app/views/reel.js`

**Files:**
- Create: `assets/app/views/reel.js` (initial stub or full implementation in Task 4 — create minimal module here if needed, OR implement Task 4 before Task 3; better: implement `assets/app/views/reel.js` in Task 3 alongside tests? Keep Task 3 strictly Worker wiring after Task 4 creates `assets/app/views/reel.js`, OR swap Tasks 3 and 4 so `include_str!("../assets/app/views/reel.js")` compiles cleanly on first try!)
  - Let's order cleanly: **Task 3 = Client Reel Player & Share Controller (`assets/app/views/reel.js`)**, **Task 4 = Worker Route Wiring & Launch Gating (`src/worker_entry.rs`)**, **Task 5 = Share Reel Buttons on `/`, `/2026`, and Inline Video Modal**.

*(Revised Task 3 — Client Reel Player & Share Controller)*

**Files:**
- Create: `assets/app/views/reel.js`
- Create: `assets/app/views/reel.test.js`

**Interfaces:**
- Produces:
  - `initReelPlayer(doc, nav)` in `assets/app/views/reel.js`:
    - Reads playable clip buttons (`.reel-clip-btn[data-media-url]`) and advances the `<video class="reel-stage-player">` on click, `ended` (auto-advancing through clips 1 -> 2 -> 3 -> 1), and `ArrowLeft`/`ArrowRight` keys.
    - Wires `.reel-share-btn` to call `navigator.share({ title, text, url })` when available, falling back to `navigator.clipboard.writeText(url)` and temporary `"Link copied!"` confirmation text.
  - Pure exported helpers `shareReel({ title, text, url }, nav)` and `advanceIndex(current, delta, total)` for direct Node unit testing.

- [ ] **Step 1: Write failing tests in `assets/app/views/reel.test.js`**
  - Test `shareReel` uses `nav.share` when present and handles `AbortError` silently.
  - Test `shareReel` falls back to `nav.clipboard.writeText(url)` when `nav.share` is missing and returns `"copied"`.
  - Test `initReelPlayer` loads clip 0 into `<video>`, switches clips on button click / `ended` event (wrapping from last clip back to 0), updates title + "Open on divine.video ↗" href, and rejects non-HTTPS `data-media-url`.

- [ ] **Step 2: Run JS test to verify it fails**
  - Run: `node --test assets/app/views/reel.test.js`
  - Expected: FAIL (`reel.js` missing).

- [ ] **Step 3: Implement `assets/app/views/reel.js`**
  - Safe URL validation (`isSafeHttpsUrl`, `isSafeHttpUrl`), safe DOM updates (`textContent`/`setAttribute`), auto-advancing clip loop (if only 1 clip, sets `video.loop = true`; if 2–3 clips, advances on `ended` event), keyboard `ArrowLeft`/`ArrowRight`, and Share/Copy handler with `if (typeof document !== "undefined")` auto-init guard.

- [ ] **Step 4: Run JS tests to verify they pass**
  - Run: `npm run test:js`
  - Expected: PASS.

- [ ] **Step 5: Commit**
  - `git add assets/app/views/reel.js assets/app/views/reel.test.js`
  - `git commit -m "feat(reels): add interactive reel player and share/copy controller"`

---

### Task 4: Worker Wiring, Reel JSON API, Admin Writeback & Launch-Gate Enforcement (`src/worker_entry.rs`)

**Files:**
- Modify: `src/public_routes.rs`
- Modify: `src/ports.rs`
- Modify: `src/repository.rs`
- Modify: `src/historical_awards.rs`
- Modify: `src/worker_entry.rs`
- Test: `tests/reel_page_tests.rs`, `tests/landing_page_tests.rs`, `tests/repository_sql_tests.rs`, `tests/use_case_tests.rs`

**Interfaces:**
- Consumes:
  - `PublicRouteMatch::{AwardReelPage, Showcase2026ReelPage}`, `parse_award_reel_path`
  - `build_award_reel_view`, `build_showcase_2026_reel_view`, `render_reel_page` (`HighlightReelView` derives `Serialize`)
  - `HistoricalAwardRepository`, `embedded_showcase_2026`, `is_authorized_admin`
- Produces:
  - `PublicAppAsset::ViewsReelJs` matching `/app/views/reel.js`
  - `PublicRouteMatch::AwardReelApi` matching `/api/reels/<award_slug>/<period_key>` (plus `parse_award_reel_api_path`)
  - `AwardRepository::record_reel_mp4_url(&self, award_slug: &str, period_key: &str, reel_mp4_url: &str) -> Result<bool, AppError>` (`UPDATE award_runs SET reel_mp4_url = ?1, updated_at = ?2 WHERE award_slug = ?3 AND period_key = ?4 AND status = 'completed'`)
  - `POST /admin/awards/<award_slug>/<period_key>/reel-mp4` (requires `Authorization: Bearer <ADMIN_TOKEN>`, validates `{"reel_mp4_url": "https://..."}` strictly, persists to D1, returns `200` JSON or `404` if completed run not found)

- [ ] **Step 1: Add pure gate/URL/API/SQL helper tests**
  - In `tests/landing_page_tests.rs`: assert `/app/views/reel.js` -> `PublicAppAsset::ViewsReelJs`, `/api/reels/diviner_of_the_day/2026-12-26` -> `PublicRouteMatch::AwardReelApi`, and invalid slugs/paths -> `NotFound`.
  - In `tests/reel_page_tests.rs`: assert `parse_award_reel_api_path` and `parse_admin_award_reel_mp4_path` extract `(slug, period_key)` cleanly and reject traversal/unknown slugs; assert `validate_reel_mp4_url` accepts valid HTTPS and rejects `http:`, `javascript:`, whitespace, credentials; assert `showcase_2026_reel_is_public` matches `snapshot.is_public_at(now)`.
  - In `tests/repository_sql_tests.rs`: assert `UPDATE_AWARD_REEL_MP4_URL_SQL` updates `reel_mp4_url` scoped to `award_slug`, `period_key`, and `status = 'completed'`.

- [ ] **Step 2: Wire routes and D1 writeback**
  - Add `PublicAppAsset::ViewsReelJs`, `PublicRouteMatch::AwardReelApi`, `parse_award_reel_api_path`, and `parse_admin_award_reel_mp4_path` in `src/public_routes.rs`.
  - Add `record_reel_mp4_url` to `AwardRepository`, `D1AwardRepository`, `HistoricalAwardRepository`, and test stubs; derive `Serialize` on `HighlightReelView`.
  - Wire `AwardReelPage`, `AwardReelApi`, `Showcase2026ReelPage(rank)`, `ViewsReelJs`, and `POST /admin/awards/<slug>/<period>/reel-mp4` in `src/worker_entry.rs` (keeping strict `is_public_at` + `is_authorized_admin` gating on `/reel/2026/<rank>` and `is_authorized_admin` on the admin POST).

- [ ] **Step 3: Run full check + wasm build**
  - Run: `cargo fmt --check && npm run check && npm run check:wasm`
  - Expected: PASS.

- [ ] **Step 4: Commit**
  - `git add src/ tests/`
  - `git commit -m "feat(reels): wire reel pages, reel JSON API, admin MP4 writeback, and 2026 launch gate"`

---

### Task 5: Share Reel Links & Share Buttons on `/`, `/2026`, and Inline Video Modal

**Files:**
- Modify: `src/landing_page.rs`
- Modify: `src/showcase_page.rs`
- Modify: `assets/app/views/landing.js`
- Test: `tests/landing_page_tests.rs`, `tests/showcase_page_tests.rs`, `assets/app/views/landing.test.js`

**Interfaces:**
- Consumes:
  - Award reel paths `/reel/<award_slug>/<period_key>` and `/reel/2026/<rank>`
- Produces:
  - Subtle **"Reel & share ↗"** link on every winner card on `/` (both SSR and dynamically loaded via `landing.js`), on the #1 spotlight + each Top 10 card on `/2026`, and a **"Share reel"** button inside the inline video modal footer.

- [ ] **Step 1: Write failing tests**
  - In `tests/landing_page_tests.rs`: assert `render_page` includes `href="/reel/diviner_of_the_day/2026-04-12"` on Daily winner cards and `data-reel-url="/reel/diviner_of_the_week/2026-W51"` on playable `.thumb-card` elements.
  - In `tests/showcase_page_tests.rs`: assert `render_showcase_2026_page` includes `href="/reel/2026/1"` and `href="/reel/2026/10"` and `data-reel-url="/reel/2026/1"`.
  - In `assets/app/views/landing.test.js`: assert `buildWinnerElement` adds the reel link `/reel/<slug>/<period_key>` and `openVideoModal` renders the reel share link when `reelUrl` is present.

- [ ] **Step 2: Run tests to verify they fail**
  - Run: `npm run test:js && cargo test --test landing_page_tests --test showcase_page_tests`
  - Expected: FAIL.

- [ ] **Step 3: Update `src/landing_page.rs`, `src/showcase_page.rs`, and `assets/app/views/landing.js`**
  - Render `<a class="reel-pill-link" href="/reel/{slug}/{period_key}">Share reel →</a>` in `render_entry` (when `slug` is non-empty) and in `buildWinnerElement` (passing `awardSlug`), and `<a class="profile-link" href="/reel/2026/{rank}">Share reel →</a>` on `/2026` spotlight & cards.
  - Attach `data-reel-url` to `.thumb-card` and `.reel-card` so the inline video modal includes a **"Share reel"** link right next to **"Open on divine.video ↗"**.

- [ ] **Step 4: Run full check + wasm build**
  - Run: `cargo fmt --check && npm run check && npm run check:wasm`
  - Expected: PASS.

- [ ] **Step 5: Commit**
  - `git add src/landing_page.rs src/showcase_page.rs assets/app/views/landing.js assets/app/views/landing.test.js tests/landing_page_tests.rs tests/showcase_page_tests.rs`
  - `git commit -m "feat(reels): add Share reel links across landing page, 2026 showcase, and video modal"`

---

### Task 6: 9:16 Stitched MP4 Highlight Reel Renderer + Automated Workflow

**Files:**
- Create: `scripts/render-highlight-reel.mjs`
- Create: `tests/render_highlight_reel.test.js`
- Create: `.github/workflows/render-highlight-reels.yml`
- Modify: `README.md` (document reel rendering, fetch-by-period, optional Blossom upload, and automated workflow)

**Interfaces:**
- Consumes:
  - `GET /api/reels/<award_slug>/<period_key>` and `POST /admin/awards/<award_slug>/<period_key>/reel-mp4` (Task 4)
  - `data/showcase_2026.json` and `assets/badges/*.png` / `assets/avatar.png`
- Produces:
  - CLI:
    - `node scripts/render-highlight-reel.mjs --input <reel.json> --output <out.mp4>`
    - `node scripts/render-highlight-reel.mjs --showcase-2026 [--rank <1..10>] --out-dir <dir>`
    - `node scripts/render-highlight-reel.mjs --award <slug> --period <period_key> --output <out.mp4> [--badges-base https://badges.divine.video]`
    - Optional `--upload` (BUD-02 `PUT https://media.divine.video/upload` with env `NOSTR_ISSUER_NSEC`) and `--writeback` (POSTs the Blossom URL to `POST /admin/awards/<slug>/<period>/reel-mp4` with env `ADMIN_TOKEN`).
  - Exported testable helpers:
    - `buildIntroMagickArgs({ awardTitle, periodLabel, creatorName, handle, avatarPath, badgePath, outPng })`
    - `buildWatermarkMagickArgs({ awardTitle, outPng })`
    - `buildOutroMagickArgs({ handle, reelUrl, badgePath, outPng })`
    - `buildClipNormalizeArgs({ inputPath, watermarkPng, outputPath, hasAudio, maxDurationSec })`
    - `buildXfadeConcatArgs({ segmentSpecs, outputPath, transitionSec })`
    - `renderReelFromLocalClips({ spec, clipPaths, avatarPath, badgePath, outputPath, workDir })`
  - `.github/workflows/render-highlight-reels.yml`: scheduled daily + `workflow_dispatch` (with optional `award_slug` / `period_key` inputs) installing `ffmpeg` + `imagemagick`, rendering and uploading any recent award missing `reel_mp4_url`, and writing `reel_mp4_url` back via `ADMIN_TOKEN` (skipping cleanly when secrets are absent).

- [ ] **Step 1: Write failing tests in `tests/render_highlight_reel.test.js`**
  - Test argument builders: verify 1080×1920 geometry, circular avatar & badge compositing args on intro card, watermark PNG overlay filter on clip normalization, `anullsrc` added when `hasAudio === false`, `xfade` + `acrossfade` filter graph across multi-segment chains (and straight concat fallback for single/short segments), `aac` 48kHz stereo + `libx264` `yuv420p` `+faststart` flags, and safe argv-array execution (never shell interpolation).
  - Test workflow structure (`.github/workflows/render-highlight-reels.yml` parses cleanly, runs on `schedule` and `workflow_dispatch`, uses `scripts/render-highlight-reel.mjs`, guards secrets).
  - Integration test (runs when `ffmpeg` and `magick` are on `PATH`): generate two tiny synthetic local test MP4s (one silent 720×1280 24fps, one 1080×1920 30fps with sine-wave audio) plus a synthetic local avatar PNG, run `renderReelFromLocalClips`, and assert via `ffprobe` that the output MP4 exists, has `1080x1920` `h264` video stream + `aac` audio stream, and expected duration with transitions!

- [ ] **Step 2: Run JS test to verify it fails**
  - Run: `node --test tests/render_highlight_reel.test.js`
  - Expected: FAIL (`scripts/render-highlight-reel.mjs` missing).

- [ ] **Step 3: Implement `scripts/render-highlight-reel.mjs`, `.github/workflows/render-highlight-reels.yml`, and `README.md` docs**
  - Use `execFileSync` exclusively (never `exec` / shell strings).
  - Render 1080×1920 Divine-branded intro PNG (dark green `#07241B`, circular avatar if provided, local badge artwork PNG, yellow award pill, creator name, handle, period), transparent watermark pill PNG (`<Award Title> · divine.video`), and outro PNG (`divine.video` + reel URL) via `magick`.
  - Normalize every clip to 1080×1920 @ 30fps with watermark `overlay`, `6.5s` cap, and `anullsrc` fallback for silent clips.
  - Stitch intro → clips → outro with 0.35s `xfade` + `acrossfade` transitions (`-movflags +faststart`).
  - Support `--input`, `--showcase-2026`, `--award` + `--period`, `--upload` (BUD-02 Blossom PUT), and `--writeback` (`POST /admin/awards/<slug>/<period>/reel-mp4`).

- [ ] **Step 4: Run full test suite**
  - Run: `npm run check && npm run check:wasm`
  - Expected: PASS (including the live `ffmpeg` + `magick` + `ffprobe` MP4 synthesis test!).

- [ ] **Step 5: Commit**
  - `git add scripts/render-highlight-reel.mjs tests/render_highlight_reel.test.js .github/workflows/render-highlight-reels.yml README.md`
  - `git commit -m "feat(reels): add 9:16 MP4 highlight reel renderer and automated workflow"`

---

## Self-Review Checklist (Completed)

- **Spec coverage:** Every goal in `docs/superpowers/specs/2026-12-28-diviner-highlight-reels-design.md` maps directly to Tasks 1–6 (routes + schema/migration in Task 1, reel HTML/OG/download renderer in Task 2, interactive auto-advancing player + share/copy controller in Task 3, gated Worker routing in Task 4, Share reel entry points across `/`, `/2026`, and modal in Task 5, and `ffmpeg` + `magick` 9:16 MP4 stitching CLI + Blossom upload in Task 6).
- **Step clarity:** Every task names exact file paths, function signatures, test assertions, and verification commands.
- **Type consistency:** `AwardRun.reel_mp4_url`, `ShowcaseCreator.reel_mp4_url`, `PublicRouteMatch::AwardReelPage`, `PublicRouteMatch::Showcase2026ReelPage(u8)`, `PublicAppAsset::ViewsReelJs`, `build_award_reel_view`, `build_showcase_2026_reel_view`, and `render_reel_page` match across all tasks.
- **Review Focus:** All 5 failure modes are explicitly pinned to tests in Tasks 1–6.
