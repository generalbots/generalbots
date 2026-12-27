//! #4109 — save one section of a review as a draft and/or share it. A stale
//! expected version is refused with 409 so the caller can keep its local text.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::RunQueryDsl;
use uuid::Uuid;

use crate::db;
use crate::handlers::resolve_branch;
use crate::review_progress::{
    bad, ensure_review_schema, forbidden, not_found, resolve_cycle, stale,
};
use crate::review_progress_detail::load_detail;

const MAX_TEXT_CHARS: usize = 20_000;

/// `POST /api/hr/reviews/:employee_id` — save the employee's input or the
/// reviewer's feedback. Sharing copies the same text into the shared column;
/// the private draft always keeps the latest text.
pub async fn save_review(
    headers: HeaderMap,
    Path(employee_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_review_schema()?;
    let branch = resolve_branch(&headers);
    let section = body
        .get("section")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    if section != "self" && section != "feedback" {
        return Err(bad("Section must be self or feedback."));
    }
    let text = body
        .get("text")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    if text.chars().count() > MAX_TEXT_CHARS {
        return Err(bad("This text is too long."));
    }
    let share = body.get("share").and_then(|value| value.as_bool()).unwrap_or(false);
    let rating_supplied = body.get("rating").is_some();
    let rating: Option<i32> = if !rating_supplied {
        None
    } else {
        match body.get("rating") {
            Some(serde_json::Value::Null) => None,
            Some(value) => Some(
                value
                    .as_i64()
                    .filter(|value| (1..=5).contains(value))
                    .map(|value| value as i32)
                    .ok_or_else(|| bad("Rating must be between 1 and 5."))?,
            ),
            None => None,
        }
    };
    let expected = body.get("version").and_then(|value| value.as_i64()).unwrap_or(0);
    let wanted = body
        .get("cycle_id")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(Uuid::parse_str)
        .transpose()
        .map_err(|_| bad("Invalid cycle id."))?;
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|error| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {error}"),
        )
    })?;
    let cycle = resolve_cycle(&mut conn, branch, wanted)?
        .ok_or_else(|| not_found("No active review cycle."))?;
    let actor = botcore::shared::tenant::email_from_request(&headers).unwrap_or_default();
    let current = load_detail(&mut conn, branch, cycle.id, employee_id, &actor)?;
    let viewer = current.get("viewer").cloned().unwrap_or_default();
    let allowed = if section == "self" {
        viewer.get("can_edit_self").and_then(|value| value.as_bool()).unwrap_or(false)
    } else {
        viewer.get("can_edit_feedback").and_then(|value| value.as_bool()).unwrap_or(false)
            || viewer.get("can_manage_review").and_then(|value| value.as_bool()).unwrap_or(false)
    };
    if !allowed {
        return Err(forbidden(
            "Only the employee edits their input; only the reviewer edits feedback.",
        ));
    }
    if current.get("version").and_then(|value| value.as_i64()).unwrap_or(0) != expected {
        return Err(stale());
    }
    let current_stage = current
        .get("stage")
        .and_then(|value| value.as_str())
        .unwrap_or("self_assessment");
    let next_stage = if section == "self"
        && share
        && matches!(current_stage, "self_assessment" | "revision_requested")
    {
        "manager_review"
    } else {
        current_stage
    };
    let now = Utc::now();
    let id = current
        .get("id")
        .and_then(|value| value.as_str())
        .and_then(|value| Uuid::parse_str(value).ok())
        .unwrap_or_else(Uuid::new_v4);
    if expected == 0 {
        let inserted = diesel::sql_query(
            "INSERT INTO hr_review_participants
                (id, branch_id, cycle_id, employee_id, stage, self_draft, self_shared,
                 self_shared_at, feedback_draft, feedback_shared, feedback_shared_at,
                 self_rating, manager_rating, version, updated_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, 1, $14)
             ON CONFLICT (branch_id, cycle_id, employee_id) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .bind::<diesel::sql_types::Uuid, _>(cycle.id)
        .bind::<diesel::sql_types::Uuid, _>(employee_id)
        .bind::<diesel::sql_types::Text, _>(next_stage)
        .bind::<diesel::sql_types::Text, _>(if section == "self" { text } else { "" })
        .bind::<diesel::sql_types::Text, _>(if section == "self" && share { text } else { "" })
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(
            if section == "self" && share { Some(now) } else { None },
        )
        .bind::<diesel::sql_types::Text, _>(if section == "feedback" { text } else { "" })
        .bind::<diesel::sql_types::Text, _>(if section == "feedback" && share { text } else { "" })
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(
            if section == "feedback" && share { Some(now) } else { None },
        )
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Integer>, _>(
            if section == "self" && rating_supplied { rating } else { None },
        )
        .bind::<diesel::sql_types::Nullable<diesel::sql_types::Integer>, _>(
            if section == "feedback" && rating_supplied { rating } else { None },
        )
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .execute(&mut conn)
        .map_err(db::map_diesel_err)?;
        if inserted == 0 {
            return Err(stale());
        }
    } else {
        let column = if section == "self" {
            "self_draft = $1, self_shared = CASE WHEN $2 THEN $1 ELSE self_shared END,
             self_shared_at = CASE WHEN $2 THEN $3 ELSE self_shared_at END"
        } else {
            "feedback_draft = $1, feedback_shared = CASE WHEN $2 THEN $1 ELSE feedback_shared END,
             feedback_shared_at = CASE WHEN $2 THEN $3 ELSE feedback_shared_at END"
        };
        let sql = format!(
            "UPDATE hr_review_participants SET {column}, stage = $4,
                self_rating = CASE WHEN $9 THEN $10 ELSE self_rating END,
                manager_rating = CASE WHEN $11 THEN $12 ELSE manager_rating END,
                version = version + 1, updated_at = $3
             WHERE branch_id = $5 AND cycle_id = $6 AND employee_id = $7 AND version = $8"
        );
        let updated = diesel::sql_query(sql.as_str())
            .bind::<diesel::sql_types::Text, _>(text)
            .bind::<diesel::sql_types::Bool, _>(share)
            .bind::<diesel::sql_types::Timestamptz, _>(now)
            .bind::<diesel::sql_types::Text, _>(next_stage)
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .bind::<diesel::sql_types::Uuid, _>(cycle.id)
            .bind::<diesel::sql_types::Uuid, _>(employee_id)
            .bind::<diesel::sql_types::BigInt, _>(expected)
            .bind::<diesel::sql_types::Bool, _>(section == "self" && rating_supplied)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Integer>, _>(rating)
            .bind::<diesel::sql_types::Bool, _>(section == "feedback" && rating_supplied)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Integer>, _>(rating)
            .execute(&mut conn)
            .map_err(db::map_diesel_err)?;
        if updated == 0 {
            return Err(stale());
        }
    }
    let detail = load_detail(&mut conn, branch, cycle.id, employee_id, &actor)?;
    Ok(Json(serde_json::json!({ "item": detail })))
}
