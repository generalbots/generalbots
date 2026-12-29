//! HTTP handlers for scheduled workbook PDF report routes (#4841).

use std::sync::Arc;

use axum::{
    body::Bytes,
    extract::{Extension, Path, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    Json,
};
use botsheet_core::report_schedule::{
    preview_report_occurrence, ReportScheduleTimePolicy,
};
use serde_json::{json, Value};

use super::{
    bad_request, forbidden, internal, load_sheet_session, not_found, recipient_values,
    run_schedule, schedule_json, store, tick_due, unprocessable, DeleteScheduleBody, RunBody,
    ScheduleQuery, SaveScheduleBody, ScheduleRecord, TickBody,
};
use super::delivery::find_run_storage_key;
use crate::auth::{resolve_user_id, resolve_user_name, SheetError, SheetUser};
use crate::pdf::ReportRange;
use crate::state::SheetState;

pub async fn handle_list_report_schedules(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Query(query): Query<ScheduleQuery>,
) -> Result<Json<Value>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let requested = query
        .sheet_id
        .or(query.id)
        .ok_or_else(|| bad_request("sheet_id_required", "sheet_id is required"))?;
    let (sheet_id, _sheet) = load_sheet_session(&state, &user_id, &requested).await?;
    let pool = store::pool().map_err(|error| internal("pool", error.as_str()))?;
    let records = store::list_for_sheet(&pool, &sheet_id).map_err(|error| internal("list", error.as_str()))?;
    let schedules: Vec<Value> = records.iter().map(schedule_json).collect();
    Ok(Json(json!({
        "success": true,
        "sheet_id": sheet_id,
        "schedules": schedules,
        "localOnly": false,
    })))
}

pub async fn handle_save_report_schedule(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(body): Json<SaveScheduleBody>,
) -> Result<Json<Value>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let user_name = resolve_user_name(user.as_deref())?;
    let requested = body
        .sheet_id
        .ok_or_else(|| bad_request("sheet_id_required", "sheet_id is required"))?;
    let (sheet_id, sheet) = load_sheet_session(&state, &user_id, &requested).await?;
    if !botsheet_core::state::can_write_sheet(&user_id, &sheet) {
        return Err(forbidden(
            "sheet_acl_denied",
            "Only the workbook owner or an editor can manage report schedules",
        ));
    }
    let name = body
        .name
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.chars().count() <= 120)
        .ok_or_else(|| unprocessable("sheet-rpt-policy-name-missing", "Enter a report name."))?
        .to_string();
    let range = ReportRange::parse(body.source_range.as_deref().unwrap_or_default())
        .map_err(|_| unprocessable("invalid_range", "Enter a valid range such as A1:H60."))?
        .to_a1();
    let format = body
        .format
        .unwrap_or_else(|| "PDF".to_string())
        .trim()
        .to_ascii_uppercase();
    if !matches!(format.as_str(), "PDF" | "XLSX" | "CSV") {
        return Err(unprocessable("sheet-rpt-policy-format-invalid", "Choose PDF, XLSX or CSV."));
    }
    let frequency = body
        .frequency
        .unwrap_or_else(|| "daily".to_string())
        .trim()
        .to_ascii_lowercase();
    if !matches!(frequency.as_str(), "daily" | "weekly" | "monthly") {
        return Err(unprocessable("sheet-rpt-policy-frequency-invalid", "Choose daily, weekly or monthly."));
    }
    let time_of_day = body
        .time_of_day
        .unwrap_or_else(|| "09:00".to_string())
        .trim()
        .to_string();
    let timezone = body
        .timezone
        .unwrap_or_else(|| "UTC".to_string())
        .trim()
        .to_string();
    let skipped_policy = body
        .skipped_policy
        .unwrap_or_else(|| "skip".to_string())
        .trim()
        .to_ascii_lowercase();
    let repeated_policy = body
        .repeated_policy
        .unwrap_or_else(|| "first".to_string())
        .trim()
        .to_ascii_lowercase();
    let day_of_week = Some(body.day_of_week.unwrap_or(1));
    let day_of_month = Some(body.day_of_month.unwrap_or(1));
    let policy = ReportScheduleTimePolicy {
        frequency: frequency.clone(),
        time_of_day: time_of_day.clone(),
        day_of_week,
        day_of_month,
        timezone: timezone.clone(),
        skipped_policy: skipped_policy.clone(),
        repeated_policy: repeated_policy.clone(),
    };
    let now_ms = chrono::Utc::now().timestamp_millis();
    let preview = preview_report_occurrence(&policy, now_ms).map_err(|code| {
        if code == "invalid-timezone" {
            unprocessable("sheet-rpt-policy-timezone-invalid", "Choose a valid IANA time zone.")
        } else if code == "invalid-time" {
            unprocessable("sheet-rpt-policy-time-invalid", "Enter a valid time (HH:MM).")
        } else {
            unprocessable("sheet-rpt-sched-policy-invalid", "Report schedule time policy is invalid.")
        }
    })?;
    let recipients = match body.recipients.as_ref() {
        Some(value) => recipient_values(Some(value)),
        None => Err("invalid-recipients".to_string()),
    }
    .map_err(|_| unprocessable("sheet-rpt-policy-recipients-invalid", "Enter at least one valid email address."))?;
    let pool = store::pool().map_err(|error| internal("pool", error.as_str()))?;
    let existing_by_id = if let Some(id) = body.id.as_deref() {
        store::get(&pool, id).map_err(|error| internal("lookup", error.as_str()))?
    } else {
        None
    };
    let existing_id = match existing_by_id {
        Some(record) if record.sheet_id == sheet_id => Some(record.id),
        Some(_) => return Err(not_found()),
        None => store::find_id_by_name(&pool, &sheet_id, &name)
            .map_err(|error| internal("lookup name", error.as_str()))?,
    };
    let schedule_id = existing_id.unwrap_or_else(|| format!("policy-{}", uuid::Uuid::new_v4().simple()));
    let previous = store::get(&pool, &schedule_id).map_err(|error| internal("lookup", error.as_str()))?;
    let acl = serde_json::to_value(&sheet.acl).unwrap_or_else(|_| json!({}));
    let record = ScheduleRecord {
        id: schedule_id,
        sheet_id: sheet_id.clone(),
        owner_id: if sheet.owner_id.trim().is_empty() { user_id.clone() } else { sheet.owner_id.clone() },
        created_by: user_id.clone(),
        created_by_name: user_name,
        name,
        source_range: range,
        format,
        frequency,
        time_of_day,
        day_of_week,
        day_of_month,
        timezone,
        recipients,
        acl,
        enabled: body.enabled.unwrap_or(true),
        skipped_policy,
        repeated_policy,
        next_run_ms: preview.next_ms,
        created_at: previous.map(|item| item.created_at).unwrap_or_else(chrono::Utc::now),
        updated_at: chrono::Utc::now(),
    };
    store::upsert(&pool, &record).map_err(|error| internal("upsert", error.as_str()))?;
    Ok(Json(schedule_json(&record)))
}

pub async fn handle_delete_report_schedule(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Query(query): Query<ScheduleQuery>,
    body: Bytes,
) -> Result<Json<Value>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let parsed: DeleteScheduleBody = if body.is_empty() {
        DeleteScheduleBody::default()
    } else {
        serde_json::from_slice(&body).unwrap_or_default()
    };
    let id = parsed
        .id
        .or(parsed.policy_id)
        .or(query.id)
        .or(query.policy_id)
        .ok_or_else(|| bad_request("id_required", "id is required"))?;
    let requested = parsed
        .sheet_id
        .or(query.sheet_id)
        .ok_or_else(|| bad_request("sheet_id_required", "sheet_id is required"))?;
    let (sheet_id, sheet) = load_sheet_session(&state, &user_id, &requested).await?;
    if !botsheet_core::state::can_write_sheet(&user_id, &sheet) {
        return Err(forbidden(
            "sheet_acl_denied",
            "Only the workbook owner or an editor can manage report schedules",
        ));
    }
    let pool = store::pool().map_err(|error| internal("pool", error.as_str()))?;
    let removed = store::delete(&pool, &id, &sheet_id).map_err(|error| internal("delete", error.as_str()))?;
    if removed == 0 {
        return Err((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Report schedule not found", "code": "sheet_report_schedule_not_found" })),
        ));
    }
    Ok(Json(json!({ "success": true, "id": id, "sheet_id": sheet_id })))
}

pub async fn handle_tick_report_schedules(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    body: Bytes,
) -> Result<Json<Value>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let payload: TickBody = if body.is_empty() {
        TickBody::default()
    } else {
        serde_json::from_slice(&body).unwrap_or_default()
    };
    let now_ms = payload.now_ms.unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
    let tick_at = if payload.force.unwrap_or(false) { i64::MAX / 2 } else { now_ms };
    let (sheet_id, results) = match payload.sheet_id {
        Some(requested) => {
            let (sheet_id, sheet) = load_sheet_session(&state, &user_id, &requested).await?;
            if !botsheet_core::state::can_write_sheet(&user_id, &sheet) {
                return Err(forbidden(
                    "sheet_acl_denied",
                    "Only the workbook owner or an editor can run report schedules",
                ));
            }
            let results = tick_due(&state, Some(&sheet_id), None, tick_at)
                .await
                .map_err(|error| internal("tick", error.as_str()))?;
            (sheet_id, results)
        }
        None => {
            let results = tick_due(&state, None, Some(&user_id), tick_at)
                .await
                .map_err(|error| internal("tick", error.as_str()))?;
            (String::new(), results)
        }
    };
    Ok(Json(json!({
        "success": true,
        "sheet_id": sheet_id,
        "now_ms": now_ms,
        "results": results,
    })))
}

pub async fn handle_run_report_schedule(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Json(payload): Json<RunBody>,
) -> Result<Json<Value>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let requested = payload
        .sheet_id
        .ok_or_else(|| bad_request("sheet_id_required", "sheet_id is required"))?;
    let id = payload
        .id
        .or(payload.policy_id)
        .ok_or_else(|| bad_request("id_required", "schedule id is required"))?;
    let (sheet_id, sheet) = load_sheet_session(&state, &user_id, &requested).await?;
    if !botsheet_core::state::can_write_sheet(&user_id, &sheet) {
        return Err(forbidden(
            "sheet_acl_denied",
            "Only the workbook owner or an editor can run report schedules",
        ));
    }
    let now_ms = payload.now_ms.unwrap_or_else(|| chrono::Utc::now().timestamp_millis());
    let result = run_schedule(&state, &sheet_id, &id, payload.due_ms, now_ms)
        .await
        .map_err(|error| {
            if error.contains("not found") {
                (
                    StatusCode::NOT_FOUND,
                    Json(json!({ "error": "Report schedule not found", "code": "sheet_report_schedule_not_found" })),
                )
            } else {
                internal("run", error.as_str())
            }
        })?;
    Ok(Json(result))
}

pub async fn handle_list_report_runs(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Query(query): Query<ScheduleQuery>,
) -> Result<Json<Value>, SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let requested = query
        .sheet_id
        .or(query.id)
        .ok_or_else(|| bad_request("sheet_id_required", "sheet_id is required"))?;
    let (sheet_id, _sheet) = load_sheet_session(&state, &user_id, &requested).await?;
    let pool = store::pool().map_err(|error| internal("pool", error.as_str()))?;
    let runs = store::list_runs(&pool, &sheet_id, 50).map_err(|error| internal("runs", error.as_str()))?;
    let deliveries = store::list_deliveries(&pool, &sheet_id).map_err(|error| internal("deliveries", error.as_str()))?;
    let audit = store::list_audit(&pool, &sheet_id).map_err(|error| internal("audit", error.as_str()))?;
    Ok(Json(json!({
        "success": true,
        "sheet_id": sheet_id,
        "runs": runs,
        "deliveries": deliveries,
        "audit": audit,
    })))
}

pub async fn handle_download_report_run(
    State(state): State<Arc<SheetState>>,
    user: Option<Extension<SheetUser>>,
    Path(run_id): Path<String>,
    Query(query): Query<ScheduleQuery>,
) -> Result<(HeaderMap, Vec<u8>), SheetError> {
    let user_id = resolve_user_id(user.as_deref())?;
    let requested = query
        .sheet_id
        .or(query.id)
        .ok_or_else(|| bad_request("sheet_id_required", "sheet_id is required"))?;
    let (sheet_id, _sheet) = load_sheet_session(&state, &user_id, &requested).await?;
    let pool = store::pool().map_err(|error| internal("pool", error.as_str()))?;
    let key = find_run_storage_key(&pool, &run_id, &sheet_id)
        .map_err(|error| internal("run pdf", error.as_str()))?
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "Report PDF not found", "code": "sheet_report_run_pdf_not_found" })),
            )
        })?;
    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "Drive not available" })),
        )
    })?;
    let bytes = drive.get_object("gbo", &key).await.map_err(|error| {
        log::warn!("report run PDF read failed for {key}: {error}");
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Report PDF not found", "code": "sheet_report_run_pdf_not_found" })),
        )
    })?;
    let mut headers = botsecurity_core::content_disposition::private_attachment_headers(
        &format!("report-{run_id}.pdf"),
    );
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/pdf"));
    Ok((headers, bytes))
}

