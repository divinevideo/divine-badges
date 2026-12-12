//! Route classification and error bodies for the quest endpoints.

use serde_json::{json, Value};

pub const QUEST_PATH_PREFIX: &str = "/v1/quests";
pub const THIRTY_DAYS_BASE: &str = "/v1/quests/thirty-days";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestRoute {
    Progress,
    Reports,
    Featuring,
    MethodNotAllowed,
    NotFound,
}

/// `None` when the path is not under `/v1/quests`.
pub fn classify_quest_route(path: &str, method: &str) -> Option<QuestRoute> {
    let rest = path.strip_prefix(QUEST_PATH_PREFIX)?;
    if !(rest.is_empty() || rest.starts_with('/')) {
        return None;
    }
    let route = match path.strip_prefix(THIRTY_DAYS_BASE) {
        Some("/progress") => (QuestRoute::Progress, "GET"),
        Some("/reports") => (QuestRoute::Reports, "POST"),
        Some("/featuring") => (QuestRoute::Featuring, "PUT"),
        _ => return Some(QuestRoute::NotFound),
    };
    Some(if route.1 == method {
        route.0
    } else {
        QuestRoute::MethodNotAllowed
    })
}

/// `{"error":{"code":..,"message":..}}`, the contract's error body.
pub fn error_body(code: &str, message: &str) -> Value {
    json!({ "error": { "code": code, "message": message } })
}
