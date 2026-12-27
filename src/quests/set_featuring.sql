UPDATE quest_accounts
SET featuring_opt_in = ?1,
    updated_at = ?2,
    featuring_withdrawn_at = CASE WHEN ?1 = 0 THEN unixepoch() ELSE featuring_withdrawn_at END
WHERE pubkey = ?3
  AND (?1 = 0 OR featuring_withdrawn_at IS NULL OR ?4 > featuring_withdrawn_at + ?5)
