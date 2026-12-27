-- Idempotent per-step publication receipts for fixed year-end showcases
-- (e.g. showcase_key = '2026'). Strictly additive so rolling deploys are safe.
CREATE TABLE showcase_publications (
  showcase_key TEXT PRIMARY KEY,
  year_definition_event_id TEXT,
  prepared_year_award_event TEXT,
  year_award_event_id TEXT,
  top10_definition_event_id TEXT,
  prepared_top10_award_event TEXT,
  top10_award_event_id TEXT,
  discord_sent_at TEXT,
  winner_push_sent_at TEXT,
  broadcast_push_sent_at TEXT,
  updated_at TEXT NOT NULL
);
