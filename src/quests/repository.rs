use crate::quests::model::{format_timestamp, Completion, QuestAccount};

#[derive(Debug, Clone, PartialEq)]
pub enum QuestSqlValue {
    Text(String),
    Integer(i64),
}

const ACCOUNT_COLUMNS: &str =
    "pubkey, cohort, tz, enroll_tz, join_date, joined_at, deadline, max_day, featuring_opt_in";

pub fn load_account_sql() -> String {
    format!("SELECT {ACCOUNT_COLUMNS} FROM quest_accounts WHERE pubkey = ?1")
}

pub fn insert_account_if_absent_sql() -> String {
    format!(
        "INSERT INTO quest_accounts ({ACCOUNT_COLUMNS}, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11) ON CONFLICT(pubkey) DO NOTHING"
    )
}

/// Save a calendar update only if it was calculated against the current state.
pub fn save_calendar_sql() -> &'static str {
    "UPDATE quest_accounts SET tz = ?1, max_day = MAX(max_day, ?2), updated_at = ?3 WHERE pubkey = ?4 AND tz = ?5 AND max_day = ?6"
}

/// A request signed up to one skew interval ahead can still authenticate
/// one interval after its signed time. Refuse the entire overlap, including
/// the last valid second. D1 records withdrawals and checks opt-ins atomically.
pub const FEATURING_WINDOW_SECONDS: u64 = 2 * super::nip98::MAX_CLOCK_SKEW_SECONDS;

pub fn set_featuring_sql() -> &'static str {
    include_str!("set_featuring.sql")
}

pub fn load_schedule_sql() -> &'static str {
    "SELECT day, variant, quest_id, confirmation, target, params_json FROM quest_schedule ORDER BY day, variant"
}

pub fn load_completions_sql() -> &'static str {
    "SELECT day, quest_id, source, on_time, completed_at FROM quest_completions WHERE pubkey = ?1 ORDER BY day"
}

pub fn insert_completion_if_absent_sql() -> &'static str {
    "INSERT INTO quest_completions (pubkey, day, quest_id, source, on_time, completed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT(pubkey, day) DO NOTHING"
}

pub fn record_unlock_sql() -> &'static str {
    "INSERT INTO quest_day_unlocks (pubkey, day, on_time_until) SELECT ?1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM quest_accounts WHERE pubkey = ?1 AND tz = ?4 AND max_day = ?5) ON CONFLICT(pubkey, day) DO NOTHING"
}

pub fn load_unlocks_sql() -> &'static str {
    "SELECT day, on_time_until FROM quest_day_unlocks WHERE pubkey = ?1 ORDER BY day"
}

pub fn account_insert_bindings(account: &QuestAccount, now: &str) -> Vec<QuestSqlValue> {
    vec![
        text(&account.pubkey),
        text(account.cohort.as_str()),
        text(&account.tz),
        text(&account.enroll_tz),
        text(&account.join_date.format("%Y-%m-%d").to_string()),
        text(&format_timestamp(account.joined_at)),
        text(&format_timestamp(account.deadline)),
        QuestSqlValue::Integer(i64::from(account.max_day)),
        QuestSqlValue::Integer(i64::from(account.featuring_opt_in)),
        text(now),
        text(now),
    ]
}

pub fn completion_insert_bindings(pubkey: &str, completion: &Completion) -> Vec<QuestSqlValue> {
    vec![
        text(pubkey),
        QuestSqlValue::Integer(i64::from(completion.day)),
        text(&completion.quest_id),
        text(completion.source.as_str()),
        QuestSqlValue::Integer(i64::from(completion.on_time)),
        text(&format_timestamp(completion.completed_at)),
    ]
}

fn text(value: &str) -> QuestSqlValue {
    QuestSqlValue::Text(value.to_string())
}

#[cfg(target_arch = "wasm32")]
mod d1 {
    use async_trait::async_trait;
    use chrono::{DateTime, NaiveDate, Utc};
    use serde::Deserialize;
    use wasm_bindgen::JsValue;
    use worker::D1Database;

    use super::*;
    use crate::error::AppError;
    use crate::ports::QuestRepository;
    use crate::quests::model::{Cohort, Confirmation, DayUnlock, ScheduleEntry, Variant};

    pub struct D1QuestRepository {
        db: D1Database,
    }

    impl D1QuestRepository {
        pub fn new(db: D1Database) -> Self {
            Self { db }
        }

        async fn run(&self, sql: &str, bindings: &[JsValue]) -> Result<bool, AppError> {
            let result = self
                .db
                .prepare(sql)
                .bind(bindings)
                .map_err(repository_error)?
                .run()
                .await
                .map_err(repository_error)?;
            if !result.success() {
                return Err(AppError::Repository("quest database write failed".into()));
            }
            let changes = result
                .meta()
                .map_err(repository_error)?
                .and_then(|meta| meta.changes)
                .unwrap_or(0);
            Ok(changes > 0)
        }
    }

    #[derive(Deserialize)]
    struct StoredAccount {
        pubkey: String,
        cohort: String,
        tz: String,
        enroll_tz: String,
        join_date: String,
        joined_at: DateTime<Utc>,
        deadline: DateTime<Utc>,
        max_day: i64,
        featuring_opt_in: i64,
    }

    #[derive(Deserialize)]
    struct StoredSchedule {
        day: i64,
        variant: String,
        quest_id: String,
        confirmation: String,
        target: Option<i64>,
        params_json: String,
    }

    #[derive(Deserialize)]
    struct StoredUnlock {
        day: i64,
        on_time_until: DateTime<Utc>,
    }

    #[derive(Deserialize)]
    struct StoredCompletion {
        day: i64,
        quest_id: String,
        source: String,
        on_time: i64,
        completed_at: DateTime<Utc>,
    }

    #[async_trait(?Send)]
    impl QuestRepository for D1QuestRepository {
        async fn load_account(&self, pubkey: &str) -> Result<Option<QuestAccount>, AppError> {
            let row: Option<StoredAccount> = self
                .db
                .prepare(load_account_sql())
                .bind(&[JsValue::from_str(pubkey)])
                .map_err(repository_error)?
                .first(None)
                .await
                .map_err(repository_error)?;
            row.map(TryInto::try_into).transpose()
        }

        async fn insert_account_if_absent(
            &self,
            account: &QuestAccount,
        ) -> Result<QuestAccount, AppError> {
            let now = format_timestamp(Utc::now());
            self.run(
                &insert_account_if_absent_sql(),
                &as_js(account_insert_bindings(account, &now)),
            )
            .await?;
            self.load_account(&account.pubkey)
                .await?
                .ok_or_else(|| AppError::Repository("missing quest account after insert".into()))
        }

        async fn save_calendar(
            &self,
            account: &QuestAccount,
            tz: &str,
            max_day: u8,
            unlocks: &[DayUnlock],
        ) -> Result<bool, AppError> {
            let pubkey = JsValue::from_str(&account.pubkey);
            let previous_zone = JsValue::from_str(&account.tz);
            let previous_day = JsValue::from_f64(f64::from(account.max_day));
            let mut statements = Vec::with_capacity(unlocks.len() + 1);
            for unlock in unlocks {
                statements.push(
                    self.db
                        .prepare(record_unlock_sql())
                        .bind(&[
                            pubkey.clone(),
                            JsValue::from_f64(f64::from(unlock.day)),
                            JsValue::from_str(&format_timestamp(unlock.on_time_until)),
                            previous_zone.clone(),
                            previous_day.clone(),
                        ])
                        .map_err(repository_error)?,
                );
            }
            // D1 executes the batch in order as one transaction. The inserts
            // and the update compare against the same prior account state.
            statements.push(
                self.db
                    .prepare(save_calendar_sql())
                    .bind(&[
                        JsValue::from_str(tz),
                        JsValue::from_f64(f64::from(max_day)),
                        JsValue::from_str(&format_timestamp(Utc::now())),
                        pubkey,
                        previous_zone,
                        previous_day,
                    ])
                    .map_err(repository_error)?,
            );
            let results = self.db.batch(statements).await.map_err(repository_error)?;
            let updated = results
                .last()
                .ok_or_else(|| AppError::Repository("missing quest calendar result".into()))?;
            if !updated.success() {
                return Err(AppError::Repository("quest calendar update failed".into()));
            }
            Ok(updated
                .meta()
                .map_err(repository_error)?
                .and_then(|meta| meta.changes)
                .unwrap_or(0)
                > 0)
        }

        async fn set_featuring(
            &self,
            pubkey: &str,
            opt_in: bool,
            received_at: DateTime<Utc>,
        ) -> Result<bool, AppError> {
            self.run(
                set_featuring_sql(),
                &[
                    JsValue::from_f64(if opt_in { 1.0 } else { 0.0 }),
                    JsValue::from_str(&format_timestamp(Utc::now())),
                    JsValue::from_str(pubkey),
                    JsValue::from_f64(received_at.timestamp() as f64),
                    JsValue::from_f64(FEATURING_WINDOW_SECONDS as f64),
                ],
            )
            .await
        }

        async fn load_schedule(&self) -> Result<Vec<ScheduleEntry>, AppError> {
            let rows: Vec<StoredSchedule> = self
                .db
                .prepare(load_schedule_sql())
                .all()
                .await
                .map_err(repository_error)?
                .results()
                .map_err(repository_error)?;
            rows.into_iter().map(TryInto::try_into).collect()
        }

        async fn load_completions(&self, pubkey: &str) -> Result<Vec<Completion>, AppError> {
            let rows: Vec<StoredCompletion> = self
                .db
                .prepare(load_completions_sql())
                .bind(&[JsValue::from_str(pubkey)])
                .map_err(repository_error)?
                .all()
                .await
                .map_err(repository_error)?
                .results()
                .map_err(repository_error)?;
            rows.into_iter().map(TryInto::try_into).collect()
        }

        async fn insert_completion_if_absent(
            &self,
            pubkey: &str,
            completion: &Completion,
        ) -> Result<bool, AppError> {
            self.run(
                insert_completion_if_absent_sql(),
                &as_js(completion_insert_bindings(pubkey, completion)),
            )
            .await
        }

        async fn load_unlocks(&self, pubkey: &str) -> Result<Vec<DayUnlock>, AppError> {
            let rows: Vec<StoredUnlock> = self
                .db
                .prepare(load_unlocks_sql())
                .bind(&[JsValue::from_str(pubkey)])
                .map_err(repository_error)?
                .all()
                .await
                .map_err(repository_error)?
                .results()
                .map_err(repository_error)?;
            rows.into_iter().map(TryInto::try_into).collect()
        }
    }

    impl TryFrom<StoredUnlock> for DayUnlock {
        type Error = AppError;

        fn try_from(value: StoredUnlock) -> Result<Self, AppError> {
            Ok(Self {
                day: u8::try_from(value.day).map_err(|_| corrupt("day", &value.day.to_string()))?,
                on_time_until: value.on_time_until,
            })
        }
    }

    impl TryFrom<StoredAccount> for QuestAccount {
        type Error = AppError;

        fn try_from(value: StoredAccount) -> Result<Self, AppError> {
            Ok(Self {
                cohort: Cohort::parse(&value.cohort)
                    .ok_or_else(|| corrupt("cohort", &value.cohort))?,
                join_date: NaiveDate::parse_from_str(&value.join_date, "%Y-%m-%d")
                    .map_err(|_| corrupt("join_date", &value.join_date))?,
                max_day: u8::try_from(value.max_day)
                    .map_err(|_| corrupt("max_day", &value.max_day.to_string()))?,
                featuring_opt_in: value.featuring_opt_in != 0,
                pubkey: value.pubkey,
                tz: value.tz,
                enroll_tz: value.enroll_tz,
                joined_at: value.joined_at,
                deadline: value.deadline,
            })
        }
    }

    impl TryFrom<StoredSchedule> for ScheduleEntry {
        type Error = AppError;

        fn try_from(value: StoredSchedule) -> Result<Self, AppError> {
            let params = match serde_json::from_str(&value.params_json) {
                Ok(serde_json::Value::Object(map)) => map,
                _ => return Err(corrupt("params_json", &value.params_json)),
            };
            Ok(Self {
                day: u8::try_from(value.day).map_err(|_| corrupt("day", &value.day.to_string()))?,
                variant: Variant::parse(&value.variant)
                    .ok_or_else(|| corrupt("variant", &value.variant))?,
                confirmation: Confirmation::parse(&value.confirmation)
                    .ok_or_else(|| corrupt("confirmation", &value.confirmation))?,
                target: value
                    .target
                    .map(u32::try_from)
                    .transpose()
                    .map_err(|_| corrupt("target", "out of range"))?,
                quest_id: value.quest_id,
                params,
            })
        }
    }

    impl TryFrom<StoredCompletion> for Completion {
        type Error = AppError;

        fn try_from(value: StoredCompletion) -> Result<Self, AppError> {
            Ok(Self {
                day: u8::try_from(value.day).map_err(|_| corrupt("day", &value.day.to_string()))?,
                source: Confirmation::parse(&value.source)
                    .ok_or_else(|| corrupt("source", &value.source))?,
                on_time: value.on_time != 0,
                quest_id: value.quest_id,
                completed_at: value.completed_at,
            })
        }
    }

    fn as_js(values: Vec<QuestSqlValue>) -> Vec<JsValue> {
        values
            .into_iter()
            .map(|value| match value {
                QuestSqlValue::Text(text) => JsValue::from_str(&text),
                // Every quest integer is a small count, day or flag.
                QuestSqlValue::Integer(number) => JsValue::from_f64(number as f64),
            })
            .collect()
    }

    fn corrupt(column: &str, value: &str) -> AppError {
        AppError::Repository(format!("unexpected quest {column} value: {value}"))
    }

    fn repository_error(error: worker::Error) -> AppError {
        AppError::Repository(error.to_string())
    }
}

#[cfg(target_arch = "wasm32")]
pub use d1::D1QuestRepository;
