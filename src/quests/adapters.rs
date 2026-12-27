//! Worker adapters for the quest ports.

use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};

use crate::error::AppError;
use crate::ports::{AccountProtection, EarliestEventLookup, Protection};
use crate::relay_client::WasmRelayClient;

/// How long the eligibility check waits for the relay.
pub const EARLIEST_EVENT_TIMEOUT: Duration = Duration::from_secs(5);

pub struct RelayEarliestEventLookup<'a> {
    relay: &'a WasmRelayClient,
}

impl<'a> RelayEarliestEventLookup<'a> {
    pub fn new(relay: &'a WasmRelayClient) -> Self {
        Self { relay }
    }
}

#[async_trait(?Send)]
impl EarliestEventLookup for RelayEarliestEventLookup<'_> {
    async fn has_event_before(
        &self,
        pubkey: &str,
        before: DateTime<Utc>,
    ) -> Result<bool, AppError> {
        // NIP-01's until is inclusive and event timestamps are whole seconds.
        let until = before.timestamp() - i64::from(before.timestamp_subsec_nanos() == 0);
        let filter = serde_json::json!({
            "authors": [pubkey],
            "until": until,
            "limit": 1,
        });
        let events = self.relay.query(filter, EARLIEST_EVENT_TIMEOUT).await?;
        for event in &events {
            if event.pubkey != pubkey
                || event.created_at > until
                || !event
                    .verified_id()
                    .is_some_and(|id| event.verifies_signature(&id))
            {
                return Err(AppError::Relay(
                    "invalid event in quest eligibility response".into(),
                ));
            }
        }
        Ok(!events.is_empty())
    }
}

/// Answers `Unknown` until Keycast offers a scoped minor-status read
/// (divinevideo/divine-badges#37), so every account gets the standard schedule.
// TODO(divinevideo/divine-badges#37): Replace the stub before enabling quests.
pub struct StubAccountProtection;

#[async_trait(?Send)]
impl AccountProtection for StubAccountProtection {
    async fn protection(&self, _pubkey: &str) -> Result<Protection, AppError> {
        Ok(Protection::Unknown)
    }
}
