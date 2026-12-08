//! The write half of the attendant LLM-assist switches (#3239).
//!
//! `GET /api/attendance/llm/config/{bot}` has always answered the five
//! switches; until now nothing wrote them, so the Settings > Agent editor had
//! nothing to call and every switch stayed frozen at its imported value.
//!
//! `PUT` takes the same field names the `GET` answers:
//!
//! ```json
//! { "smart_replies_enabled": true }
//! ```
//!
//! Any subset of the five is accepted, one switch per request, so a toggle that
//! fails answers for its own field. A body the runtime would not read back as
//! on/off is refused with `422 {"error": …, "field": …}` instead of being
//! stored and silently read as off.

use crate::llm_assist_config::{self, SwitchWriteError};
use crate::llm_assist_types::LlmAssistConfig;
use crate::AttendanceConfig;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use log::{info, warn};
use std::sync::Arc;

/// `PUT /api/attendance/llm/config/{bot_id}` — save the switches an operator
/// changed, and answer the switches the runtime now reads.
pub async fn put_llm_config(
    State(config): State<Arc<AttendanceConfig>>,
    Path(bot_reference): Path<String>,
    Json(body): Json<serde_json::Value>,
) -> (StatusCode, Json<serde_json::Value>) {
    let updates = match llm_assist_config::parse_updates(&body) {
        Ok(updates) => updates,
        Err(error) => return refused(&error),
    };
    info!(
        "Saving attendant switches for '{}': {}",
        bot_reference,
        updates
            .iter()
            .map(|update| format!("{}={}", update.field, update.enabled))
            .collect::<Vec<_>>()
            .join(", ")
    );
    match llm_assist_config::save_switches(&config, &bot_reference, updates).await {
        Ok((bot_id, settings)) => {
            let mut answer = switches_json(&settings);
            answer["bot_id"] = serde_json::Value::from(bot_id.to_string());
            (StatusCode::OK, Json(answer))
        }
        Err(error) => refused(&error),
    }
}

/// The five switches plus `any_enabled`, the exact shape the `GET` answers.
pub fn switches_json(settings: &LlmAssistConfig) -> serde_json::Value {
    serde_json::json!({
        "tips_enabled": settings.tips_enabled,
        "polish_enabled": settings.polish_enabled,
        "smart_replies_enabled": settings.smart_replies_enabled,
        "auto_summary_enabled": settings.auto_summary_enabled,
        "sentiment_enabled": settings.sentiment_enabled,
        "any_enabled": settings.any_enabled()
    })
}

/// Map a refused write to its status and body. A value error keeps its field so
/// the editor can mark the row that was refused.
fn refused(error: &SwitchWriteError) -> (StatusCode, Json<serde_json::Value>) {
    let status = match error {
        SwitchWriteError::UnknownField(_)
        | SwitchWriteError::NotBoolean(_)
        | SwitchWriteError::NoFields => StatusCode::UNPROCESSABLE_ENTITY,
        SwitchWriteError::BotNotFound(_) => StatusCode::NOT_FOUND,
        SwitchWriteError::Store(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    if matches!(error, SwitchWriteError::Store(_)) {
        // Database detail stays in the log; the client gets the code only.
        warn!("attendant switches: write failed: {}", error.detail());
    }
    let mut body = serde_json::json!({ "error": error.code() });
    if let Some(field) = error.field() {
        body["field"] = serde_json::Value::from(field);
    }
    (status, Json(body))
}

#[cfg(test)]
#[path = "llm_assist_write_tests.rs"]
mod write_tests;
