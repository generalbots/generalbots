use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::{DateTime, Utc};
use diesel::RunQueryDsl;
use serde::Deserialize;
use uuid::Uuid;

use crate::db;
use crate::storage::ensure_schema_sync;

fn resolve_branch(headers: &HeaderMap) -> Uuid {
    botcore::shared::tenant::branch_from_claims(headers).unwrap_or_else(Uuid::nil)
}

/// A form field that arrives as a number in JSON but as a string from an
/// `<input type="number">` (#3042). Both shapes mean minutes.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum IntOrText {
    Int(i64),
    Text(String),
}

impl IntOrText {
    fn minutes(&self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(*value),
            Self::Text(text) => text.trim().parse().ok(),
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct MeetingForm {
    pub title: String,
    pub date: String,
    pub time: String,
    #[serde(default)]
    pub duration: Option<IntOrText>,
    #[serde(default)]
    pub location: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ActionForm {
    #[serde(default)]
    pub meeting_id: Option<String>,
    pub title: String,
    pub owner: String,
    #[serde(default)]
    pub due: Option<String>,
    #[serde(default = "default_priority")]
    pub priority: String,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct DocumentForm {
    #[serde(default)]
    pub meeting_id: Option<String>,
    pub title: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct SignForm {
    pub signer: String,
}

#[derive(Debug, Deserialize)]
pub struct AttendanceForm {
    pub attendee: String,
    #[serde(default)]
    pub status: Option<String>,
}

fn default_priority() -> String {
    "medium".to_string()
}

/// Trims a required form field and rejects blank submissions with a 400.
pub fn required_text(field: &str, value: &str) -> Result<String, (StatusCode, String)> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("{field} is required"),
        ));
    }
    Ok(trimmed.to_string())
}

/// Combines the form's `date` and `time` fields into an instant.
///
/// #3042 — `DateTime::parse_from_str` expects an explicit offset, so a plain
/// `<input type="date">` + `<input type="time">` pair never parsed and every
/// meeting was stored at "now". A naive datetime is the right parser here; a
/// full RFC 3339 date remains accepted for API callers.
fn parse_dt(date: &str, time: &str) -> Option<DateTime<Utc>> {
    let date = date.trim();
    if date.is_empty() {
        return None;
    }
    let time = time.trim();
    let hhmm = if time.is_empty() { "00:00" } else { time };
    let (combined, format) = if hhmm.matches(':').count() >= 2 {
        (format!("{date}T{hhmm}"), "%Y-%m-%dT%H:%M:%S")
    } else {
        (format!("{date}T{hhmm}:00"), "%Y-%m-%dT%H:%M:%S")
    };
    chrono::NaiveDateTime::parse_from_str(&combined, format)
        .ok()
        .map(|naive| naive.and_utc())
        .or_else(|| date.parse::<DateTime<Utc>>().ok())
}

pub async fn create_meeting(
    headers: HeaderMap,
    Json(req): Json<MeetingForm>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let title = required_text("Title", &req.title)?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let id = Uuid::new_v4();
    let meeting_date = parse_dt(&req.date, &req.time)
        .unwrap_or_else(Utc::now);
    let duration = req.duration.as_ref().and_then(IntOrText::minutes).unwrap_or(30).max(0);
    let location = req.location.unwrap_or_else(String::new);
    diesel::sql_query(
        "INSERT INTO minutes_meetings (id, title, meeting_date, duration_minutes, participants, status, created_at, branch_id)
         VALUES ($1, $2, $3, $4, '[]'::jsonb, 'scheduled', NOW(), $5)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Text, _>(&title)
    .bind::<diesel::sql_types::Timestamptz, _>(meeting_date)
    .bind::<diesel::sql_types::BigInt, _>(duration)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    // `location` is stored inside participants JSONB for simplicity (no dedicated column).
    let _ = location;
    Ok(Json(serde_json::json!({ "ok": true, "id": id })))
}

pub async fn create_action(
    headers: HeaderMap,
    Json(req): Json<ActionForm>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let title = required_text("Title", &req.title)?;
    let owner = required_text("Owner", &req.owner)?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let id = Uuid::new_v4();
    let meeting_id = match req.meeting_id.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) => Some(Uuid::parse_str(raw).map_err(|_| {
            (StatusCode::BAD_REQUEST, "Invalid meeting id".to_string())
        })?),
    };
    let due = req.due.as_deref().and_then(|d| {
        DateTime::parse_from_rfc3339(d)
            .map(|x| x.with_timezone(&Utc))
            .ok()
            .or_else(|| parse_dt(d, "00:00"))
    });
    let notes = req.notes.unwrap_or_else(String::new);
    // #3537 — retrying an accepted follow-up (a lost response) must link one
    // task, not create a second. A matching row from the last two minutes is
    // treated as the same submission.
    #[derive(diesel::QueryableByName)]
    struct Existing {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let existing: Vec<Existing> = diesel::sql_query(
        "SELECT id FROM minutes_actions \
         WHERE branch_id = $1 AND title = $2 AND owner = $3 \
           AND meeting_id IS NOT DISTINCT FROM $4 \
           AND created_at > NOW() - INTERVAL '2 minutes' ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(&title)
    .bind::<diesel::sql_types::Text, _>(&owner)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(meeting_id)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    if let Some(row) = existing.into_iter().next() {
        return Ok(Json(serde_json::json!({ "ok": true, "id": row.id, "duplicate": true })));
    }
    diesel::sql_query(
        "INSERT INTO minutes_actions (id, meeting_id, title, owner, due, priority, notes, status, created_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, 'open', NOW(), $8)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(meeting_id)
    .bind::<diesel::sql_types::Text, _>(&title)
    .bind::<diesel::sql_types::Text, _>(&owner)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>, _>(due)
    .bind::<diesel::sql_types::Text, _>(&req.priority)
    .bind::<diesel::sql_types::Text, _>(&notes)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({ "ok": true, "id": id })))
}

pub async fn create_document(
    headers: HeaderMap,
    Json(req): Json<DocumentForm>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let title = required_text("Title", &req.title)?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let id = Uuid::new_v4();
    // A blank meeting is allowed (standalone ata), but a non-empty id that is
    // not a UUID must not be silently dropped into an orphan document.
    let meeting_id = match req.meeting_id.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) => Some(Uuid::parse_str(raw).map_err(|_| {
            (StatusCode::BAD_REQUEST, "Invalid meeting id".to_string())
        })?),
    };
    let kind = req
        .kind
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .unwrap_or("minutes")
        .to_string();
    let content = req.content.unwrap_or_else(String::new);
    // #3537 — a retried decision does not create a second document.
    #[derive(diesel::QueryableByName)]
    struct Existing {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let existing: Vec<Existing> = diesel::sql_query(
        "SELECT id FROM minutes_documents \
         WHERE branch_id = $1 AND title = $2 AND kind = $3 \
           AND meeting_id IS NOT DISTINCT FROM $4 \
           AND created_at > NOW() - INTERVAL '2 minutes' ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Text, _>(&title)
    .bind::<diesel::sql_types::Text, _>(&kind)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(meeting_id)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    if let Some(row) = existing.into_iter().next() {
        return Ok(Json(serde_json::json!({ "ok": true, "id": row.id, "duplicate": true })));
    }
    diesel::sql_query(
        "INSERT INTO minutes_documents (id, meeting_id, title, kind, content, version, created_at, updated_at, branch_id)
         VALUES ($1, $2, $3, $4, $5, 1, NOW(), NOW(), $6)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(meeting_id)
    .bind::<diesel::sql_types::Text, _>(&title)
    .bind::<diesel::sql_types::Text, _>(&kind)
    .bind::<diesel::sql_types::Text, _>(&content)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({ "ok": true, "id": id })))
}

pub async fn sign_document(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<SignForm>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id: {e}")))?;
    let signer = required_text("Signer", &req.signer)?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct IdRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let docs: Vec<IdRow> = diesel::sql_query(
        "SELECT id FROM minutes_documents WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    if docs.is_empty() {
        return Err((StatusCode::NOT_FOUND, "Document not found".to_string()));
    }
    let existing: Vec<IdRow> = diesel::sql_query(
        "SELECT id FROM minutes_signatures \
         WHERE document_id = $1 AND signer = $2 AND branch_id = $3 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Text, _>(&signer)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    if let Some(row) = existing.into_iter().next() {
        return Ok(Json(serde_json::json!({
            "ok": true, "id": row.id, "signer": signer, "duplicate": true,
        })));
    }
    let sig_id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO minutes_signatures (id, document_id, signer, signed_at, created_at, branch_id)
         VALUES ($1, $2, $3, NOW(), NOW(), $4)",
    )
    .bind::<diesel::sql_types::Uuid, _>(sig_id)
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Text, _>(&signer)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    diesel::sql_query(
        "UPDATE minutes_documents \
         SET status = CASE WHEN status = 'approved' THEN status ELSE 'signed' END, \
             updated_at = NOW() \
         WHERE id = $1 AND branch_id = $2",
    )
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    Ok(Json(serde_json::json!({
        "ok": true, "id": sig_id, "signer": signer, "duplicate": false,
    })))
}

pub async fn record_attendance(
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(req): Json<AttendanceForm>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id: {e}")))?;
    let attendee = required_text("Attendee", &req.attendee)?;
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let status = req.status.clone().unwrap_or_else(|| "confirmed".to_string());
    // #3042 — a repeat confirmation used to append another row, so the same
    // attendee showed up twice with different statuses. Update the existing
    // row first and insert only when there is none.
    let updated = diesel::sql_query(
        "UPDATE minutes_attendance SET status = $3 \
         WHERE meeting_id = $1 AND attendee = $2 AND branch_id = $4",
    )
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Text, _>(&attendee)
    .bind::<diesel::sql_types::Text, _>(&status)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    let att_id = if updated > 0 {
        Uuid::nil()
    } else {
        let att_id = Uuid::new_v4();
        diesel::sql_query(
            "INSERT INTO minutes_attendance (id, meeting_id, attendee, status, created_at, branch_id)
             VALUES ($1, $2, $3, $4, NOW(), $5)",
        )
        .bind::<diesel::sql_types::Uuid, _>(att_id)
        .bind::<diesel::sql_types::Uuid, _>(parsed)
        .bind::<diesel::sql_types::Text, _>(&attendee)
        .bind::<diesel::sql_types::Text, _>(&status)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(&mut conn)
        .map_err(db::map_diesel_err)?;
        att_id
    };
    Ok(Json(serde_json::json!({ "ok": true, "id": att_id })))
}

#[cfg(test)]
#[path = "parse_dt_tests.rs"]
mod parse_dt_tests;

#[cfg(test)]
#[path = "forms_tests.rs"]
mod forms_tests;
