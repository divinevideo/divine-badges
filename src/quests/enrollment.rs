//! Enrollment, holdout and schedule-variant decisions (spec decisions 1 to 3).

use chrono::{DateTime, Duration, Utc};
use chrono_tz::Tz;
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::ports::{AccountProtection, EarliestEventLookup, Protection, QuestRepository};
use crate::quests::calendar::join;
use crate::quests::model::{Cohort, QuestAccount, Variant};

/// An account with a relay event older than this is not new.
pub const NEW_ACCOUNT_WINDOW_HOURS: i64 = 48;

#[derive(Debug, Error)]
pub enum EnrollError {
    /// The relay or the database could not answer; nothing was stored.
    #[error("enrollment unavailable: {0}")]
    Unavailable(String),
}

/// Whether an account falls in the measurement holdout. Deterministic per
/// pubkey: the first 8 bytes of `sha256("quest-holdout:" + pubkey)`, read as a
/// fraction of 2^64, are compared with `percent`.
pub fn in_holdout(pubkey: &str, percent: u8) -> bool {
    let digest = Sha256::digest(format!("quest-holdout:{pubkey}"));
    let mut prefix = [0u8; 8];
    prefix.copy_from_slice(&digest[..8]);
    let position = u128::from(u64::from_be_bytes(prefix)) * 100;
    position < u128::from(percent.min(100)) << 64
}

/// Load the account, or enroll it on its first request.
///
/// A new enrollment checks the relay for events older than 48 hours. If the
/// relay fails, nothing is stored, so the next request tries again. When two
/// first requests race, both return the row that was stored first.
pub async fn enroll_or_load(
    repo: &(impl QuestRepository + ?Sized),
    lookup: &(impl EarliestEventLookup + ?Sized),
    pubkey: &str,
    tz: Tz,
    now: DateTime<Utc>,
    holdout_percent: u8,
) -> Result<QuestAccount, EnrollError> {
    if let Some(account) = repo.load_account(pubkey).await.map_err(unavailable)? {
        return Ok(account);
    }
    let cutoff = now - Duration::hours(NEW_ACCOUNT_WINDOW_HOURS);
    let existing = lookup
        .has_event_before(pubkey, cutoff)
        .await
        .map_err(unavailable)?;
    let cohort = if existing {
        Cohort::NotEligible
    } else if in_holdout(pubkey, holdout_percent) {
        Cohort::Holdout
    } else {
        Cohort::Quest
    };
    // Nonparticipants have no local calendar. Keep their cohort without
    // retaining their location in either zone field or the derived dates.
    let tz = if cohort == Cohort::Quest {
        tz
    } else {
        chrono_tz::UTC
    };
    let (join_date, deadline) = join(now, tz);
    let account = QuestAccount {
        pubkey: pubkey.to_string(),
        cohort,
        tz: tz.name().to_string(),
        enroll_tz: tz.name().to_string(),
        join_date,
        joined_at: now,
        deadline,
        max_day: 1,
        featuring_opt_in: false,
    };
    repo.insert_account_if_absent(&account)
        .await
        .map_err(unavailable)
}

/// The schedule an account gets right now. A lookup error fails closed to
/// `Protected`; no signal (`Unknown`) gets the standard schedule.
pub async fn schedule_variant(
    protection: &(impl AccountProtection + ?Sized),
    pubkey: &str,
) -> Variant {
    match protection.protection(pubkey).await {
        Ok(Protection::NotProtected) | Ok(Protection::Unknown) => Variant::Standard,
        Ok(Protection::Protected) | Err(_) => Variant::Protected,
    }
}

fn unavailable(error: crate::error::AppError) -> EnrollError {
    EnrollError::Unavailable(error.to_string())
}
