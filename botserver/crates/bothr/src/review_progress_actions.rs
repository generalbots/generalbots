//! #4109 — review actions. Acknowledging receipt, agreeing, requesting a
//! revision, finalizing and the agreed follow-ups are separate records: a
//! reopened follow-up never rewrites a completed review, and an acknowledgment
//! never writes the agreement column.

use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::{NaiveDate, Utc};
use diesel::RunQueryDsl;
use uuid::Uuid;

use crate::db;
use crate::handlers::resolve_branch;
use crate::review_progress::{
    bad, ensure_review_schema, forbidden, not_found, resolve_cycle, stale,
};
use crate::review_progress_detail::load_detail;

const MAX_TITLE_CHARS: usize = 200;
const MAX_EVIDENCE_CHARS: usize = 4_000;

fn read_cycle(body: &serde_json::Value) -> Result<Option<Uuid>, (StatusCode, String)> {
    body.get("cycle_id")
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(Uuid::parse_str)
        .transpose()
        .map_err(|_| bad("Invalid cycle id."))
}

fn read_version(body: &serde_json::Value) -> i64 {
    body.get("version").and_then(|value| value.as_i64()).unwrap_or(0)
}

fn read_date(body: &serde_json::Value, field: &str) -> Result<Option<NaiveDate>, (StatusCode, String)> {
    match body.get(field).and_then(|value| value.as_str()).map(str::trim) {
        None | Some("") => Ok(None),
        Some(raw) => NaiveDate::parse_from_str(raw, "%Y-%m-%d")
            .map(Some)
            .map_err(|_| bad("Dates use YYYY-MM-DD.")),
    }
}

fn bool_field(value: &serde_json::Value, path: &[&str]) -> bool {
    let mut current = value;
    for key in path {
        match current.get(*key) {
            Some(next) => current = next,
            None => return false,
        }
    }
    current.as_bool().unwrap_or(false)
}

fn text_field<'a>(value: &'a serde_json::Value, path: &[&str]) -> &'a str {
    let mut current = value;
    for key in path {
        match current.get(*key) {
            Some(next) => current = next,
            None => return "",
        }
    }
    current.as_str().unwrap_or("")
}

/// `POST /api/hr/reviews/:employee_id/actions` — one explicit review action.
pub async fn review_action(
    headers: HeaderMap,
    Path(employee_id): Path<Uuid>,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_review_schema()?;
    let action = body
        .get("action")
        .and_then(|value| value.as_str())
        .unwrap_or("")
        .to_string();
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|error| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Pool error: {error}"),
        )
    })?;
    let cycle = resolve_cycle(&mut conn, branch, read_cycle(&body)?)?
        .ok_or_else(|| not_found("No active review cycle."))?;
    let actor = botcore::shared::tenant::email_from_request(&headers).unwrap_or_default();
    let current = load_detail(&mut conn, branch, cycle.id, employee_id, &actor)?;
    let stage = current.get("stage").and_then(|value| value.as_str()).unwrap_or("");
    let now = Utc::now();

    match action.as_str() {
        "add_followup" | "complete_followup" | "reopen_followup" => {
            if !bool_field(&current, &["viewer", "can_add_followup"]) {
                return Err(forbidden("Only the employee or the reviewer manages follow-ups."));
            }
            match action.as_str() {
                "add_followup" => {
                    let title = text_field(&body, &["title"]).trim();
                    let owner = text_field(&body, &["owner_email"]).trim();
                    if title.is_empty() || owner.is_empty() || title.chars().count() > MAX_TITLE_CHARS {
                        return Err(bad("A follow-up needs a goal, an owner and a due date."));
                    }
                    let due = read_date(&body, "due_date")?
                        .ok_or_else(|| bad("A follow-up needs a due date."))?;
                    diesel::sql_query(
                        "INSERT INTO hr_review_followups
                            (id, branch_id, cycle_id, employee_id, title, owner_email, due_date, status)
                         VALUES ($1, $2, $3, $4, $5, $6, $7, 'open')
                         ON CONFLICT (branch_id, cycle_id, employee_id, title) DO UPDATE SET
                            owner_email = EXCLUDED.owner_email,
                            due_date = EXCLUDED.due_date,
                            status = 'open',
                            updated_at = statement_timestamp()",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .bind::<diesel::sql_types::Uuid, _>(cycle.id)
                    .bind::<diesel::sql_types::Uuid, _>(employee_id)
                    .bind::<diesel::sql_types::Text, _>(title)
                    .bind::<diesel::sql_types::Text, _>(owner)
                    .bind::<diesel::sql_types::Date, _>(due)
                    .execute(&mut conn)
                    .map_err(db::map_diesel_err)?;
                }
                _ => {
                    let followup = body
                        .get("followup_id")
                        .and_then(|value| value.as_str())
                        .and_then(|value| Uuid::parse_str(value).ok())
                        .ok_or_else(|| bad("Invalid follow-up id."))?;
                    let status = if action == "complete_followup" { "done" } else { "open" };
                    let updated = diesel::sql_query(
                        "UPDATE hr_review_followups SET status = $1, updated_at = statement_timestamp()
                         WHERE id = $2 AND branch_id = $3 AND cycle_id = $4 AND employee_id = $5",
                    )
                    .bind::<diesel::sql_types::Text, _>(status)
                    .bind::<diesel::sql_types::Uuid, _>(followup)
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .bind::<diesel::sql_types::Uuid, _>(cycle.id)
                    .bind::<diesel::sql_types::Uuid, _>(employee_id)
                    .execute(&mut conn)
                    .map_err(db::map_diesel_err)?;
                    if updated == 0 {
                        return Err(not_found("Follow-up not found."));
                    }
                }
            }
        }
        "add_evidence" => {
            if !bool_field(&current, &["viewer", "can_finalize"]) {
                return Err(forbidden("Only the reviewer records evidence."));
            }
            let text = text_field(&body, &["body"]).trim();
            if text.is_empty() || text.chars().count() > MAX_EVIDENCE_CHARS {
                return Err(bad("Evidence needs a short description."));
            }
            let visibility = body
                .get("visibility")
                .and_then(|value| value.as_str())
                .unwrap_or("shared");
            if visibility != "shared" && visibility != "private" {
                return Err(bad("Evidence is shared or private."));
            }
            let occurred = read_date(&body, "occurred_at")?.unwrap_or_else(|| now.date_naive());
            diesel::sql_query(
                "INSERT INTO hr_review_evidence
                    (id, branch_id, cycle_id, employee_id, kind, body, visibility, occurred_at, actor_email)
                 VALUES ($1, $2, $3, $4, 'note', $5, $6, $7, $8)",
            )
            .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
            .bind::<diesel::sql_types::Uuid, _>(branch)
            .bind::<diesel::sql_types::Uuid, _>(cycle.id)
            .bind::<diesel::sql_types::Uuid, _>(employee_id)
            .bind::<diesel::sql_types::Text, _>(text)
            .bind::<diesel::sql_types::Text, _>(visibility)
            .bind::<diesel::sql_types::Date, _>(occurred)
            .bind::<diesel::sql_types::Text, _>(&actor)
            .execute(&mut conn)
            .map_err(db::map_diesel_err)?;
        }
        _ => {
            if read_version(&body) != current.get("version").and_then(|value| value.as_i64()).unwrap_or(0) {
                return Err(stale());
            }
            match action.as_str() {
                "acknowledge" => {
                    if !bool_field(&current, &["viewer", "can_acknowledge"]) {
                        return Err(forbidden("Only the employee acknowledges receipt."));
                    }
                    // Acknowledgment is its own timestamp; agreement stays as-is.
                    diesel::sql_query(
                        "UPDATE hr_review_participants SET
                            acknowledged_at = COALESCE(acknowledged_at, $1),
                            version = version + 1, updated_at = $1
                         WHERE branch_id = $2 AND cycle_id = $3 AND employee_id = $4",
                    )
                    .bind::<diesel::sql_types::Timestamptz, _>(now)
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .bind::<diesel::sql_types::Uuid, _>(cycle.id)
                    .bind::<diesel::sql_types::Uuid, _>(employee_id)
                    .execute(&mut conn)
                    .map_err(db::map_diesel_err)?;
                }
                "agree" | "disagree" => {
                    if !bool_field(&current, &["viewer", "can_acknowledge"]) {
                        return Err(forbidden("Only the employee records agreement."));
                    }
                    let agreement = if action == "agree" { "agree" } else { "disagree" };
                    diesel::sql_query(
                        "UPDATE hr_review_participants SET agreement = $1,
                            version = version + 1, updated_at = statement_timestamp()
                         WHERE branch_id = $2 AND cycle_id = $3 AND employee_id = $4",
                    )
                    .bind::<diesel::sql_types::Text, _>(agreement)
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .bind::<diesel::sql_types::Uuid, _>(cycle.id)
                    .bind::<diesel::sql_types::Uuid, _>(employee_id)
                    .execute(&mut conn)
                    .map_err(db::map_diesel_err)?;
                }
                "request_revision" => {
                    if !bool_field(&current, &["viewer", "can_finalize"]) || stage != "manager_review" {
                        return Err(forbidden("Only the reviewer requests a revision before finalizing."));
                    }
                    diesel::sql_query(
                        "UPDATE hr_review_participants SET stage = 'revision_requested',
                            revision_requested_at = $1, version = version + 1, updated_at = $1
                         WHERE branch_id = $2 AND cycle_id = $3 AND employee_id = $4",
                    )
                    .bind::<diesel::sql_types::Timestamptz, _>(now)
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .bind::<diesel::sql_types::Uuid, _>(cycle.id)
                    .bind::<diesel::sql_types::Uuid, _>(employee_id)
                    .execute(&mut conn)
                    .map_err(db::map_diesel_err)?;
                }
                "finalize" => {
                    if !bool_field(&current, &["viewer", "can_finalize"]) || stage != "manager_review" {
                        return Err(forbidden("Only the reviewer finalizes a review under review."));
                    }
                    if text_field(&current, &["shared", "feedback"]).is_empty() {
                        return Err(bad("Share the manager feedback before finalizing."));
                    }
                    let finalized = diesel::sql_query(
                        "UPDATE hr_review_participants SET stage = 'completed',
                            version = version + 1, updated_at = statement_timestamp()
                         WHERE branch_id = $1 AND cycle_id = $2 AND employee_id = $3",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .bind::<diesel::sql_types::Uuid, _>(cycle.id)
                    .bind::<diesel::sql_types::Uuid, _>(employee_id)
                    .execute(&mut conn)
                    .map_err(db::map_diesel_err)?;
                    if finalized == 0 {
                        return Err(stale());
                    }
                    diesel::sql_query(
                        "UPDATE hr_review_cycles c SET completed = (
                            SELECT count(*) FROM hr_review_participants p
                            WHERE p.branch_id = c.branch_id AND p.cycle_id = c.id
                              AND p.stage = 'completed'
                         ), updated_at = statement_timestamp()
                         WHERE c.branch_id = $1 AND c.id = $2",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .bind::<diesel::sql_types::Uuid, _>(cycle.id)
                    .execute(&mut conn)
                    .map_err(db::map_diesel_err)?;
                }
                "assign_reviewer" => {
                    if !bool_field(&current, &["viewer", "can_assign_reviewer"]) {
                        return Err(forbidden("Only the reviewer or HR assigns a reviewer."));
                    }
                    let reviewer = body
                        .get("reviewer_id")
                        .and_then(|value| value.as_str())
                        .and_then(|value| Uuid::parse_str(value).ok())
                        .ok_or_else(|| bad("Invalid reviewer id."))?;
                    #[derive(diesel::QueryableByName)]
                    struct IdRow {
                        #[diesel(sql_type = diesel::sql_types::Uuid)]
                        id: Uuid,
                    }
                    let found = diesel::sql_query(
                        "SELECT id FROM hr_employees WHERE id = $1 AND branch_id = $2 LIMIT 1",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(reviewer)
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .get_result::<IdRow>(&mut conn)
                    .map_err(|_| not_found("Reviewer not found in this branch."))?;
                    // The row is only used as an existence proof.
                    let _ = found.id;
                    // A fresh review has no participant row yet; create it when the
                    // first assignment happens so the reviewer is not silently lost.
                    let updated = diesel::sql_query(
                        "INSERT INTO hr_review_participants
                            (id, branch_id, cycle_id, employee_id, reviewer_id, stage,
                             version, updated_at)
                         VALUES ($1, $2, $3, $4, $5, 'self_assessment', 1, statement_timestamp())
                         ON CONFLICT (branch_id, cycle_id, employee_id) DO UPDATE SET
                            reviewer_id = EXCLUDED.reviewer_id,
                            version = hr_review_participants.version + 1,
                            updated_at = statement_timestamp()
                         WHERE hr_review_participants.version = $6",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
                    .bind::<diesel::sql_types::Uuid, _>(branch)
                    .bind::<diesel::sql_types::Uuid, _>(cycle.id)
                    .bind::<diesel::sql_types::Uuid, _>(employee_id)
                    .bind::<diesel::sql_types::Uuid, _>(reviewer)
                    .bind::<diesel::sql_types::BigInt, _>(
                        current.get("version").and_then(|value| value.as_i64()).unwrap_or(0),
                    )
                    .execute(&mut conn)
                    .map_err(db::map_diesel_err)?;
                    if updated == 0 {
                        return Err(stale());
                    }
                }
                _ => return Err(bad("Unknown review action.")),
            }
        }
    }

    let detail = load_detail(&mut conn, branch, cycle.id, employee_id, &actor)?;
    Ok(Json(serde_json::json!({ "item": detail })))
}
