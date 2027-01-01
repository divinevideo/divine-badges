-- A live request and an hourly tick can race. Claim unfinished work atomically.
-- Every recorded step refreshes updated_at. Allow recovery after 20 idle minutes.
INSERT INTO showcase_publications (showcase_key, updated_at) VALUES (?1, ?2)
ON CONFLICT(showcase_key) DO UPDATE SET updated_at = excluded.updated_at
WHERE CASE
    -- A webhook can succeed without returning a receipt. Require manual recovery.
    WHEN ?3 = 1 AND top10_award_event_id IS NOT NULL AND discord_sent_at IS NULL THEN 0
    WHEN year_award_event_id IS NOT NULL AND top10_award_event_id IS NOT NULL
         AND discord_sent_at IS NOT NULL
         AND (?4 = 0 OR (winner_push_sent_at IS NOT NULL AND broadcast_push_sent_at IS NOT NULL))
    THEN ?3 = 0  -- A manual replay can still fetch its completed receipt.
    ELSE unixepoch(excluded.updated_at) >= unixepoch(showcase_publications.updated_at) + 1200
END
