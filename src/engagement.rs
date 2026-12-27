//! Builds the campaigns divine-engagement creates when an award completes.
//!
//! This module decides only what to say and to whom. Consent, quiet hours,
//! caps, and device validity are divine-push-service's decisions, and the
//! delivery gate and global pause remain divine-engagement's.

use chrono::{Duration, NaiveDate};
use serde::Serialize;

use crate::models::AwardRun;
use crate::showcase_2026::{Showcase2026Snapshot, ShowcaseCreator};

pub const SHOWCASE_2026_PUSH_EXPIRES_AT: &str = "2027-01-08T00:00:00Z";

/// The request body for `POST /api/internal/campaigns`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomatedCampaign {
    pub automation_key: String,
    pub name: String,
    pub category: String,
    pub title: String,
    pub body: String,
    pub tap_target_type: String,
    pub tap_target_value: String,
    pub segment_type: String,
    pub motivation: String,
    pub success_metric: String,
    pub guardrail_metric: String,
    pub expires_at: String,
    pub holdout_basis_points: u32,
    pub recipients: Vec<String>,
    /// Per-recipient copy for digest campaigns. Empty for ordinary campaigns,
    /// and skipped when serializing, so their payloads stay byte-identical.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub personalized_recipients: Vec<PersonalizedRecipient>,
}

/// One recipient's own copy, used only where the revision declares
/// personalization. The revision's approved template remains the fallback.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonalizedRecipient {
    pub pubkey: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub body: String,
}

/// The winner's own name, or neutral copy when the profile has none.
fn winner_label(run: &AwardRun) -> &str {
    run.winner_display_name
        .as_deref()
        .or(run.winner_name.as_deref())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("Today's Diviner")
}

/// A campaign expires at the end of the UTC day it announces: a Diviner
/// notification arriving two days late is worse than one that never arrives.
///
/// Only the daily award has campaigns: the copy and keys speak of "today",
/// and a week or month key is not a date.
fn expires_at(run: &AwardRun) -> Option<String> {
    if run.period_type != "day" {
        return None;
    }
    announce_day_expiry(&run.period_key)
}

/// The end of the UTC day a closed daily period is announced on, or `None`
/// when `period_key` is not a date.
///
/// Day D is only closed once it has ended, so its campaigns are created and
/// announced on D+1 and expire when D+1 ends. Expiring at the end of D itself
/// would make every campaign expired on arrival.
pub fn announce_day_expiry(period_key: &str) -> Option<String> {
    let day = NaiveDate::parse_from_str(period_key, "%F").ok()?;
    let announce_day_end = day.checked_add_signed(Duration::days(2))?;
    Some(format!("{}T00:00:00Z", announce_day_end.format("%F")))
}

/// Tell the winner they won.
pub fn winner_campaign(run: &AwardRun) -> Option<AutomatedCampaign> {
    let winner = run.winner_pubkey.as_deref()?;
    let expires_at = expires_at(run)?;

    Some(AutomatedCampaign {
        automation_key: format!("diviner-day-{}-winner", run.period_key),
        name: format!("Diviner of the Day {} — winner", run.period_key),
        category: "engagement".to_string(),
        title: "You are today's Diviner".to_string(),
        body: "You are today's Diviner. Your badge is waiting, and people are on their way to your profile.".to_string(),
        tap_target_type: "app_route".to_string(),
        tap_target_value: format!("/profile/{winner}"),
        segment_type: "explicit_pubkey_list".to_string(),
        motivation: "Tell the person who won that they won.".to_string(),
        success_metric: "Winner opens their badge".to_string(),
        guardrail_metric: "Campaign opt-out rate".to_string(),
        expires_at,
        holdout_basis_points: 0,
        recipients: vec![winner.to_string()],
        personalized_recipients: Vec::new(),
    })
}

/// Send everyone else to the winner's profile.
pub fn broadcast_campaign(run: &AwardRun) -> Option<AutomatedCampaign> {
    let winner = run.winner_pubkey.as_deref()?;
    let expires_at = expires_at(run)?;
    let label = winner_label(run);

    Some(AutomatedCampaign {
        automation_key: format!("diviner-day-{}-broadcast", run.period_key),
        name: format!("Diviner of the Day {} — broadcast", run.period_key),
        category: "engagement".to_string(),
        title: "Diviner of the Day".to_string(),
        body: format!("{label} is today's Diviner. Go see what they made."),
        tap_target_type: "app_route".to_string(),
        tap_target_value: format!("/profile/{winner}"),
        segment_type: "opted_in_push_audience".to_string(),
        motivation:
            "Send the day's winner an audience, and give everyone else a reason to open the app."
                .to_string(),
        success_metric: "Diviner profile visits".to_string(),
        guardrail_metric: "Campaign opt-out rate".to_string(),
        expires_at,
        holdout_basis_points: 0,
        recipients: Vec::new(),
        personalized_recipients: Vec::new(),
    })
}

fn showcase_winner_label(winner: &ShowcaseCreator) -> &str {
    let display_name = winner.display_name.trim();
    if !display_name.is_empty() {
        return display_name;
    }
    let name = winner.name.trim();
    if !name.is_empty() {
        return name;
    }
    "2026's Diviner"
}

/// Notify the 2026 Top 10 creators with personalized rank and badge copy.
pub fn showcase_2026_top10_campaign(snapshot: &Showcase2026Snapshot) -> AutomatedCampaign {
    let personalized_recipients = snapshot
        .entries
        .iter()
        .map(|entry| {
            let (title, body) = if entry.rank == 1 {
                (
                    Some("You're Diviner of the Year 2026!".to_string()),
                    "You finished #1 on Divine in 2026. See your Diviner of the Year 2026 and Top 10 badges at badges.divine.video/2026.".to_string(),
                )
            } else {
                (
                    Some("You made the 2026 Top 10!".to_string()),
                    format!(
                        "You finished #{} on Divine in 2026. See your Top 10 Diviner 2026 badge at badges.divine.video/2026.",
                        entry.rank
                    ),
                )
            };
            PersonalizedRecipient {
                pubkey: entry.pubkey.clone(),
                title,
                body,
            }
        })
        .collect();

    AutomatedCampaign {
        automation_key: "diviner-year-2026-top10".to_string(),
        name: "Diviner of the Year 2026 — Top 10".to_string(),
        category: "engagement".to_string(),
        title: "You made the 2026 Top 10!".to_string(),
        body: "See your 2026 Diviner badges and highlights at badges.divine.video/2026."
            .to_string(),
        tap_target_type: "app_route".to_string(),
        tap_target_value: "/following/new".to_string(),
        segment_type: "explicit_pubkey_list".to_string(),
        motivation:
            "Celebrate 2026's Diviner of the Year and Top 10 creators with their rank and badges."
                .to_string(),
        success_metric: "Top 10 creator opens their profile and badges".to_string(),
        guardrail_metric: "Campaign opt-out rate".to_string(),
        expires_at: SHOWCASE_2026_PUSH_EXPIRES_AT.to_string(),
        holdout_basis_points: 0,
        recipients: Vec::new(),
        personalized_recipients,
    }
}

/// Announce the 2026 Diviner of the Year to the opted-in push audience.
pub fn showcase_2026_broadcast_campaign(snapshot: &Showcase2026Snapshot) -> AutomatedCampaign {
    let winner = snapshot.winner();
    let label = showcase_winner_label(winner);

    AutomatedCampaign {
        automation_key: "diviner-year-2026-broadcast".to_string(),
        name: "Diviner of the Year 2026 — broadcast".to_string(),
        category: "engagement".to_string(),
        title: "Diviner of the Year 2026".to_string(),
        body: format!(
            "{label} is Diviner of the Year 2026! Meet the Top 10 at badges.divine.video/2026."
        ),
        tap_target_type: "app_route".to_string(),
        tap_target_value: format!("/profile/{}", winner.pubkey),
        segment_type: "opted_in_push_audience".to_string(),
        motivation:
            "Send 2026's Diviner of the Year an audience and invite the community to celebrate the Top 10."
                .to_string(),
        success_metric: "Diviner profile visits and showcase views".to_string(),
        guardrail_metric: "Campaign opt-out rate".to_string(),
        expires_at: SHOWCASE_2026_PUSH_EXPIRES_AT.to_string(),
        holdout_basis_points: 0,
        recipients: Vec::new(),
        personalized_recipients: Vec::new(),
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm_client {
    use async_trait::async_trait;
    use wasm_bindgen::JsValue;
    use worker::{Fetch, Headers, Method, Request, RequestInit};

    use super::AutomatedCampaign;
    use crate::error::AppError;
    use crate::ports::CampaignClient;

    #[derive(Debug, Clone)]
    pub struct WasmCampaignClient {
        base_url: String,
        access_client_id: String,
        access_client_secret: String,
    }

    impl WasmCampaignClient {
        pub fn new(
            base_url: String,
            access_client_id: String,
            access_client_secret: String,
        ) -> Self {
            Self {
                base_url,
                access_client_id,
                access_client_secret,
            }
        }
    }

    #[async_trait(?Send)]
    impl CampaignClient for WasmCampaignClient {
        async fn create_campaign(&self, campaign: &AutomatedCampaign) -> Result<(), AppError> {
            let body =
                serde_json::to_string(campaign).map_err(|err| AppError::Api(err.to_string()))?;
            let url = format!(
                "{}/api/internal/campaigns",
                self.base_url.trim_end_matches('/')
            );

            let mut init = RequestInit::new();
            init.with_method(Method::Post);
            init.with_body(Some(JsValue::from_str(&body)));

            let headers = Headers::new();
            headers
                .set("Content-Type", "application/json")
                .map_err(|err| AppError::Api(err.to_string()))?;
            headers
                .set("CF-Access-Client-Id", &self.access_client_id)
                .map_err(|err| AppError::Api(err.to_string()))?;
            headers
                .set("CF-Access-Client-Secret", &self.access_client_secret)
                .map_err(|err| AppError::Api(err.to_string()))?;
            init.with_headers(headers);

            let request = Request::new_with_init(&url, &init)
                .map_err(|err| AppError::Api(err.to_string()))?;
            let response = Fetch::Request(request)
                .send()
                .await
                .map_err(|err| AppError::Api(err.to_string()))?;
            let status = response.status_code();
            if !(200..300).contains(&status) {
                return Err(AppError::Api(format!(
                    "engagement campaign request failed with {status}"
                )));
            }
            Ok(())
        }
    }

    /// A client that never sends. Used when the engagement API is unconfigured.
    #[derive(Debug, Clone, Default)]
    pub struct NoopCampaignClient;

    #[async_trait(?Send)]
    impl CampaignClient for NoopCampaignClient {
        async fn create_campaign(&self, _campaign: &AutomatedCampaign) -> Result<(), AppError> {
            Ok(())
        }
    }

    /// The concrete campaign client the Worker runs with: active when the
    /// engagement API and its Access credentials are configured, a no-op
    /// otherwise.
    #[derive(Debug, Clone)]
    pub enum EngagementCampaignClient {
        Active(Box<WasmCampaignClient>),
        Disabled(NoopCampaignClient),
    }

    impl EngagementCampaignClient {
        pub fn from_config(config: &crate::config::AppConfig) -> Self {
            match config.engagement_api() {
                Some((base_url, client_id, client_secret)) => {
                    Self::Active(Box::new(WasmCampaignClient::new(
                        base_url.to_string(),
                        client_id.to_string(),
                        client_secret.to_string(),
                    )))
                }
                None => Self::Disabled(NoopCampaignClient),
            }
        }
    }

    #[async_trait(?Send)]
    impl CampaignClient for EngagementCampaignClient {
        async fn create_campaign(&self, campaign: &AutomatedCampaign) -> Result<(), AppError> {
            match self {
                Self::Active(client) => client.create_campaign(campaign).await,
                Self::Disabled(client) => client.create_campaign(campaign).await,
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm_client::{EngagementCampaignClient, NoopCampaignClient, WasmCampaignClient};
