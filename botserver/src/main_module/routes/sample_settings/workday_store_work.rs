//! Typed records and workflow transitions (#4244).

use chrono::Utc;
use diesel::prelude::*;
use diesel::sql_query;
use diesel::sql_types::{Integer, Jsonb, Text, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use super::workday_store_analytics::refresh_analytics;
use super::workday_store_rows::{
    event_exists_for_idempotency, insert_event, pool_err, Pool, RecordRow, RECORD_COLUMNS, RunRow,
};

pub(crate) fn list_records(
    pool: &Pool,
    run_id: Uuid,
    enabled_groups: &[String],
    app_filter: Option<&str>,
) -> Result<Vec<RecordRow>, String> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    let mut rows = sql_query(format!(
        "SELECT {RECORD_COLUMNS} FROM sample_workday_records WHERE run_id = $1 \
         ORDER BY group_id ASC, app_id ASC, record_key ASC"
    ))
    .bind::<SqlUuid, _>(run_id)
    .load::<RecordRow>(&mut conn)
    .map_err(|error| pool_err(error))?;
    rows.retain(|row| {
        enabled_groups.contains(&row.group_id)
            && app_filter.map_or(true, |filter| row.app_id == filter)
    });
    Ok(rows)
}

/// Role-scoped view of a sample run. The owner (learner) sees the whole
/// workday; a test colleague sees only records they own, are assigned to,
/// are copied on, or whose review/author role matches theirs. Learner drafts
/// and private inbox items never leak to another role.
pub(crate) fn list_records_for_actor(
    pool: &Pool,
    run_id: Uuid,
    enabled_groups: &[String],
    app_filter: Option<&str>,
    role: &str,
    participant_id: Option<Uuid>,
    email: Option<&str>,
) -> Result<Vec<RecordRow>, String> {
    let mut rows = list_records(pool, run_id, enabled_groups, app_filter)?;
    rows.retain(|row| record_visible_to_actor(row, role, participant_id, email));
    Ok(rows)
}

fn payload_role_matches(payload: &Value, role: &str) -> bool {
    const ROLE_FIELDS: &[&str] = &[
        "owner_role",
        "required_role",
        "assignee_role",
        "reviewer_role",
        "from_role",
        "to_role",
        "author_role",
        "reporter_role",
        "owner",
        "role",
    ];
    ROLE_FIELDS.iter().any(|field| {
        payload
            .get(*field)
            .and_then(Value::as_str)
            .is_some_and(|value| value.eq_ignore_ascii_case(role))
    }) || payload
        .get("actions")
        .and_then(Value::as_array)
        .is_some_and(|actions| {
            actions.iter().any(|action| {
                action
                    .get("owner")
                    .and_then(Value::as_str)
                    .is_some_and(|value| value.eq_ignore_ascii_case(role))
            })
        })
}

fn payload_address_matches(payload: &Value, email: &str, role: &str) -> bool {
    if email.is_empty() {
        return false;
    }
    const ADDRESS_FIELDS: &[&str] = &["from", "to", "cc", "bcc", "address", "email"];
    if ADDRESS_FIELDS.iter().any(|field| {
        payload
            .get(*field)
            .and_then(Value::as_str)
            .is_some_and(|value| value.eq_ignore_ascii_case(email))
    }) {
        return true;
    }
    if payload
        .get("attendees")
        .and_then(Value::as_array)
        .is_some_and(|attendees| {
            attendees.iter().any(|attendee| {
                attendee
                    .get("email")
                    .and_then(Value::as_str)
                    .is_some_and(|value| value.eq_ignore_ascii_case(email))
            })
        })
    {
        return true;
    }
    payload
        .get("messages")
        .and_then(Value::as_array)
        .is_some_and(|messages| {
            messages.iter().any(|message| {
                message
                    .get("role")
                    .and_then(Value::as_str)
                    .is_some_and(|value| value.eq_ignore_ascii_case(role))
            })
        })
}

pub(crate) fn record_visible_to_actor(
    row: &RecordRow,
    role: &str,
    participant_id: Option<Uuid>,
    email: Option<&str>,
) -> bool {
    if role == "learner" {
        return true;
    }
    if let (Some(owner), Some(actor)) = (row.owner_participant_id, participant_id) {
        if owner == actor {
            return true;
        }
    }
    let payload = &row.payload;
    if payload
        .get("draft")
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || payload
            .get("folder")
            .and_then(Value::as_str)
            .is_some_and(|folder| folder.eq_ignore_ascii_case("Drafts"))
    {
        return false;
    }
    if row.app_id == "mail"
        && payload
            .get("folder")
            .and_then(Value::as_str)
            .is_some_and(|folder| folder.eq_ignore_ascii_case("INBOX"))
        && row.owner_participant_id.is_none()
    {
        return false;
    }
    payload_role_matches(payload, role)
        || email.is_some_and(|address| payload_address_matches(payload, address, role))
}

pub(crate) fn load_record_conn(
    conn: &mut PgConnection,
    run_id: Uuid,
    identifier: &str,
) -> Result<Option<RecordRow>, String> {
    if let Ok(id) = Uuid::parse_str(identifier) {
        return sql_query(format!(
            "SELECT {RECORD_COLUMNS} FROM sample_workday_records WHERE run_id = $1 AND id = $2 LIMIT 1"
        ))
        .bind::<SqlUuid, _>(run_id)
        .bind::<SqlUuid, _>(id)
        .get_result::<RecordRow>(conn)
        .optional()
        .map_err(|error| pool_err(error));
    }
    sql_query(format!(
        "SELECT {RECORD_COLUMNS} FROM sample_workday_records \
         WHERE run_id = $1 AND record_key = $2 LIMIT 1"
    ))
    .bind::<SqlUuid, _>(run_id)
    .bind::<Text, _>(identifier)
    .get_result::<RecordRow>(conn)
    .optional()
    .map_err(|error| pool_err(error))
}

#[derive(Debug)]
pub(crate) struct TransitionOutcome {
    pub(crate) record: RecordRow,
    pub(crate) duplicate: bool,
}

#[derive(Debug)]
pub(crate) enum TransitionFailure {
    NotFound,
    Forbidden,
    Invalid(String),
    Storage(String),
}

impl From<String> for TransitionFailure {
    fn from(value: String) -> Self {
        Self::Storage(value)
    }
}

pub(crate) fn transition_record(
    pool: &Pool,
    run: &RunRow,
    identifier: &str,
    actor_role: &str,
    actor_user_id: Option<Uuid>,
    actor_participant_id: Option<Uuid>,
    actor_email: Option<&str>,
    action: &str,
    comment: &str,
    idempotency_key: Option<&str>,
) -> Result<TransitionOutcome, TransitionFailure> {
    let mut conn = pool.get().map_err(|error| pool_err(error))?;
    if let Some(key) = idempotency_key {
        if event_exists_for_idempotency(&mut conn, run.id, key)? {
            if let Some(record) = load_record_conn(&mut conn, run.id, identifier)? {
                return Ok(TransitionOutcome {
                    record,
                    duplicate: true,
                });
            }
        }
    }
    let Some(mut record) = load_record_conn(&mut conn, run.id, identifier)? else {
        return Err(TransitionFailure::NotFound);
    };
    if !record_visible_to_actor(&record, actor_role, actor_participant_id, actor_email) {
        return Err(TransitionFailure::Forbidden);
    }
    let required_role = record
        .payload
        .get("required_role")
        .and_then(Value::as_str)
        .unwrap_or_else(|| {
            if record.app_id == "approvals" {
                "review"
            } else {
                ""
            }
        });
    let assignee = record
        .payload
        .get("assignee_role")
        .and_then(Value::as_str)
        .unwrap_or("");
    let current_status = record
        .payload
        .get("status")
        .and_then(Value::as_str)
        .unwrap_or("");
    match action {
        "approve" | "return" => {
            if record.app_id != "approvals" {
                return Err(TransitionFailure::Invalid(
                    "only approval requests can be approved or returned".to_string(),
                ));
            }
            if current_status != "pending" {
                return Err(TransitionFailure::Invalid(
                    "this approval was already decided; reload before acting".to_string(),
                ));
            }
            if !required_role.is_empty() && actor_role != required_role {
                return Err(TransitionFailure::Forbidden);
            }
        }
        "resubmit" => {
            if record.app_id != "approvals" || current_status != "returned" {
                return Err(TransitionFailure::Invalid(
                    "only a returned approval can be resubmitted".to_string(),
                ));
            }
            if actor_role != "learner" && actor_role != assignee {
                return Err(TransitionFailure::Forbidden);
            }
        }
        "complete" => {
            if record.app_id != "tasks" {
                return Err(TransitionFailure::Invalid(
                    "only tasks can be completed".to_string(),
                ));
            }
            if matches!(current_status, "done" | "completed" | "cancelled") {
                return Err(TransitionFailure::Invalid(
                    "this task is already closed".to_string(),
                ));
            }
            if actor_role != "learner" && actor_role != assignee && actor_role != required_role {
                return Err(TransitionFailure::Forbidden);
            }
        }
        "reply" => {
            if record.app_id != "mail" && record.app_id != "chat" {
                return Err(TransitionFailure::Invalid(
                    "only mail and chat records accept replies".to_string(),
                ));
            }
        }
        _ => return Err(TransitionFailure::Invalid("unknown transition action".to_string())),
    }
    let status: String = match action {
        "approve" => "approved".to_string(),
        "return" => "returned".to_string(),
        "resubmit" => "pending".to_string(),
        "complete" => "done".to_string(),
        "reply" => {
            if current_status.is_empty() {
                "in_progress".to_string()
            } else {
                current_status.to_string()
            }
        }
        _ => return Err(TransitionFailure::Invalid("unknown transition action".to_string())),
    };
    let now = Utc::now().to_rfc3339();
    if let Some(obj) = record.payload.as_object_mut() {
        obj.insert("status".to_string(), json!(status));
        if action == "approve" {
            obj.insert("decided_at".to_string(), json!(now));
        }
        if action == "return" {
            obj.insert("return_reason".to_string(), json!(comment));
        }
        if action == "reply" {
            let key = if obj.contains_key("messages") { "messages" } else { "replies" };
            let entry = obj.entry(key.to_string()).or_insert_with(|| json!([]));
            if let Some(list) = entry.as_array_mut() {
                list.push(json!({
                    "from_role": actor_role,
                    "comment": comment,
                    "at": now
                }));
            }
        }
        let history = obj.entry("history".to_string()).or_insert_with(|| json!([]));
        if let Some(list) = history.as_array_mut() {
            list.push(json!({
                "action": action,
                "actor_role": actor_role,
                "comment": comment,
                "at": now
            }));
        }
    }
    record.version += 1;
    sql_query(
        "UPDATE sample_workday_records SET payload = $3, version = $4, updated_at = NOW() \
         WHERE run_id = $1 AND id = $2",
    )
    .bind::<SqlUuid, _>(run.id)
    .bind::<SqlUuid, _>(record.id)
    .bind::<Jsonb, _>(&record.payload)
    .bind::<Integer, _>(record.version)
    .execute(&mut conn)
    .map_err(|error| pool_err(error))?;
    let apps = vec![record.app_id.clone(), "analytics".to_string()];
    if let Err(error) = insert_event(
        &mut conn,
        run.id,
        run.revision,
        "record.transition",
        &apps,
        actor_user_id,
        actor_participant_id,
        idempotency_key,
        &json!({
            "record_id": record.id,
            "record_key": record.record_key,
            "app_id": record.app_id,
            "action": action,
            "version": record.version
        }),
    ) {
        if let Some(key) = idempotency_key {
            if event_exists_for_idempotency(&mut conn, run.id, key).unwrap_or(false) {
                let latest = load_record_conn(&mut conn, run.id, identifier)?.unwrap_or(record);
                return Ok(TransitionOutcome {
                    record: latest,
                    duplicate: true,
                });
            }
        }
        return Err(TransitionFailure::Storage(error));
    }
    drop(conn);
    if let Err(error) = refresh_analytics(pool, run.id) {
        log::debug!("sample-workday: analytics refresh after transition failed: {error}");
    }
    Ok(TransitionOutcome {
        record,
        duplicate: false,
    })
}

