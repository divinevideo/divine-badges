# Divine Badges

A Rust Cloudflare Worker that awards Divine's automated creator badges. Every hour it checks for closed award periods, reads Divine's positive-engagement ranking, and publishes a NIP-58 badge award to Nostr — Diviner of the Day, Week, and Month. The same Worker also hosts a public badge client at `badges.divine.video` where any signed-in Divine user can browse, create, and award their own badges.

## Features

- **Diviner awards.** A scheduled tick issues three fixed awards — Diviner of the Day, Diviner of the Week, and Diviner of the Month — to the top-ranked active community creator by positive engagement for each closed period.
- **NIP-58 badges.** Awards are real Nostr badge events: a badge definition (`kind:30009`) published once by the issuer, and a badge award (`kind:8`) published to each winner. Winners are announced to a Discord webhook.
- **Eligibility check.** The Worker walks the top candidates in leaderboard order and skips Divine personnel and creators who have not published a video in the last 30 days, so a badge only lands on an active community creator.
- **Public landing page.** `GET /` renders recent Diviner award history from D1, linking each winner to their Divine creator page.
- **Self-serve badge client.** Any logged-in Divine user can create their own badges (`kind:30009`) and award them (`kind:8`) through `/new`, `/me`, and `/b/:coord`. `/me` shows accepted, awarded, and created tabs; badge owners can edit a definition at `/b/:coord/edit` (the `d` identifier is preserved so the event stays replaceable).
- **Relay-aware reads and writes.** Reads discover NIP-65 relay lists (`kind:10002`) from badge authors, profile authors, and the viewer, plus the seed Divine relay. Writes publish to the viewer's discovered write relays plus the Divine relay and any local overrides from `/relays`. Partial publish failures are surfaced rather than hidden.
- **Blossom media uploads.** Badge artwork uploads go through Blossom on `media.divine.video` via the authenticated signer.
- **Shareable identifiers.** Share and copy links use canonical `naddr` identifiers (NIP-19); raw `kind:pubkey:d` coordinate URLs still resolve for backwards compatibility.
- **Contact-list follow.** On a badge detail page, a signed-in viewer can publish a `kind:3` update that adds the awardees to their follow list while preserving existing follows.
- **Safe Markdown.** Badge descriptions render a small safe Markdown subset (paragraphs, line breaks, bold, inline code, and `http(s)` links).

## Architecture

The Worker has two entry points, both defined in `src/worker_entry.rs`:

- **Scheduled (`scheduled`)** — driven by the cron trigger. On each tick the Worker computes which periods just closed (`src/period.rs`): the previous day always, the previous ISO week when the tick lands on a Monday, and the previous month when the tick lands on the 1st. For each closed period it:
  1. seeds the badge definition in D1 and records a pending award run;
  2. fetches 20 ranked receipts from the Divine API (`GET /api/awards/diviner-candidates?start=…&end=…&limit=20`), excludes the ten documented Divine personnel accounts, and selects the first eligible creator while preserving upstream order;
  3. publishes the badge definition (`kind:30009`) once, then the badge award (`kind:8`) to the Divine relay;
  4. announces the winner to Discord and marks the run completed.
- **Fetch (`fetch`)** — serves the public landing page, the badge client pages and their JS assets, a `/healthz` check, the issuer avatar and `/pubkey`, and a bearer-authenticated `POST /admin/publish-profile` route that republishes the issuer's `kind:0` profile.

State lives in **D1** (`src/repository.rs`, schema under `migrations/`). Two tables back the award flow: `badge_definitions` holds each award's published definition event id and coordinate, and `award_runs` records one row per award per period with a status state machine (`pending`, `awarded`, `completed`, plus failure and Discord-retry states). A unique index on `(award_slug, period_key)` makes ticks idempotent, so a rerun after a partial failure resumes rather than double-awarding — for example, a completed award whose Discord announcement failed is retried without re-issuing the badge.

The award-tick logic itself (`src/use_cases.rs`) is written against port traits (`src/ports.rs`), so candidate ranking, relay, Discord, and repository access are all injectable and unit-tested under `tests/` on the native target; the wasm build wires in the real Cloudflare-backed clients.

## Getting started

Prerequisites: a recent Rust toolchain, Node.js 22.12 or newer with `npm` (the minimum the locked Wrangler requires), and the `worker-build` binary.

```bash
npm install
cargo install worker-build --version 0.8.1 --locked
```

Create and migrate the D1 database:

```bash
npm run d1:create           # then copy the returned database_id into wrangler.toml
npm run d1:migrate:local    # apply migrations to the local database
```

Run the Worker locally (uses `--remote` so it talks to real bindings):

```bash
npm run dev
```

Before deploying, run the native and wasm checks:

```bash
npm run check       # npm run test:js && cargo fmt --check && cargo test --lib --tests
npm run check:wasm  # cargo check --target wasm32-unknown-unknown
```

## Configuration

Runtime and deployment config live in `wrangler.toml`. The Worker is named `divine-badges`, is served at `badges.divine.video/*`, binds the D1 database as `DB`, and runs at minute 35 of every UTC hour for recurring awards. 00:35Z is the first attempt after daily aggregates settle; later hourly invocations are idempotent retries for incomplete closed-period runs and do not reissue completed awards.

A separate quarter-hour trigger on January 1–7 UTC runs the approved 2026 showcase only after the final standings close and before 2027-01-08 UTC. It issues both badges, announces them in Discord and submits both campaigns when engagement is configured. Future years are outside this window. No HTTP request triggers the schedule.

The scheduled and authenticated live publishers share a 20-minute D1 lease refreshed by each receipt. A live admin request during the lease returns 409. Dry runs remain read-only. The schedule resumes incomplete relay writes and keyed campaigns. If both awards are recorded and the Discord receipt is missing, check the channel before manual recovery via the authenticated publisher. A webhook may have succeeded without an acknowledgement.

The scheduled issuer publishes the Diviner-of-the-day/week/month awards to the relay configured by `DIVINE_RELAY_URL`.

After changing issuer profile copy, republish it through the authenticated `POST /admin/publish-profile` route as part of rollout. Deploying the Worker does not update the existing Nostr profile event by itself.

Non-secret settings are committed as `[vars]` in `wrangler.toml`:

| Var | Purpose |
| --- | --- |
| `DIVINE_API_BASE_URL` | Base URL for the Divine award-candidate API |
| `DIVINE_RELAY_URL` | Nostr relay the issuer publishes badge events to |
| `DIVINE_BADGE_IMAGE_URL` | Default badge artwork used when seeding definitions |
| `DIVINE_CREATOR_BASE_URL` | Base URL for winner creator links on the landing page |
| `DIVINE_SERIES_CURATOR_PUBKEY` | Optional 64-hex curator pubkey for official highlight series playlists (`kind:30005`, `diviner-of-the-{day,week,month}`); when set, links each award section on `/` to `/list/<curator>/<d_tag>` and attaches a `series` `a`-tag to published badge definitions |
| `ENGAGEMENT_API_BASE_URL` | Base URL for the divine-engagement campaign API; empty, or either Access secret below missing, disables campaign creation |
| `QUESTS_ENABLED` | Kill switch for the 30 Days of Divine quest routes; anything but `"true"` makes every `/v1/quests/` route answer 404 before touching D1 or the relay. Defaults to `"false"` |
| `QUEST_HOLDOUT_PERCENT` | Share of new accounts (0-100) placed in the measurement holdout that gets no quest. Defaults to `10` |

Secrets must be set with `wrangler secret put` before deploying. They are read from the worker's secret bindings, never from `wrangler.toml`:

| Secret | Purpose |
| --- | --- |
| `NOSTR_ISSUER_NSEC` | Issuer signing key for badge events |
| `DISCORD_WEBHOOK_URL` | Webhook for winner announcements |
| `ADMIN_TOKEN` | Bearer token for `POST /admin/publish-profile` |
| `ENGAGEMENT_ACCESS_CLIENT_ID` | Cloudflare Access service-token client id for the campaign API |
| `ENGAGEMENT_ACCESS_CLIENT_SECRET` | Cloudflare Access service-token client secret for the campaign API |

```bash
wrangler secret put NOSTR_ISSUER_NSEC            # issuer signing key for badge events
wrangler secret put DISCORD_WEBHOOK_URL          # webhook for winner announcements
wrangler secret put ADMIN_TOKEN                  # bearer token for POST /admin/publish-profile
wrangler secret put ENGAGEMENT_ACCESS_CLIENT_ID     # Access service-token client id
wrangler secret put ENGAGEMENT_ACCESS_CLIENT_SECRET # Access service-token client secret
```

The Worker reads each binding as either a var or a secret, so the five vars above can be moved to secrets if you prefer to keep them out of `wrangler.toml`. If you are upgrading an existing database, make sure migration `0003_winner_nip05.sql` is applied so winner links can prefer Divine `nip05` handles.

## 30 Days of Divine quests

The Worker serves the quest API defined by the contract in divinevideo/divine-mobile `mobile/docs/THIRTY_DAYS_OF_DIVINE_API.md`, under `/v1/quests/thirty-days`:

| Route | Purpose |
| --- | --- |
| `GET /progress?tz=<IANA zone>` | Enrolls the account on its first call and returns its progress |
| `POST /reports` | Records an app-confirmed quest as done |
| `PUT /featuring` | Saves a finisher's New Diviners choice |

Every request uses NIP-98 and the signer is the account. Keep `QUESTS_ENABLED` off until public quest verification and awards ship and the scoped Keycast minor-status lookup (divinevideo/keycast#481) replaces `StubAccountProtection`. The stub gives every account the standard schedule, including minors. See `docs/superpowers/specs/2026-11-30-thirty-days-quest-service-design.md`.

A successful `PUT /featuring` returns 204. A withdrawal takes effect immediately. For the next 120 seconds, including the last second, a new opt-in returns 409 with code `featuring_conflict`. This covers the full NIP-98 clock tolerance across devices. Refresh progress and ask for a new choice after the window. Never retry an opt-in automatically.

The quest tables come from migration `0010_quests.sql`. Apply it to the shared D1 database, as described under Deployment, before merging the change that adds it.

## Highlight Reel MP4 Renderer

Every Daily, Weekly, Monthly, and 2026 Top 10 Diviner winner has a shareable highlight reel page (`/reel/<award_slug>/<period_key>` and `/reel/2026/<rank>`). To produce downloadable 9:16 (`1080x1920`, 30fps, H.264/AAC) stitched highlight reel MP4s ready for TikTok, Instagram Reels, Shorts, and X, use `scripts/render-highlight-reel.mjs` (requires `ffmpeg`, `ffprobe`, and ImageMagick `magick` or `convert` on `PATH`; zero extra npm packages).

- Intro and outro cards and the corner watermark pill are rendered to PNGs via ImageMagick (no `ffmpeg` `drawtext` dependency).
- Up to 3 clips are scaled and padded on Divine dark (`#07241B`), capped at `6.5s`, overlaid with the watermark pill, padded with silent stereo `anullsrc` when a clip has no audio stream, and stitched with `0.35s` `xfade` + `acrossfade` transitions (`+faststart`).

Render from a local reel JSON file:

```bash
node scripts/render-highlight-reel.mjs --input reel.json --output out/reel.mp4
```

Fetch an award period from `badges.divine.video` and render (optionally uploading to Blossom via BUD-02 and recording `reel_mp4_url` in D1):

```bash
node scripts/render-highlight-reel.mjs \
  --award diviner_of_the_day \
  --period 2026-12-27 \
  --output out/daily-2026-12-27.mp4 \
  --badges-base https://badges.divine.video

# With Blossom upload (NOSTR_ISSUER_NSEC) + D1 writeback (ADMIN_TOKEN):
NOSTR_ISSUER_NSEC="nsec1..." ADMIN_TOKEN="..." node scripts/render-highlight-reel.mjs \
  --award diviner_of_the_day \
  --period 2026-12-27 \
  --upload \
  --writeback
```

Render 2026 Year-End Showcase reels from `data/showcase_2026.json` (all 10 or a single rank):

```bash
node scripts/render-highlight-reel.mjs --showcase-2026 --rank 1 --out-dir out/2026
node scripts/render-highlight-reel.mjs --showcase-2026 --out-dir out/2026 --upload
```

Check the latest Daily, Weekly, and Monthly winners and render + upload any that do not yet have a `reel_mp4_url`:

```bash
NOSTR_ISSUER_NSEC="nsec1..." ADMIN_TOKEN="..." node scripts/render-highlight-reel.mjs \
  --latest-missing \
  --upload \
  --writeback
```

### Automated highlight reel workflow

`.github/workflows/render-highlight-reels.yml` runs daily at `01:15 UTC` (and via manual `workflow_dispatch` with optional `award_slug` and `period_key` inputs), installs `ffmpeg` and `imagemagick`, and runs `scripts/render-highlight-reel.mjs --latest-missing --upload --writeback` (or the requested award/period). It requires repository secrets `NOSTR_ISSUER_NSEC` and `ADMIN_TOKEN`; when either secret is absent, the workflow logs a notice and exits cleanly without failing.

## Deployment

Every push to `main` deploys the Worker to production at `badges.divine.video` (`.github/workflows/deploy.yml`). The workflow runs the native and wasm checks, then checks the remote D1 migration status before `wrangler deploy`. Pending migrations or an unreadable status stop deployment. It can also be run by hand from `main` with `workflow_dispatch`. A run deploys only if its commit is still the head of `main`, so re-running an old run does not roll production back; use `wrangler rollback` for that. Deployment activation is serialized. Missing deployment credentials fail the job; a checked commit that is no longer main is explicitly recorded as `superseded`, not a successful release.

The existing production target is Worker `divine-badges`, route `badges.divine.video/*`, and the D1 binding in `wrangler.toml`. The production deployment run for PR #31 confirmed this Worker and route; the public `GET /healthz` returns `ok` without issuing badges or running scheduled jobs. This workflow reuses these resources and secrets; it does not create a replacement account, environment, database or route. No GitHub deployment environment is currently configured. If maintainers add environment protection rules, the deployment job must be explicitly attached to that existing environment before relying on them; the workflow does not silently create an unprotected environment.

Required repository secrets are `CLOUDFLARE_ACCOUNT_ID` (the existing serving account) and `CLOUDFLARE_API_TOKEN`. Restrict the token to that account and the `divine.video` zone: Account **Workers Scripts:Edit** (upload/activate and read Worker versions/deployments), Account **D1:Read** (the SELECT-only migration gate), and Zone **Workers Routes:Edit** / **Zone:Read** (the configured route). Confirm the intended serving account, route and D1 binding when provisioning or changing credentials; never move traffic or enable features as part of that setup. Runtime secrets are reused, never uploaded by this workflow. Actions are pinned to commits and production Wrangler is pinned to 4.160.1; review upgrades together with its deployment-output schema.

Each deployment tags its provider version with the full checked source SHA. After deployment, `scripts/verify-deployment.mjs` reads Wrangler's structured receipt, checks the provider's latest deployment serves that exact version at 100%, checks its source tag, performs only the public `GET https://badges.divine.video/healthz`, and rechecks that activation did not change during the health check. A failed deploy or unverifiable version/health fails the job; it does not automatically roll back or send test badge traffic. Health confirms availability, not every application dependency, and the observation can change after the run finishes.

The Actions summary and the `production-release-<source SHA>-<attempt>` artifact record the source SHA, environment, provider version/deployment IDs when established, observation time, run URL and result (`verified`, `failed`, or `superseded`). Artifacts are retained for 90 days, or the repository's maximum artifact retention if that is shorter. Inspect both the job conclusion and `deployment-result.json`; a green superseded run did not release anything. Failed builds/deployments retain a failed receipt once checkout has succeeded and the runner reaches the recording steps; a runner loss/cancellation can leave no receipt and is never evidence of a verified release.

For rollback, choose a previously verified version ID from its release artifact, verify the current serving version with `npx wrangler deployments status`, then, with separate production authorization, run `npx wrangler rollback <version-id> --message "rollback to verified release"`. Repeat the provider active-version read and safe `/healthz` check before reporting recovery. Rollback restores Worker code, not D1 data/schema or external side effects; review compatibility first. It does not change main, so the next main push can deploy again.

The workflow only reads D1 migration status and never applies migrations. The gate executes only `SELECT name FROM d1_migrations` and compares the applied names with local SQL filenames. Missing migration tables, malformed responses, or missing names block deployment. The deployment token must permit this D1 query as well as Worker deployment; API permission scope is separate from the query being read-only. For a change that adds or depends on a migration, run the command below from the reviewed change branch and confirm it succeeds before merging Worker code that depends on the new schema. If the migration fails, do not merge the dependent code. This keeps production database writes out of the deploy workflow while ensuring the schema is ready before the automatic Worker deploy:

```bash
npm run d1:migrate:remote
node scripts/check-remote-migrations.mjs
```

If deployment stopped because migrations were pending, apply and verify them separately, then dispatch the Deploy workflow from `main`. The migration check protects schema compatibility; it does not authorize enabling delivery or substitute for reviewing production configuration.

Until the merge deploys, production still runs the previous Worker against the migrated schema, so a migration applied this way must keep that Worker working: add tables and columns, and leave renames and drops to a later change once no deployed code uses the old shape.

To deploy by hand, dry-run the build, then deploy:

```bash
npx wrangler deploy --dry-run
npm run deploy
```

### PR preview deploys

Pull requests from branches in this repository upload a Cloudflare Worker preview version after the native and wasm checks pass (`.github/workflows/pr-preview.yml`). The workflow uses `wrangler versions upload --preview-alias pr-<number>` and comments the resulting `workers.dev` URL on the PR — it does not run `wrangler deploy` and does not change production traffic for `badges.divine.video`.

Required repository secrets: `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`. Required repository variable (or secret): `CLOUDFLARE_WORKERS_SUBDOMAIN`. Preview URLs are public unless protected in Cloudflare Access, and preview Workers use this Worker's bindings, including the configured D1 database.

---

Part of [Divine](https://divine.video) — your playground for human creativity · [Brand guidelines](https://github.com/divinevideo/brand-guidelines)
