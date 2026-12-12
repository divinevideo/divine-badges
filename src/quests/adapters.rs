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
        let filter = serde_json::json!({
            "authors": [pubkey],
            "until": before.timestamp(),
            "limit": 1,
        });
        let events = self.relay.query(filter, EARLIEST_EVENT_TIMEOUT).await?;
        Ok(!events.is_empty())
    }
}

/// Answers `Unknown` until Keycast offers a scoped minor-status read
/// (divinevideo/divine-badges#37), so every account gets the standard schedule.
pub struct StubAccountProtection;

#[async_trait(?Send)]
impl AccountProtection for StubAccountProtection {
    async fn protection(&self, _pubkey: &str) -> Result<Protection, AppError> {
        Ok(Protection::Unknown)
    }
}
