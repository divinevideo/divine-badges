-- 2026 Year-End Showcase export query for production ClickHouse (`nostr` database).
--
-- Purpose:
--   Produces the Top 10 active Divine community creators for 2026
--   (`2026-01-01 00:00:00` UTC inclusive through `2026-12-31 11:00:00` UTC exclusive,
--   i.e. midnight `2027-01-01 00:00:00` NZDT / UTC+13), using the
--   same positive-engagement philosophy as Divine's recurring Diviner awards:
--     - Positive reactions (exact 12 allowlisted symbols after stripping VS15/VS16),
--       comments (kind 1111), and reposts (kinds 6, 16) targeting video coordinates
--       (`34235`/`34236`) over raw `nostr.relay_events_by_kind_time` (because
--       `nostr.diviner_daily_engagement` only starts on 2026-08-02).
--     - Views, unique viewers, and loops from `nostr.creator_daily_stats`.
--     - Activity gate: at least one public, non-archived (`platform != 'vine'`) video
--       published in the final 30 days (`>= 2026-12-01 11:00:00` UTC).
--     - Excludes all 10 pubkeys in `src/eligibility.rs::DIVINER_AWARD_EXCLUDED_PUBKEYS`
--       plus Divine HQ (`c4a39f1291291d452405cd8ddd798c4a29a3858c52cd0d843f1f6852cf17682e`).
--     - Joins 2026 Daily/Weekly/Monthly kind-8 win counts from the official
--       `badges.divine.video` issuer (`e21369e63b98f58de8aa171ec9794006eb0118891ae70895106d44525b718d2b`),
--       each creator's 2026 video count, and their top 2026 public video (scoped strictly
--       to the Top 10 so the query finishes well under ClickHouse's 60s timeout).
--
-- Jan 1, 2027 NZDT (2026-12-31T11:00:00Z) finalization runbook:
--   1. After `2026-12-31T11:00:00Z` (midnight Jan 1, 2027 NZDT / UTC+13), run this read-only query against production ClickHouse
--      (via `clickhouse-client --format JSONEachRow` or Divine Brain `clickhouse_query`).
--   2. Update `data/showcase_2026.json` with the returned 10 rows, setting:
--        - `"status": "final"`
--        - `"as_of_utc": "2026-12-31T11:00:00Z"`
--        - `"top_videos"`: map each `(event_id, title, thumbnail, media_url)` tuple in `top_3_videos` to
--          `{ "event_id": ..., "title": ..., "thumbnail": ..., "media_url": ... }` (empty array if none)
--        - `"top_video"`: first element of `"top_videos"` (or `null` if empty).
--   3. Verify with `cargo test --test showcase_2026_tests` and `npm run check && npm run check:wasm`.
--
-- ClickHouse query pitfalls intentionally avoided below:
--   - In `award_wins`, we alias `winner_pubkey` inside a subquery instead of aliasing
--     `... AS pubkey` alongside `WHERE pubkey = <issuer>`, because ClickHouse alias shadowing
--     would rewrite `WHERE pubkey = ...` to filter on the computed alias instead of the issuer column.
--   - In `top_videos_ranked` and `video_counts`, we scope strictly to
--     `WHERE v.pubkey IN (SELECT toFixedString(pubkey, 64) FROM top10)` rather than ranking across all 2026 videos.

WITH
    toDateTime('2026-01-01 00:00:00', 'UTC') AS period_start,
    toDateTime('2026-12-31 11:00:00', 'UTC') AS period_end,
    toDateTime('2026-12-01 11:00:00', 'UTC') AS active_since,
    [
        -- DIVINER_AWARD_EXCLUDED_PUBKEYS (src/eligibility.rs)
        'd95aa8fc0eff8e488952495b8064991d27fb96ed8652f12cdedc5a4e8b5ae540',
        '9cfa7d570af5dde1d79b476ac2c8b543b1970065d5488f4d86faf3c34c167e31',
        'fc7031a810ce4b02b6195a7e477cfe3d08c0386038bd45b4431f82d9b3f5ffb0',
        '0edc2f474484769bc9bf6d471d180e4e280b0bcd719b6da791001beb730cff1b',
        'a7e9d5d90b17fad6e4526ce58f0af997b8c14826ecbdbc2c3955e6e258f4000c',
        'ae35ec87e49f3ca2c92a0bbb40c507ae4a6a8e01de29eb9518bc941ed285f943',
        '42f065722892770a07a894cd9c0a3956709785d50c553796e1f70ba6bd3e239f',
        'd8448393e3b69c7ab5511ca3b53b672e587d6f93d6d03553cbf228313f1c30a0',
        '89ef92b9ebe6dc1e4ea398f6477f227e95429627b0a33dc89b640e137b256be5',
        '295dbec79ee785496f703c9648f246665d46839c1d5f582c0342b4583da5ccb4',
        -- DIVINE_HQ_PUBKEY (src/showcase_2026.rs)
        'c4a39f1291291d452405cd8ddd798c4a29a3858c52cd0d843f1f6852cf17682e',
        -- DIVINER_AWARD_HIDDEN_PUBKEYS (src/eligibility.rs)
        '3d8a667b6defd4906700a55f64fb26b004f8681fde6d8f2f7501903bac0d4a58'
    ] AS excluded_pubkeys,
    active_creators AS (
        SELECT DISTINCT lower(toString(v.pubkey)) AS pubkey
        FROM nostr.video_stats_snapshot AS v
        WHERE v.kind IN (34235, 34236)
          AND v.created_at >= active_since
          AND v.created_at < period_end
          AND v.d_tag != ''
          AND v.platform != 'vine'
          AND (v.expiration_at IS NULL OR v.expiration_at > now())
          AND v.pubkey NOT IN nostr.banned_pubkeys_set
          AND v.pubkey NOT IN nostr.suspended_pubkeys_set
          AND v.pubkey NOT IN nostr.deactivated_pubkeys_set
          AND v.pubkey NOT IN nostr.private_pubkeys_set
          AND v.pubkey NOT IN nostr.vanished_pubkeys_set
          AND v.id NOT IN nostr.deleted_events_set
          AND v.id NOT IN nostr.addressable_deleted_events_set
          AND v.id NOT IN nostr.banned_events_set
          AND v.id NOT IN nostr.blocked_events_set
          AND v.id NOT IN nostr.quarantined_events_set
          AND v.id NOT IN nostr.nsfw_labeled_events_set
          AND v.id NOT IN nostr.blocked_media_events_set
          AND NOT has(excluded_pubkeys, lower(toString(v.pubkey)))
    ),
    period_views AS (
        SELECT
            lower(video_author_pubkey) AS pubkey,
            sumMerge(daily_views) AS views,
            uniqMerge(daily_unique_viewers) AS unique_viewers,
            sumMerge(daily_loops) AS loops
        FROM nostr.creator_daily_stats
        WHERE stat_date >= toDate(period_start)
          AND stat_date < toDate(period_end)
        GROUP BY pubkey
    ),
    period_engagement AS (
        SELECT
            lower(splitByChar(':', addr_target)[2]) AS pubkey,
            uniqIf(actor_pubkey, is_positive_reaction) AS positive_reactors,
            uniqIf(actor_pubkey, kind = 1111) AS distinct_commenters,
            uniqIf(actor_pubkey, kind IN (6, 16)) AS distinct_reposters,
            uniqIf(actor_pubkey, is_positive_reaction OR kind = 1111 OR kind IN (6, 16)) AS distinct_positive_engagers
        FROM (
            SELECT
                pubkey AS actor_pubkey,
                kind,
                replaceAll(replaceAll(content, unhex('EFB88E'), ''), unhex('EFB88F'), '') AS normalized_reaction,
                kind = 7
                    AND normalized_reaction IN ('+', '❤', '♥', '👍', '🔥', '😂', '👏', '😍', '💚', '💯', '🙌', '🤣') AS is_positive_reaction,
                arrayFirst(
                    t -> length(t) >= 2 AND t[1] IN ('a', 'A') AND match(t[2], '^(34235|34236):[0-9A-Fa-f]{64}:.+$'),
                    tags
                )[2] AS addr_target
            FROM nostr.relay_events_by_kind_time
            WHERE kind IN (6, 7, 16, 1111)
              AND created_at >= period_start
              AND created_at < period_end
              AND (
                  kind != 7
                  OR replaceAll(replaceAll(content, unhex('EFB88E'), ''), unhex('EFB88F'), '')
                     IN ('+', '❤', '♥', '👍', '🔥', '😂', '👏', '😍', '💚', '💯', '🙌', '🤣')
              )
        )
        WHERE notEmpty(addr_target)
          AND lower(splitByChar(':', addr_target)[2]) IN (SELECT pubkey FROM active_creators)
        GROUP BY pubkey
    ),
    eligible_metrics AS (
        SELECT
            a.pubkey AS pubkey,
            coalesce(v.views, toUInt64(0)) AS views,
            coalesce(v.unique_viewers, toUInt64(0)) AS unique_viewers,
            round(coalesce(v.loops, toFloat64(0)), 1) AS loops,
            coalesce(e.positive_reactors, toUInt64(0)) AS positive_reactors,
            coalesce(e.distinct_commenters, toUInt64(0)) AS distinct_commenters,
            coalesce(e.distinct_reposters, toUInt64(0)) AS distinct_reposters,
            coalesce(e.distinct_positive_engagers, toUInt64(0)) AS distinct_positive_engagers
        FROM active_creators AS a
        LEFT JOIN period_views AS v ON v.pubkey = a.pubkey
        LEFT JOIN period_engagement AS e ON e.pubkey = a.pubkey
        WHERE coalesce(v.views, 0) > 0 OR coalesce(e.distinct_positive_engagers, 0) > 0
    ),
    scored AS (
        SELECT
            *,
            toUInt8(distinct_positive_engagers > 0) AS engagement_tier,
            toFloat64(distinct_positive_engagers) / greatest(toFloat64(unique_viewers), 1.0) AS engagement_rate,
            round(
                100.0 * (
                    percent_rank() OVER (ORDER BY positive_reactors ASC) * 0.30
                    + percent_rank() OVER (ORDER BY distinct_reposters ASC) * 0.30
                    + percent_rank() OVER (ORDER BY distinct_commenters ASC) * 0.20
                    + percent_rank() OVER (ORDER BY unique_viewers ASC) * 0.15
                    + percent_rank() OVER (ORDER BY loops ASC) * 0.05
                ),
                4
            ) AS score
        FROM eligible_metrics
    ),
    top10 AS (
        SELECT
            row_number() OVER (
                ORDER BY engagement_tier DESC,
                         score DESC,
                         engagement_rate DESC,
                         distinct_positive_engagers DESC,
                         unique_viewers DESC,
                         pubkey ASC
            ) AS rank,
            pubkey,
            score,
            positive_reactors,
            distinct_reposters,
            distinct_commenters,
            distinct_positive_engagers,
            unique_viewers,
            views,
            loops
        FROM scored
        ORDER BY rank ASC
        LIMIT 10
    ),
    award_wins AS (
        SELECT
            winner_pubkey AS pubkey,
            countIf(award_coord LIKE '%:diviner-of-the-day') AS daily_wins,
            countIf(award_coord LIKE '%:diviner-of-the-week') AS weekly_wins,
            countIf(award_coord LIKE '%:diviner-of-the-month') AS monthly_wins
        FROM (
            SELECT
                lower(arrayFirst(t -> length(t) >= 2 AND t[1] = 'p', tags)[2]) AS winner_pubkey,
                arrayFirst(t -> length(t) >= 2 AND t[1] = 'a', tags)[2] AS award_coord
            FROM nostr.relay_events_by_kind_time
            WHERE kind = 8
              AND created_at >= period_start
              AND created_at < period_end
              AND pubkey = toFixedString('e21369e63b98f58de8aa171ec9794006eb0118891ae70895106d44525b718d2b', 64)
        )
        WHERE winner_pubkey IN (SELECT pubkey FROM top10)
        GROUP BY winner_pubkey
    ),
    top_videos_ranked AS (
        SELECT
            lower(toString(v.pubkey)) AS pubkey,
            lower(toString(v.id)) AS event_id,
            coalesce(nullIf(v.title, ''), arrayFirst(t -> length(t) >= 2 AND t[1] = 'title', v.tags)[2], '') AS title,
            coalesce(v.thumbnail, '') AS thumbnail,
            coalesce(v.video_url, '') AS media_url,
            row_number() OVER (
                PARTITION BY v.pubkey
                ORDER BY v.engagement_score DESC, v.views DESC, v.created_at DESC, lower(toString(v.id)) DESC
            ) AS video_rank
        FROM nostr.video_stats_snapshot AS v
        WHERE v.kind IN (34235, 34236)
          AND v.created_at >= period_start
          AND v.created_at < period_end
          AND v.d_tag != ''
          AND v.platform != 'vine'
          AND v.thumbnail != ''
          AND v.pubkey IN (SELECT toFixedString(pubkey, 64) FROM top10)
          AND (v.expiration_at IS NULL OR v.expiration_at > now())
          AND v.id NOT IN nostr.deleted_events_set
          AND v.id NOT IN nostr.addressable_deleted_events_set
          AND v.id NOT IN nostr.banned_events_set
          AND v.id NOT IN nostr.blocked_events_set
          AND v.id NOT IN nostr.quarantined_events_set
          AND v.id NOT IN nostr.nsfw_labeled_events_set
          AND v.id NOT IN nostr.blocked_media_events_set
    ),
    video_counts AS (
        SELECT
            lower(toString(v.pubkey)) AS pubkey,
            uniqExact(v.d_tag) AS videos_2026
        FROM nostr.video_stats_snapshot AS v
        WHERE v.kind IN (34235, 34236)
          AND v.created_at >= period_start
          AND v.created_at < period_end
          AND v.d_tag != ''
          AND v.platform != 'vine'
          AND v.pubkey IN (SELECT toFixedString(pubkey, 64) FROM top10)
          AND (v.expiration_at IS NULL OR v.expiration_at > now())
          AND v.id NOT IN nostr.deleted_events_set
          AND v.id NOT IN nostr.addressable_deleted_events_set
          AND v.id NOT IN nostr.banned_events_set
          AND v.id NOT IN nostr.blocked_events_set
          AND v.id NOT IN nostr.quarantined_events_set
          AND v.id NOT IN nostr.nsfw_labeled_events_set
          AND v.id NOT IN nostr.blocked_media_events_set
        GROUP BY pubkey
    ),
    top_videos AS (
        SELECT
            pubkey,
            arrayMap(
                x -> tuple(x.2, x.3, x.4, x.5),
                arraySort(groupArray((video_rank, event_id, title, thumbnail, media_url)))
            ) AS top_3_videos
        FROM top_videos_ranked
        WHERE video_rank <= 3
        GROUP BY pubkey
    ),
    profiles AS (
        SELECT
            lower(toString(pubkey)) AS pubkey,
            name,
            display_name,
            nullIf(nip05, '') AS nip05,
            picture
        FROM nostr.user_profiles_latest_data FINAL
        WHERE pubkey IN (SELECT toFixedString(pubkey, 64) FROM top10)
    )
SELECT
    t.rank AS rank,
    t.pubkey AS pubkey,
    coalesce(p.display_name, '') AS display_name,
    coalesce(p.name, '') AS name,
    p.nip05 AS nip05,
    coalesce(p.picture, '') AS picture,
    t.score AS score,
    t.positive_reactors AS positive_reactors,
    t.distinct_reposters AS distinct_reposters,
    t.distinct_commenters AS distinct_commenters,
    t.distinct_positive_engagers AS distinct_positive_engagers,
    t.unique_viewers AS unique_viewers,
    t.views AS views,
    t.loops AS loops,
    coalesce(vc.videos_2026, toUInt64(0)) AS videos_2026,
    coalesce(w.daily_wins, toUInt64(0)) AS daily_wins,
    coalesce(w.weekly_wins, toUInt64(0)) AS weekly_wins,
    coalesce(w.monthly_wins, toUInt64(0)) AS monthly_wins,
    tv.top_3_videos AS top_3_videos
FROM top10 AS t
LEFT ANY JOIN profiles AS p ON p.pubkey = t.pubkey
LEFT ANY JOIN award_wins AS w ON w.pubkey = t.pubkey
LEFT ANY JOIN video_counts AS vc ON vc.pubkey = t.pubkey
LEFT ANY JOIN top_videos AS tv ON tv.pubkey = t.pubkey
ORDER BY t.rank ASC;
