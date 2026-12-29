use divine_badges::error::AppError;
use divine_badges::models::AwardRun;
use divine_badges::repository::{
    award_run_by_key_sql, award_run_by_key_without_reel_mp4_sql, award_run_insert_bindings,
    award_run_unique_index_sql, claim_discord_delivery_sql, claim_prepared_award_bindings,
    claim_prepared_award_sql, claim_winner_bindings, claim_winner_sql, d1_update_changed_row,
    is_d1_safe_integer, is_missing_reel_mp4_column_error, mark_award_failed_sql, mark_awarded_sql,
    mark_completed_sql, mark_definition_failed_sql, mark_discord_pending_sql,
    mark_fetch_failed_sql, mark_preparation_failed_sql, mark_skipped_inactive_sql,
    recent_completed_runs_sql, recent_completed_runs_without_reel_mp4_sql,
    save_badge_definition_sql, upsert_award_run_sql, AwardRunSqlValue,
    SELECT_COMPLETED_RUN_BY_PERIOD_SQL, SELECT_COMPLETED_RUN_BY_PERIOD_WITHOUT_REEL_MP4_SQL,
    UPDATE_AWARD_REEL_MP4_URL_SQL,
};
use divine_badges::state::AwardRunStatus;

#[test]
fn pending_award_run_has_no_positive_engagement_score_receipt() {
    let run = AwardRun::pending("diviner-of-the-day", "2026-08-21", "day");

    assert_eq!(run.positive_reactors, None);
    assert_eq!(run.distinct_commenters, None);
    assert_eq!(run.distinct_reposters, None);
    assert_eq!(run.distinct_positive_engagers, None);
    assert_eq!(run.engagement_tier, None);
    assert_eq!(run.engagement_rate, None);
    assert_eq!(run.score, None);
    assert_eq!(run.latest_eligible_publication_at, None);
    assert_eq!(run.prepared_award_event, None);
    assert_eq!(run.discord_claim_token, None);
    assert_eq!(run.discord_lease_expires_at, None);
    assert_eq!(run.reel_mp4_url, None);
}

#[test]
fn unique_index_targets_award_slug_and_period_key() {
    let sql = award_run_unique_index_sql();
    assert!(sql.contains("UNIQUE"));
    assert!(sql.contains("award_slug"));
    assert!(sql.contains("period_key"));
}

#[test]
fn badge_definition_save_statement_updates_publication_fields() {
    let sql = save_badge_definition_sql();
    assert!(sql.contains("badge_definitions"));
    assert!(sql.contains("definition_event_id"));
    assert!(sql.contains("definition_coordinate"));
}

#[test]
fn recent_completed_runs_query_filters_completed_rows() {
    let sql = recent_completed_runs_sql();
    assert!(sql.contains("WHERE award_slug = ?1"));
    assert!(sql.contains("status = 'completed'"));
    assert!(sql.contains("ORDER BY period_key DESC"));
    assert!(sql.contains("LIMIT ?2"));
}

#[test]
fn every_award_run_select_uses_the_complete_score_receipt_column_order() {
    let columns = "award_slug, period_key, period_type, winner_pubkey, winner_display_name, winner_name, winner_nip05, winner_picture, latest_eligible_publication_at, loops, views, unique_viewers, videos_with_views, positive_reactors, distinct_commenters, distinct_reposters, distinct_positive_engagers, engagement_tier, engagement_rate, score, award_event_id, prepared_award_event, discord_claim_token, discord_lease_expires_at, discord_message_sent, status, error_message, reel_mp4_url";

    assert_eq!(
        award_run_by_key_sql(),
        format!("SELECT {columns} FROM award_runs WHERE award_slug = ?1 AND period_key = ?2")
    );
    assert_eq!(
        recent_completed_runs_sql(),
        format!(
            "SELECT {columns} FROM award_runs WHERE award_slug = ?1 AND status = 'completed' ORDER BY period_key DESC LIMIT ?2"
        )
    );
    assert_eq!(
        SELECT_COMPLETED_RUN_BY_PERIOD_SQL,
        format!(
            "SELECT {columns} FROM award_runs WHERE award_slug = ?1 AND period_key = ?2 AND status = 'completed'"
        )
    );
}

#[test]
fn award_reel_mp4_url_migration_and_period_query_select_reel_mp4_url() {
    let sql = include_str!("../migrations/0011_award_reel_mp4_url.sql");
    let statements: Vec<_> = sql
        .split(';')
        .map(str::trim)
        .filter(|statement| !statement.is_empty())
        .collect();

    assert_eq!(
        statements,
        vec!["ALTER TABLE award_runs ADD COLUMN reel_mp4_url TEXT"]
    );
    assert!(SELECT_COMPLETED_RUN_BY_PERIOD_SQL.contains("reel_mp4_url"));
    assert!(SELECT_COMPLETED_RUN_BY_PERIOD_SQL.contains("WHERE award_slug = ?1"));
    assert!(SELECT_COMPLETED_RUN_BY_PERIOD_SQL.contains("period_key = ?2"));
    assert!(SELECT_COMPLETED_RUN_BY_PERIOD_SQL.contains("status = 'completed'"));

    assert_eq!(
        UPDATE_AWARD_REEL_MP4_URL_SQL,
        "UPDATE award_runs SET reel_mp4_url = ?1, updated_at = ?2 WHERE award_slug = ?3 AND period_key = ?4 AND status = 'completed'"
    );
}

#[test]
fn missing_reel_mp4_column_fallback_matches_only_pre_migration_schema_errors() {
    assert!(is_missing_reel_mp4_column_error(
        "D1_ERROR: no such column: reel_mp4_url at offset 410"
    ));
    assert!(is_missing_reel_mp4_column_error(
        "SQLITE_ERROR: NO SUCH COLUMN: REEL_MP4_URL"
    ));
    assert!(!is_missing_reel_mp4_column_error(
        "D1_ERROR: no such column: winner_nip05"
    ));
    assert!(!is_missing_reel_mp4_column_error(
        "D1_ERROR: database is locked"
    ));

    for sql in [
        recent_completed_runs_without_reel_mp4_sql(),
        SELECT_COMPLETED_RUN_BY_PERIOD_WITHOUT_REEL_MP4_SQL,
        award_run_by_key_without_reel_mp4_sql(),
    ] {
        assert!(
            !sql.contains("reel_mp4_url"),
            "fallback query must omit reel_mp4_url: {sql}"
        );
        assert!(sql.contains("FROM award_runs WHERE"));
    }
}

#[test]
fn d1_update_changed_row_surfaces_unsuccessful_writes_as_repository_errors() {
    assert_eq!(d1_update_changed_row(true, None, Some(1)).unwrap(), true);
    assert_eq!(d1_update_changed_row(true, None, Some(0)).unwrap(), false);
    assert_eq!(d1_update_changed_row(true, None, None).unwrap(), false);

    match d1_update_changed_row(false, Some("D1 write timeout".into()), Some(0)) {
        Err(AppError::Repository(msg)) => assert_eq!(msg, "D1 write timeout"),
        other => panic!("expected Repository error, got {other:?}"),
    }
    match d1_update_changed_row(false, None, None) {
        Err(AppError::Repository(msg)) => assert_eq!(msg, "D1 update failed"),
        other => panic!("expected default Repository error, got {other:?}"),
    }
}

#[test]
fn award_run_insert_sql_and_bindings_share_the_complete_receipt_order() {
    let run = complete_award_run();

    assert_eq!(
        upsert_award_run_sql(),
        "INSERT INTO award_runs (award_slug, period_key, period_type, winner_pubkey, winner_display_name, winner_name, winner_nip05, winner_picture, latest_eligible_publication_at, loops, views, unique_viewers, videos_with_views, positive_reactors, distinct_commenters, distinct_reposters, distinct_positive_engagers, engagement_tier, engagement_rate, score, award_event_id, prepared_award_event, discord_claim_token, discord_lease_expires_at, discord_message_sent, status, error_message, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29) ON CONFLICT(award_slug, period_key) DO NOTHING"
    );
    assert_eq!(
        award_run_insert_bindings(&run, "2026-08-22T00:00:00Z"),
        vec![
            AwardRunSqlValue::Text("diviner-of-the-day".into()),
            AwardRunSqlValue::Text("2026-08-21".into()),
            AwardRunSqlValue::Text("day".into()),
            AwardRunSqlValue::Text("winner-pubkey".into()),
            AwardRunSqlValue::Text("Winner".into()),
            AwardRunSqlValue::Text("winner".into()),
            AwardRunSqlValue::Text("winner@divine.video".into()),
            AwardRunSqlValue::Text("https://cdn.divine.video/winner.jpg".into()),
            AwardRunSqlValue::Text("2026-08-21T12:00:00+00:00".into()),
            AwardRunSqlValue::Real(12.5),
            AwardRunSqlValue::Integer(101),
            AwardRunSqlValue::Integer(91),
            AwardRunSqlValue::Integer(4),
            AwardRunSqlValue::Integer(13),
            AwardRunSqlValue::Integer(8),
            AwardRunSqlValue::Integer(5),
            AwardRunSqlValue::Integer(21),
            AwardRunSqlValue::Integer(1),
            AwardRunSqlValue::Real(0.230_769),
            AwardRunSqlValue::Real(88.75),
            AwardRunSqlValue::Text("award-event-id".into()),
            AwardRunSqlValue::Text("{\"id\":\"award-event-id\"}".into()),
            AwardRunSqlValue::Text("discord-claim".into()),
            AwardRunSqlValue::Text("2026-08-22T00:05:00+00:00".into()),
            AwardRunSqlValue::Integer(1),
            AwardRunSqlValue::Text("completed".into()),
            AwardRunSqlValue::Text("receipt retained".into()),
            AwardRunSqlValue::Text("2026-08-22T00:00:00Z".into()),
            AwardRunSqlValue::Text("2026-08-22T00:00:00Z".into()),
        ]
    );
}

#[test]
fn d1_integer_bindings_reject_values_javascript_cannot_represent_exactly() {
    const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

    assert!(is_d1_safe_integer(MAX_SAFE_INTEGER));
    assert!(is_d1_safe_integer(-MAX_SAFE_INTEGER));
    assert!(!is_d1_safe_integer(MAX_SAFE_INTEGER + 1));
    assert!(!is_d1_safe_integer(-MAX_SAFE_INTEGER - 1));
}

#[test]
fn winner_nip05_migration_adds_nullable_column() {
    let sql = include_str!("../migrations/0003_winner_nip05.sql");
    assert!(sql.contains("ALTER TABLE award_runs"));
    assert!(sql.contains("winner_nip05"));
}

#[test]
fn positive_engagement_migration_adds_seven_nullable_receipt_columns() {
    let sql = include_str!("../migrations/0004_positive_engagement_scores.sql");
    let statements: Vec<_> = sql
        .split(';')
        .map(str::trim)
        .filter(|statement| !statement.is_empty())
        .collect();

    assert_eq!(
        statements,
        vec![
            "ALTER TABLE award_runs ADD COLUMN positive_reactors INTEGER",
            "ALTER TABLE award_runs ADD COLUMN distinct_commenters INTEGER",
            "ALTER TABLE award_runs ADD COLUMN distinct_reposters INTEGER",
            "ALTER TABLE award_runs ADD COLUMN distinct_positive_engagers INTEGER",
            "ALTER TABLE award_runs ADD COLUMN engagement_tier INTEGER",
            "ALTER TABLE award_runs ADD COLUMN engagement_rate REAL",
            "ALTER TABLE award_runs ADD COLUMN score REAL",
        ]
    );
}

#[test]
fn prepared_award_migration_adds_nullable_activity_and_signed_event_columns() {
    let sql = include_str!("../migrations/0005_prepared_award_event.sql");
    let statements: Vec<_> = sql
        .split(';')
        .map(str::trim)
        .filter(|statement| !statement.is_empty())
        .collect();

    assert_eq!(
        statements,
        vec![
            "ALTER TABLE award_runs ADD COLUMN latest_eligible_publication_at TEXT",
            "ALTER TABLE award_runs ADD COLUMN prepared_award_event TEXT",
        ]
    );
}

#[test]
fn discord_lease_migration_adds_nullable_claim_metadata() {
    let sql = include_str!("../migrations/0006_discord_delivery_lease.sql");
    let statements: Vec<_> = sql
        .split(';')
        .map(str::trim)
        .filter(|statement| !statement.is_empty())
        .collect();

    assert_eq!(
        statements,
        vec![
            "ALTER TABLE award_runs ADD COLUMN discord_claim_token TEXT",
            "ALTER TABLE award_runs ADD COLUMN discord_lease_expires_at TEXT",
        ]
    );
}

#[test]
fn winner_claim_is_atomic_and_cannot_overwrite_an_existing_receipt() {
    let run = complete_award_run();

    assert_eq!(
        claim_winner_sql(),
        "UPDATE award_runs SET winner_pubkey = ?1, winner_display_name = ?2, winner_name = ?3, winner_nip05 = ?4, winner_picture = ?5, latest_eligible_publication_at = ?6, loops = ?7, views = ?8, unique_viewers = ?9, videos_with_views = ?10, positive_reactors = ?11, distinct_commenters = ?12, distinct_reposters = ?13, distinct_positive_engagers = ?14, engagement_tier = ?15, engagement_rate = ?16, score = ?17, status = 'pending', error_message = NULL, updated_at = ?18 WHERE award_slug = ?19 AND period_key = ?20 AND winner_pubkey IS NULL AND status IN ('pending', 'failed_fetch', 'skipped_inactive')"
    );
    let bindings = claim_winner_bindings(&run, "2026-08-22T00:00:00Z");
    assert_eq!(bindings.len(), 20);
    assert_eq!(bindings[0], AwardRunSqlValue::Text("winner-pubkey".into()));
    assert_eq!(
        bindings[18],
        AwardRunSqlValue::Text("diviner-of-the-day".into())
    );
    assert_eq!(bindings[19], AwardRunSqlValue::Text("2026-08-21".into()));
}

#[test]
fn prepared_event_claim_is_atomic_and_sets_the_prepared_state_and_event_id() {
    assert_eq!(
        claim_prepared_award_sql(),
        "UPDATE award_runs SET prepared_award_event = ?1, award_event_id = ?2, status = 'award_prepared', error_message = NULL, updated_at = ?3 WHERE award_slug = ?4 AND period_key = ?5 AND winner_pubkey IS NOT NULL AND prepared_award_event IS NULL AND status NOT IN ('award_prepared', 'awarded', 'discord_sending', 'awarded_discord_pending', 'completed')"
    );
    assert_eq!(
        claim_prepared_award_bindings(
            "diviner-of-the-day",
            "2026-08-21",
            "{\"id\":\"event-id\"}",
            "event-id",
            "2026-08-22T00:00:00Z",
        ),
        vec![
            AwardRunSqlValue::Text("{\"id\":\"event-id\"}".into()),
            AwardRunSqlValue::Text("event-id".into()),
            AwardRunSqlValue::Text("2026-08-22T00:00:00Z".into()),
            AwardRunSqlValue::Text("diviner-of-the-day".into()),
            AwardRunSqlValue::Text("2026-08-21".into()),
        ]
    );
}

#[test]
fn status_transition_sql_is_monotonic_and_discord_delivery_is_leased() {
    assert!(mark_fetch_failed_sql().contains("winner_pubkey IS NULL"));
    assert!(mark_skipped_inactive_sql().contains("winner_pubkey IS NULL"));
    assert_eq!(
        mark_definition_failed_sql(),
        "UPDATE award_runs SET status = 'failed_definition', error_message = ?1, updated_at = ?2 WHERE award_slug = ?3 AND period_key = ?4 AND winner_pubkey IS NOT NULL AND prepared_award_event IS NULL AND status IN ('pending', 'failed_definition')"
    );
    assert_eq!(
        mark_preparation_failed_sql(),
        "UPDATE award_runs SET status = 'failed_award', error_message = ?1, updated_at = ?2 WHERE award_slug = ?3 AND period_key = ?4 AND winner_pubkey IS NOT NULL AND prepared_award_event IS NULL AND status IN ('pending', 'failed_definition', 'failed_award')"
    );
    assert_eq!(
        mark_award_failed_sql(),
        "UPDATE award_runs SET status = 'failed_award', error_message = ?1, updated_at = ?2 WHERE award_slug = ?3 AND period_key = ?4 AND prepared_award_event IS NOT NULL AND status IN ('award_prepared', 'failed_award')"
    );
    assert!(mark_awarded_sql().contains("status IN ('award_prepared', 'failed_award')"));

    let claim = claim_discord_delivery_sql();
    assert!(claim.contains("status = 'discord_sending'"));
    assert!(claim.contains("discord_claim_token = ?1"));
    assert!(claim.contains("discord_lease_expires_at <= ?4"));
    assert!(claim.contains("status IN ('awarded', 'awarded_discord_pending')"));

    for sql in [mark_discord_pending_sql(), mark_completed_sql()] {
        assert!(sql.contains("status = 'discord_sending'"));
        assert!(sql.contains("discord_claim_token = ?1"));
    }
    assert!(mark_completed_sql().contains("status = 'completed'"));
    assert!(mark_completed_sql().contains("discord_message_sent = 1"));
}

#[test]
fn claim_push_notification_sql_only_matches_unnotified_completed_runs() {
    let sql = divine_badges::repository::CLAIM_PUSH_NOTIFICATION_SQL;
    assert!(sql.contains("push_notified_at IS NULL"));
    assert!(sql.contains("status = 'completed'"));
    assert!(sql.contains("UPDATE award_runs"));
}

#[test]
fn claim_digest_notification_sql_is_idempotent_per_period() {
    let sql = divine_badges::repository::CLAIM_DIGEST_NOTIFICATION_SQL;
    assert!(sql.contains("digest_runs"));
    assert!(sql.contains("notified_at"));
    assert!(sql.contains("notified_at IS NULL"));
    assert!(sql.contains("recipient_count = excluded.recipient_count"));
}

#[test]
fn digest_already_notified_sql_reads_only_a_claimed_day() {
    let sql = divine_badges::repository::DIGEST_ALREADY_NOTIFIED_SQL;
    assert!(sql.contains("SELECT"));
    assert!(sql.contains("digest_runs"));
    assert!(sql.contains("period_key = ?1"));
    assert!(sql.contains("notified_at IS NOT NULL"));
}

#[test]
fn release_digest_notification_sql_only_releases_its_own_claim() {
    let sql = divine_badges::repository::RELEASE_DIGEST_NOTIFICATION_SQL;
    assert!(sql.contains("UPDATE digest_runs"));
    assert!(sql.contains("SET notified_at = NULL"));
    assert!(sql.contains("notified_at = ?2"));
}

#[test]
fn release_push_notification_sql_only_releases_its_own_claim() {
    let sql = divine_badges::repository::RELEASE_PUSH_NOTIFICATION_SQL;
    assert!(sql.contains("SET push_notified_at = NULL"));
    assert!(sql.contains("push_notified_at = ?3"));
}

#[test]
fn showcase_publications_sql_statements_target_expected_columns() {
    let migration = include_str!("../migrations/0009_showcase_publications.sql");
    assert!(migration.contains("CREATE TABLE showcase_publications"));
    for column in [
        "showcase_key",
        "year_definition_event_id",
        "prepared_year_award_event",
        "year_award_event_id",
        "top10_definition_event_id",
        "prepared_top10_award_event",
        "top10_award_event_id",
        "discord_sent_at",
        "winner_push_sent_at",
        "broadcast_push_sent_at",
        "updated_at",
    ] {
        assert!(
            migration.contains(column),
            "migration 0009 should define column {column}"
        );
    }

    let insert_sql = divine_badges::repository::INSERT_SHOWCASE_PUBLICATION_SQL;
    assert!(insert_sql.contains("INSERT INTO showcase_publications"));
    assert!(insert_sql.contains("showcase_key"));
    assert!(insert_sql.contains("ON CONFLICT(showcase_key) DO NOTHING"));

    let select_sql = divine_badges::repository::SELECT_SHOWCASE_PUBLICATION_SQL;
    assert!(select_sql.contains("FROM showcase_publications"));
    assert!(select_sql.contains("WHERE showcase_key = ?1"));
    for column in [
        "showcase_key",
        "year_definition_event_id",
        "prepared_year_award_event",
        "year_award_event_id",
        "top10_definition_event_id",
        "prepared_top10_award_event",
        "top10_award_event_id",
        "discord_sent_at",
        "winner_push_sent_at",
        "broadcast_push_sent_at",
    ] {
        assert!(
            select_sql.contains(column),
            "SELECT_SHOWCASE_PUBLICATION_SQL should select {column}"
        );
    }

    for (sql, column) in [
        (
            divine_badges::repository::RECORD_SHOWCASE_YEAR_DEFINITION_SQL,
            "year_definition_event_id",
        ),
        (
            divine_badges::repository::CLAIM_SHOWCASE_PREPARED_YEAR_AWARD_SQL,
            "prepared_year_award_event",
        ),
        (
            divine_badges::repository::RECORD_SHOWCASE_YEAR_AWARD_SQL,
            "year_award_event_id",
        ),
        (
            divine_badges::repository::RECORD_SHOWCASE_TOP10_DEFINITION_SQL,
            "top10_definition_event_id",
        ),
        (
            divine_badges::repository::CLAIM_SHOWCASE_PREPARED_TOP10_AWARD_SQL,
            "prepared_top10_award_event",
        ),
        (
            divine_badges::repository::RECORD_SHOWCASE_TOP10_AWARD_SQL,
            "top10_award_event_id",
        ),
        (
            divine_badges::repository::RECORD_SHOWCASE_DISCORD_SENT_SQL,
            "discord_sent_at",
        ),
        (
            divine_badges::repository::RECORD_SHOWCASE_WINNER_PUSH_SENT_SQL,
            "winner_push_sent_at",
        ),
        (
            divine_badges::repository::RECORD_SHOWCASE_BROADCAST_PUSH_SENT_SQL,
            "broadcast_push_sent_at",
        ),
    ] {
        assert!(sql.contains("UPDATE showcase_publications"));
        assert!(sql.contains(&format!("{column} = ?1")));
        assert!(sql.contains("WHERE showcase_key = ?3"));
        assert!(sql.contains(&format!("{column} IS NULL")));
    }
}

fn complete_award_run() -> AwardRun {
    let mut run = AwardRun::pending("diviner-of-the-day", "2026-08-21", "day");
    run.winner_pubkey = Some("winner-pubkey".into());
    run.winner_display_name = Some("Winner".into());
    run.winner_name = Some("winner".into());
    run.winner_nip05 = Some("winner@divine.video".into());
    run.winner_picture = Some("https://cdn.divine.video/winner.jpg".into());
    run.latest_eligible_publication_at = Some("2026-08-21T12:00:00Z".parse().unwrap());
    run.loops = Some(12.5);
    run.views = Some(101);
    run.unique_viewers = Some(91);
    run.videos_with_views = Some(4);
    run.positive_reactors = Some(13);
    run.distinct_commenters = Some(8);
    run.distinct_reposters = Some(5);
    run.distinct_positive_engagers = Some(21);
    run.engagement_tier = Some(1);
    run.engagement_rate = Some(0.230_769);
    run.score = Some(88.75);
    run.award_event_id = Some("award-event-id".into());
    run.prepared_award_event = Some("{\"id\":\"award-event-id\"}".into());
    run.discord_claim_token = Some("discord-claim".into());
    run.discord_lease_expires_at = Some("2026-08-22T00:05:00Z".parse().unwrap());
    run.discord_message_sent = true;
    run.status = AwardRunStatus::Completed;
    run.error_message = Some("receipt retained".into());
    run
}
