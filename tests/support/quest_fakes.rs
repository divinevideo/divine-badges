//! In-memory fakes of the quest ports, shared by the quest use-case tests.
#![allow(dead_code)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use divine_badges::error::AppError;
use divine_badges::ports::{AccountProtection, EarliestEventLookup, Protection, QuestRepository};
use divine_badges::quests::model::{Completion, DayUnlock, QuestAccount, ScheduleEntry};

#[derive(Default)]
pub struct FakeQuestRepo {
    pub fail_account_reads: Cell<bool>,
    pub featuring_withdrawals: RefCell<HashMap<String, i64>>,
    pub accounts: RefCell<HashMap<String, QuestAccount>>,
    pub schedule: RefCell<Vec<ScheduleEntry>>,
    pub completions: RefCell<HashMap<String, Vec<Completion>>>,
    pub unlocks: RefCell<HashMap<String, Vec<DayUnlock>>>,
    /// Inserted just before the next insert, as if another request won the race.
    pub race_winner: RefCell<Option<QuestAccount>>,
}

#[async_trait(?Send)]
impl QuestRepository for FakeQuestRepo {
    async fn load_account(&self, pubkey: &str) -> Result<Option<QuestAccount>, AppError> {
        if self.fail_account_reads.get() {
            return Err(AppError::Repository("account read failed".into()));
        }
        Ok(self.accounts.borrow().get(pubkey).cloned())
    }

    async fn insert_account_if_absent(
        &self,
        account: &QuestAccount,
    ) -> Result<QuestAccount, AppError> {
        if let Some(winner) = self.race_winner.borrow_mut().take() {
            self.accounts
                .borrow_mut()
                .insert(winner.pubkey.clone(), winner);
        }
        let mut accounts = self.accounts.borrow_mut();
        Ok(accounts
            .entry(account.pubkey.clone())
            .or_insert_with(|| account.clone())
            .clone())
    }

    async fn save_calendar(
        &self,
        account: &QuestAccount,
        tz: &str,
        max_day: u8,
        unlocks: &[DayUnlock],
    ) -> Result<bool, AppError> {
        let mut accounts = self.accounts.borrow_mut();
        let Some(stored) = accounts.get_mut(&account.pubkey) else {
            return Ok(false);
        };
        if (stored.tz.as_str(), stored.max_day) != (account.tz.as_str(), account.max_day) {
            return Ok(false);
        }
        let mut all = self.unlocks.borrow_mut();
        let rows = all.entry(account.pubkey.clone()).or_default();
        for unlock in unlocks {
            if !rows.iter().any(|row| row.day == unlock.day) {
                rows.push(*unlock);
            }
        }
        stored.tz = tz.to_string();
        stored.max_day = stored.max_day.max(max_day);
        Ok(true)
    }

    async fn set_featuring(
        &self,
        pubkey: &str,
        opt_in: bool,
        received_at: DateTime<Utc>,
    ) -> Result<bool, AppError> {
        use divine_badges::quests::repository::FEATURING_WINDOW_SECONDS;
        let mut accounts = self.accounts.borrow_mut();
        let Some(account) = accounts.get_mut(pubkey) else {
            return Ok(false);
        };
        let mut withdrawals = self.featuring_withdrawals.borrow_mut();
        if !opt_in {
            withdrawals.insert(pubkey.to_owned(), received_at.timestamp());
        } else if withdrawals
            .get(pubkey)
            .is_some_and(|at| received_at.timestamp() <= at + FEATURING_WINDOW_SECONDS as i64)
        {
            return Ok(false);
        }
        account.featuring_opt_in = opt_in;
        Ok(true)
    }

    async fn load_schedule(&self) -> Result<Vec<ScheduleEntry>, AppError> {
        Ok(self.schedule.borrow().clone())
    }

    async fn load_completions(&self, pubkey: &str) -> Result<Vec<Completion>, AppError> {
        Ok(self
            .completions
            .borrow()
            .get(pubkey)
            .cloned()
            .unwrap_or_default())
    }

    async fn insert_completion_if_absent(
        &self,
        pubkey: &str,
        completion: &Completion,
    ) -> Result<bool, AppError> {
        let mut completions = self.completions.borrow_mut();
        let rows = completions.entry(pubkey.to_string()).or_default();
        if rows.iter().any(|row| row.day == completion.day) {
            return Ok(false);
        }
        rows.push(completion.clone());
        Ok(true)
    }

    async fn load_unlocks(&self, pubkey: &str) -> Result<Vec<DayUnlock>, AppError> {
        Ok(self
            .unlocks
            .borrow()
            .get(pubkey)
            .cloned()
            .unwrap_or_default())
    }
}

pub struct FakeLookup {
    pub answer: Result<bool, String>,
    pub calls: RefCell<Vec<(String, DateTime<Utc>)>>,
}

impl FakeLookup {
    pub fn new(answer: Result<bool, String>) -> Self {
        Self {
            answer,
            calls: RefCell::new(Vec::new()),
        }
    }
}

#[async_trait(?Send)]
impl EarliestEventLookup for FakeLookup {
    async fn has_event_before(
        &self,
        pubkey: &str,
        before: DateTime<Utc>,
    ) -> Result<bool, AppError> {
        self.calls.borrow_mut().push((pubkey.to_string(), before));
        self.answer.clone().map_err(AppError::Relay)
    }
}

pub struct FakeProtection(pub Result<Protection, String>);

#[async_trait(?Send)]
impl AccountProtection for FakeProtection {
    async fn protection(&self, _pubkey: &str) -> Result<Protection, AppError> {
        self.0.clone().map_err(AppError::Api)
    }
}

/// The schedule rows the migration seeds.
pub fn seeded_schedule() -> Vec<ScheduleEntry> {
    use divine_badges::quests::model::{Confirmation, Variant};
    include_str!("../../migrations/0010_quests.sql")
        .lines()
        .map(str::trim)
        .filter(|line| {
            line.starts_with('(') && (line.contains("'standard'") || line.contains("'protected'"))
        })
        .map(|line| {
            let line = line.trim_start_matches('(').trim_end_matches([',', ';']);
            let line = line.strip_suffix(')').unwrap();
            let fields: Vec<&str> = line.splitn(6, ", ").collect();
            let unquote = |field: &str| field.trim_matches('\'').to_string();
            ScheduleEntry {
                day: fields[0].parse().unwrap(),
                variant: Variant::parse(&unquote(fields[1])).unwrap(),
                quest_id: unquote(fields[2]),
                confirmation: Confirmation::parse(&unquote(fields[3])).unwrap(),
                target: fields[4].parse().ok(),
                params: match serde_json::from_str(&unquote(fields[5])).unwrap() {
                    serde_json::Value::Object(map) => map,
                    other => panic!("params not an object: {other}"),
                },
            }
        })
        .collect()
}
