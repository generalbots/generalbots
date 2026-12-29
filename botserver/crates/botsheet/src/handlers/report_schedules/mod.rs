//! Scheduled workbook PDF report routes (#4841).
//!
//! Storage, ownership and permission checks follow the sheet handlers: every
//! route resolves the verified `SheetUser`, loads the workbook through the
//! live session ACL (which re-checks revoked shares), and mutating routes
//! require owner/editor write access. The browser uses the shared cookie
//! transport, so the global `/api/sheet` CSRF middleware remains enforced.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::http::StatusCode;
use axum::Json;
use botsheet_core::report_schedule::{
    normalize_report_recipients, preview_report_occurrence, ReportScheduleTimePolicy,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::auth::SheetError;
use crate::state::SheetState;

mod delivery;
mod execute;
mod handlers;
mod load_hook;
mod store;
pub use execute::{run_schedule, tick_due};
pub use handlers::*;
pub use load_hook::handle_load_sheet_with_schedules;
pub use store::ScheduleRecord;

static SCHEDULER_STARTED: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Deserialize, Default)]
pub struct ScheduleQuery {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, alias = "sheetId")]
    pub sheet_id: Option<String>,
    #[serde(default)]
    pub policy_id: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct SaveScheduleBody {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, alias = "sheetId")]
    pub sheet_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, alias = "sourceRange", alias = "range")]
    pub source_range: Option<String>,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub frequency: Option<String>,
    #[serde(default, alias = "timeOfDay", alias = "time")]
    pub time_of_day: Option<String>,
    #[serde(default, alias = "dayOfWeek")]
    pub day_of_week: Option<i32>,
    #[serde(default, alias = "dayOfMonth")]
    pub day_of_month: Option<i32>,
    #[serde(default, alias = "timeZone", alias = "tz")]
    pub timezone: Option<String>,
    #[serde(default, alias = "recipientList")]
    pub recipients: Option<Value>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default, alias = "skippedPolicy", alias = "skipped")]
    pub skipped_policy: Option<String>,
    #[serde(default, alias = "repeatedPolicy", alias = "repeated")]
    pub repeated_policy: Option<String>,
    #[serde(default)]
    pub owner_id: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct DeleteScheduleBody {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default, alias = "sheetId")]
    pub sheet_id: Option<String>,
    #[serde(default)]
    pub policy_id: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
pub struct TickBody {
    #[serde(default, alias = "sheetId")]
    pub sheet_id: Option<String>,
    #[serde(default, alias = "nowMs")]
    pub now_ms: Option<i64>,
    #[serde(default)]
    pub force: Option<bool>,
}

#[derive(Debug, Deserialize, Default)]
pub struct RunBody {
    #[serde(default, alias = "sheetId")]
    pub sheet_id: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub policy_id: Option<String>,
    #[serde(default, alias = "nowMs")]
    pub now_ms: Option<i64>,
    #[serde(default, alias = "dueMs", alias = "scheduled_for_ms")]
    pub due_ms: Option<i64>,
}

fn bad_request(code: &str, message: &str) -> SheetError {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": message, "code": code })),
    )
}

fn unprocessable(code: &str, message: &str) -> SheetError {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({ "error": message, "code": code })),
    )
}

fn not_found() -> SheetError {
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": "Sheet not found", "code": "sheet_not_found" })),
    )
}

fn forbidden(code: &str, message: &str) -> SheetError {
    (
        StatusCode::FORBIDDEN,
        Json(json!({ "error": message, "code": code })),
    )
}

fn internal(context: &str, error: &str) -> SheetError {
    log::warn!("sheet report schedules {context}: {error}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({
            "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                error, "botsheet::handlers::report_schedules", None
            ),
            "code": "sheet_report_schedule_failed",
        })),
    )
}

async fn load_sheet_session(
    state: &Arc<SheetState>,
    user_id: &str,
    requested: &str,
) -> Result<(String, botsheet_core::types::Spreadsheet), SheetError> {
    let sheet_id = botsheet_core::state::resolve_sheet_id(state, user_id, requested).await;
    if sheet_id.is_empty() || sheet_id == "current" {
        return Err(not_found());
    }
    let session = state
        .sessions
        .get_or_load(state, user_id, &sheet_id)
        .await
        .map_err(crate::handlers::sheet_load_error)?;
    let sheet = session.sheet.read().await.clone();
    Ok((sheet_id, sheet))
}

fn time_policy_from_record(record: &ScheduleRecord) -> ReportScheduleTimePolicy {
    ReportScheduleTimePolicy {
        frequency: record.frequency.clone(),
        time_of_day: record.time_of_day.clone(),
        day_of_week: record.day_of_week,
        day_of_month: record.day_of_month,
        timezone: record.timezone.clone(),
        skipped_policy: record.skipped_policy.clone(),
        repeated_policy: record.repeated_policy.clone(),
    }
}

pub fn schedule_json(record: &ScheduleRecord) -> Value {
    let preview = preview_report_occurrence(
        &time_policy_from_record(record),
        record.next_run_ms.saturating_sub(1),
    )
    .ok();
    json!({
        "id": record.id,
        "sheet_id": record.sheet_id,
        "sheetId": record.sheet_id,
        "owner_id": record.owner_id,
        "ownerId": record.owner_id,
        "created_by": record.created_by,
        "createdBy": record.created_by,
        "created_by_name": record.created_by_name,
        "name": record.name,
        "source_range": record.source_range,
        "sourceRange": record.source_range,
        "format": record.format,
        "frequency": record.frequency,
        "time_of_day": record.time_of_day,
        "timeOfDay": record.time_of_day,
        "day_of_week": record.day_of_week,
        "dayOfWeek": record.day_of_week,
        "day_of_month": record.day_of_month,
        "dayOfMonth": record.day_of_month,
        "timezone": record.timezone,
        "recipients": record.recipients,
        "recipientList": record.recipients.join(", "),
        "acl": record.acl,
        "enabled": record.enabled,
        "skipped_policy": record.skipped_policy,
        "skippedPolicy": record.skipped_policy,
        "repeated_policy": record.repeated_policy,
        "repeatedPolicy": record.repeated_policy,
        "next_run_ms": record.next_run_ms,
        "nextRunMs": record.next_run_ms,
        "next_run": record.next_run_ms,
        "nextRun": record.next_run_ms,
        "next_run_at": record.next_run_ms,
        "nextRunAt": record.next_run_ms,
        "nextRunLocal": preview.as_ref().map(|value| value.next_local.clone()).unwrap_or_default(),
        "created_at": record.created_at,
        "updated_at": record.updated_at,
    })
}

fn recipient_values(raw: Option<&Value>) -> Result<Vec<String>, String> {
    let list = match raw {
        Some(Value::String(text)) => botsheet_core::report_schedule::split_recipient_list(text),
        Some(Value::Array(items)) => {
            let mut out = Vec::new();
            for item in items {
                let Some(text) = item.as_str() else {
                    return Err("invalid-recipients".to_string());
                };
                out.push(text.to_string());
            }
            out
        }
        _ => return Err("invalid-recipients".to_string()),
    };
    normalize_report_recipients(&list)
}

pub fn spawn_report_scheduler(state: Arc<SheetState>) {
    if SCHEDULER_STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    if tokio::runtime::Handle::try_current().is_err() {
        SCHEDULER_STARTED.store(false, Ordering::SeqCst);
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        loop {
            let now_ms = chrono::Utc::now().timestamp_millis();
            match tick_due(&state, None, None, now_ms).await {
                Ok(results) => {
                    let delivered = results
                        .iter()
                        .filter(|item| item.get("status").and_then(Value::as_str) == Some("delivered"))
                        .count();
                    if delivered > 0 {
                        log::info!("sheet report scheduler delivered {delivered} report(s)");
                    }
                }
                Err(error) => log::warn!("sheet report scheduler tick failed: {error}"),
            }
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
    });
}

pub fn delete_for_sheet(sheet_id: &str) {
    match store::pool() {
        Ok(pool) => {
            if let Err(error) = store::delete_for_sheet(&pool, sheet_id) {
                log::warn!("delete report schedules for sheet {sheet_id}: {error}");
            }
        }
        Err(error) => log::warn!("delete report schedules pool unavailable: {error}"),
    }
}
