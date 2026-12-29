# Diviner Highlight Reels Design

**Date:** 2026-12-28
**Status:** Approved
**Branch:** `feat/diviner-highlight-reels` (stacked on `lookup-diviner-of-the-year-2026` / PR #40; follow-up PR after #40 merges)

## Intent & Why

Winning a Diviner award (Daily, Weekly, Monthly, or 2026 Top 10 / Diviner of the Year) should give the creator something they are proud to share on TikTok, Instagram Reels, X, Bluesky, and Nostr — celebrating real human creators and introducing their audience to Divine.

## Goals

- **Shareable reel pages** on `badges.divine.video` for every award win and every 2026 Top 10 creator:
  - `GET /reel/<award_slug>/<period_key>` for Daily (`diviner_of_the_day`), Weekly (`diviner_of_the_week`), and Monthly (`diviner_of_the_month`) winners (backed by D1 + `HistoricalAwardRepository`, respecting `DIVINER_AWARD_HIDDEN_PUBKEYS` and `CREATOR_ACCOUNT_MIGRATIONS`).
  - `GET /reel/2026/<rank>` (`1`..=`10`) for the 2026 Year-End Showcase Top 10, gated by the exact same `is_public_at(now)` midnight Jan 1, 2027 NZDT (`2026-12-31T11:00:00Z`) + `ADMIN_TOKEN` preview rule as `/2026`.
  - Vertical-first auto-advancing loop player (plays the creator's top 3 clips in sequence with clip pills, Prev/Next, progress bar, creator profile link, and "Watch on divine.video ↗").
  - Rich Open Graph + Twitter Card metadata (`og:title`, `og:description`, `og:image`, `og:video` when a compiled MP4 URL is present, `twitter:card`) so links unfurl cleanly on social platforms.
  - One-click **Share** button (Web Share API with clipboard copy fallback + visual confirmation) on every reel page, on every winner card on `/` and `/2026`, and inside the inline video player modal.
- **Downloadable stitched 9:16 MP4 highlight reels**:
  - A self-contained Node + `ffmpeg` + ImageMagick (`magick`) render CLI (`scripts/render-highlight-reel.mjs`) supporting `--input <reel.json>`, `--showcase-2026 [--rank <1..10>]`, and `--award <slug> --period <period_key>` (fetching directly from `GET /api/reels/<award_slug>/<period_key>`) to output a crisp 1080×1920 H.264/AAC MP4:
    - 2.0s Divine trophy intro card (rendered via `magick` to 1080×1920 PNG with the creator's circular avatar, award badge artwork PNG, yellow award pill, creator name, handle, and period label — works even when `ffmpeg` lacks `drawtext`/`libfreetype`)
    - Up to 3 clips normalized to 1080×1920 @ 30fps (letterboxed/padded on Divine dark `#07241B`, silent clips padded with `anullsrc` so audio concat never fails, each clip capped at 6.5s to keep reels snappy ~18–22s) with a subtle corner watermark PNG pill (`<Award Title> · divine.video`) composited via `ffmpeg` `overlay`
    - 2.0s `divine.video` outro card
    - Snappy 0.35s `xfade` + `acrossfade` transitions between intro → clips → outro (falling back to straight concat when a segment is too short)
  - Optional BUD-02 Blossom upload step (`--upload`, PUT to `https://media.divine.video/upload` with signed kind-24242 auth, never hardcoding secrets).
  - Compiled MP4 URLs stored in `data/showcase_2026.json` (`reel_mp4_url`) for the 2026 Top 10 and in an optional D1 column (`migrations/0010_award_reel_mp4_url.sql`, `award_runs.reel_mp4_url TEXT`) for Daily/Weekly/Monthly awards, writable via an `ADMIN_TOKEN`-authenticated `POST /admin/awards/<award_slug>/<period_key>/reel-mp4` endpoint. When present, the reel page renders a **Download reel (MP4)** button and emits `og:video` / `og:video:type` tags.
  - Automated GitHub Actions workflow (`.github/workflows/render-highlight-reels.yml`, scheduled + `workflow_dispatch`) that renders and uploads new Daily/Weekly/Monthly reels and posts `reel_mp4_url` back to D1.

## Non-Goals & Anti-Goals

- **No video transcoding inside Cloudflare Workers** (CPU/memory limits prohibit `ffmpeg` in wasm; rendering stays in the CLI / off-Worker job).
- **No leaking 2026 winners before launch** (`/reel/2026/<rank>` must return `404` with `Cache-Control: no-store, max-age=0` publicly until `2026-12-31T11:00:00Z` + `status == final`, matching `/2026`).
- **No exposing hidden creators** (`/reel/<award>/<period>` returns `404` when the winning pubkey is in `DIVINER_AWARD_HIDDEN_PUBKEYS`).
- **No mixing into PR #40** (built on stacked branch `feat/diviner-highlight-reels` so PR #40 merges cleanly first).

## Approaches Considered

1. **Web-only reel pages (no MP4 download):** Fast to build, works for link-sharing on X/Bluesky, but creators on TikTok and Instagram Reels need a native MP4 file to upload.
2. **Browser-side canvas/MediaRecorder stitching:** Zero infra, but Safari/iOS MediaRecorder produces inconsistent WebM/MP4 containers, cannot reliably capture cross-origin audio tracks, and stalls on mobile.
3. **Shareable Worker reel pages + off-Worker `ffmpeg` 9:16 MP4 renderer (Chosen):** Instant shareable pages for 100% of past and future winners (including launch-day Nov 13, 2025 backfill) with zero render lag, plus broadcast-quality 1080×1920 H.264/AAC MP4 reels ready for native upload to TikTok/IG/Shorts/X.

## Constraints

- Preserve existing Rust/Wasm Worker patterns, `npm run check` (`test:js` + `cargo fmt --check` + `cargo test --lib --tests`), and `npm run check:wasm`.
- Validate every external URL (`https://` for images/media/MP4, `http(s)://` for watch/profile links) and escape all HTML; use safe DOM creation (`createElement`/`textContent`, never `innerHTML`) in client JS.
- Never commit secrets, Nostr keys, or private credentials; `scripts/render-highlight-reel.mjs` reads signing keys only from environment variables when `--upload` is passed.
- Public copy and commit history stay clean of moderation commentary or sensitive external identities.
