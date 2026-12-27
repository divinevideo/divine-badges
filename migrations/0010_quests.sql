-- 30 Days of Divine quest service (divinevideo/divine-badges#37).
-- Retention: all four tables are unbounded on purpose. quest_accounts holds
-- one row per account that opens the quest, quest_completions at most 30
-- per account, quest_day_unlocks at most 30 per account, and quest_schedule
-- is a fixed seed.

CREATE TABLE quest_accounts (
  pubkey TEXT PRIMARY KEY,
  cohort TEXT NOT NULL CHECK (cohort IN ('quest', 'holdout', 'not_eligible')),
  tz TEXT NOT NULL,
  enroll_tz TEXT NOT NULL,
  join_date TEXT NOT NULL,
  joined_at TEXT NOT NULL,
  deadline TEXT NOT NULL,
  max_day INTEGER NOT NULL,
  featuring_opt_in INTEGER NOT NULL DEFAULT 0,
  featuring_withdrawn_at INTEGER, -- D1 Unix seconds, independent of calendar writes
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);

CREATE TABLE quest_schedule (
  day INTEGER NOT NULL CHECK (day BETWEEN 1 AND 30),
  variant TEXT NOT NULL CHECK (variant IN ('standard', 'protected')),
  quest_id TEXT NOT NULL,
  confirmation TEXT NOT NULL CHECK (confirmation IN ('public', 'app', 'referral')),
  target INTEGER,
  params_json TEXT NOT NULL DEFAULT '{}',
  PRIMARY KEY (day, variant)
);

CREATE TABLE quest_completions (
  pubkey TEXT NOT NULL,
  day INTEGER NOT NULL CHECK (day BETWEEN 1 AND 30),
  quest_id TEXT NOT NULL,
  source TEXT NOT NULL CHECK (source IN ('public', 'app', 'referral')),
  on_time INTEGER NOT NULL,
  completed_at TEXT NOT NULL,
  PRIMARY KEY (pubkey, day)
);

-- When each day's on-time window closes: the local midnight after the day
-- unlocked, in the zone that unlocked it. Written once when the day unlocks.
CREATE TABLE quest_day_unlocks (
  pubkey TEXT NOT NULL,
  day INTEGER NOT NULL CHECK (day BETWEEN 1 AND 30),
  on_time_until TEXT NOT NULL,
  PRIMARY KEY (pubkey, day)
);

-- Draft schedule from divinevideo/divine-mobile#11626. Not signed off yet;
-- changing it later is an UPDATE. target is set only for counted quests.
INSERT INTO quest_schedule (day, variant, quest_id, confirmation, target, params_json) VALUES
  (1, 'standard', 'profile_basics', 'public', NULL, '{}'),
  (2, 'standard', 'like_videos', 'public', 3, '{}'),
  (3, 'standard', 'follow_creators', 'public', 5, '{}'),
  (4, 'standard', 'first_comment', 'public', NULL, '{}'),
  (5, 'standard', 'first_video', 'public', NULL, '{}'),
  (6, 'standard', 'follow_hashtag', 'public', NULL, '{}'),
  (7, 'standard', 'invite_friend', 'app', NULL, '{}'),
  (8, 'standard', 'reply_comment', 'public', NULL, '{}'),
  (9, 'standard', 'repost_video', 'public', NULL, '{}'),
  (10, 'standard', 'post_with_sound', 'public', NULL, '{}'),
  (11, 'standard', 'send_message', 'app', NULL, '{}'),
  (12, 'standard', 'post_prompt', 'public', NULL, '{"promptId":null}'),
  (13, 'standard', 'make_list', 'public', NULL, '{}'),
  (14, 'standard', 'welcome_newcomer', 'public', NULL, '{}'),
  (15, 'standard', 'share_invite_link', 'app', NULL, '{}'),
  (16, 'standard', 'start_group_chat', 'app', NULL, '{}'),
  (17, 'standard', 'invite_collaborator', 'public', NULL, '{}'),
  (18, 'standard', 'reply_own_video', 'public', NULL, '{}'),
  (19, 'standard', 'post_prompt', 'public', NULL, '{"promptId":null}'),
  (20, 'standard', 'share_external', 'app', NULL, '{}'),
  (21, 'standard', 'share_to_group', 'app', NULL, '{}'),
  (22, 'standard', 'share_invite_link', 'app', NULL, '{}'),
  (23, 'standard', 'post_with_friend', 'public', NULL, '{}'),
  (24, 'standard', 'comment_new_creators', 'public', 3, '{}'),
  (25, 'standard', 'post_in_room', 'public', NULL, '{}'),
  (26, 'standard', 'share_list', 'app', NULL, '{}'),
  (27, 'standard', 'post_prompt', 'public', NULL, '{"promptId":null}'),
  (28, 'standard', 'repost_newcomer', 'public', NULL, '{}'),
  (29, 'standard', 'thank_people', 'public', 3, '{}'),
  (30, 'standard', 'recap_video', 'public', NULL, '{}'),
  (7, 'protected', 'like_newcomer_videos', 'public', 3, '{}'),
  (11, 'protected', 'comment_followed_creator', 'public', NULL, '{}'),
  (15, 'protected', 'post_with_hashtag', 'public', NULL, '{}'),
  (16, 'protected', 'add_to_list', 'public', 3, '{}'),
  (21, 'protected', 'repost_followed', 'public', NULL, '{}'),
  (22, 'protected', 'follow_newcomers', 'public', 3, '{}'),
  (25, 'protected', 'comment_hashtag_video', 'public', NULL, '{}');
