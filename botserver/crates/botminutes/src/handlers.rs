use axum::extract::{Json, Path};
use axum::http::{HeaderMap, StatusCode};
use chrono::Utc;
use diesel::RunQueryDsl;
use uuid::Uuid;

use crate::db;
use crate::storage::ensure_schema_sync;

/// Resolves the caller's tenant branch from the server-minted JWT claims
/// (issue #734). Falls back to the global nil branch so anonymous/system
/// callers keep working, but every query is still constrained by the resolved
/// branch — a tenant can never see another tenant's rows.
fn resolve_branch(headers: &HeaderMap) -> Uuid {
    botcore::shared::tenant::branch_from_claims(headers).unwrap_or_else(Uuid::nil)
}

pub async fn list_meetings(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] title: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] meeting_date: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::BigInt)] duration_minutes: i64,
        #[diesel(sql_type = diesel::sql_types::Jsonb)] participants: serde_json::Value,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)] transcript_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, title, meeting_date, duration_minutes, participants, status, transcript_id, created_at
         FROM minutes_meetings WHERE branch_id = $1 ORDER BY meeting_date DESC LIMIT 500",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn).map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "title": r.title, "date": r.meeting_date,
        "time": r.meeting_date.format("%H:%M").to_string(),
        "duration_minutes": r.duration_minutes,
        "participants": r.participants, "status": r.status, "transcript_id": r.transcript_id, "created_at": r.created_at,
    })).collect();
    Ok(Json(serde_json::json!({"items": items})))
}

/// `GET /api/minutes/transcripts` — every final transcript of the caller's
/// branch, read from both stores that can hold one (#3049): the minutes module
/// (`minutes_transcripts`) and a Meet recording transcription
/// (`meeting_transcriptions`). The recording route writes only the Meet table,
/// so reading a single store left the "Transcrições" tab empty even when a
/// transcript existed. A row is returned only when a real transcript was
/// stored — nothing is derived from a recording that has none.
pub async fn list_transcripts(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] meeting_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] content: String,
        #[diesel(sql_type = diesel::sql_types::Text)] language: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] word_count: i64,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Text)] source: String,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)] title: Option<String>,
    }
    // Meet rows are scoped by the branch written at transcribe time; rows from
    // before that column was filled fall back to the branch of their room.
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, meeting_id, content, language, word_count, created_at, source, title FROM ( \
             SELECT t.id, t.room_id AS meeting_id, t.content, \
                    COALESCE(t.language, '') AS language, \
                    CASE WHEN btrim(t.content) = '' THEN 0 \
                         ELSE array_length(regexp_split_to_array(btrim(t.content), '\\s+'), 1) END::bigint AS word_count, \
                    t.created_at, 'meet'::text AS source, r.name AS title \
             FROM meeting_transcriptions t \
             JOIN meeting_rooms r ON r.id = t.room_id \
             WHERE t.is_final \
               AND (t.branch_id = $1 OR (t.branch_id IS NULL AND r.branch_id = $1)) \
             UNION ALL \
             SELECT m.id, m.meeting_id, m.content, m.language, m.word_count, m.created_at, \
                    'minutes'::text AS source, mm.title AS title \
             FROM minutes_transcripts m \
             LEFT JOIN minutes_meetings mm \
               ON mm.id = m.meeting_id AND mm.branch_id = m.branch_id \
             WHERE m.branch_id = $1 \
         ) transcripts ORDER BY created_at DESC LIMIT 500",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn).map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "meeting_id": r.meeting_id, "content": r.content, "language": r.language,
        "word_count": r.word_count, "created_at": r.created_at, "source": r.source, "title": r.title,
    })).collect();
    Ok(Json(serde_json::json!({"items": items})))
}

pub async fn list_documents(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)] meeting_id: Option<Uuid>,
        #[diesel(sql_type = diesel::sql_types::Text)] title: String,
        #[diesel(sql_type = diesel::sql_types::Text)] kind: String,
        #[diesel(sql_type = diesel::sql_types::Text)] content: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)] version: i64,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] created_at: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] updated_at: chrono::DateTime<Utc>,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, meeting_id, title, kind, content, version, created_at, updated_at, status
         FROM minutes_documents WHERE branch_id = $1 ORDER BY updated_at DESC LIMIT 500",
    ).bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn).map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows.into_iter().map(|r| serde_json::json!({
        "id": r.id, "meeting_id": r.meeting_id, "title": r.title, "kind": r.kind,
        "content": r.content, "version": r.version, "created_at": r.created_at, "updated_at": r.updated_at,
        "status": r.status,
    })).collect();
    Ok(Json(serde_json::json!({"items": items})))
}

/// `GET /api/minutes/signatures` — the caller branch's real signature rows
/// (#3049). The fragment used to render a fixed Alice/Bruno sample list.
pub async fn list_signatures(headers: HeaderMap) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)] document_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)] document_title: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Text)] signer: String,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)] signed_at: chrono::DateTime<Utc>,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT s.id, s.document_id, d.title AS document_title, s.signer, s.signed_at \
         FROM minutes_signatures s \
         LEFT JOIN minutes_documents d ON d.id = s.document_id \
         WHERE s.branch_id = $1 ORDER BY s.signed_at DESC LIMIT 500",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "id": r.id, "document_id": r.document_id, "document_title": r.document_title,
                "signer": r.signer, "signed_at": r.signed_at,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "items": items })))
}

/// `GET /api/minutes/attendance/:meeting_id` — real attendance of one
/// meeting in the caller's branch (#3049).
pub async fn list_attendance(
    headers: HeaderMap,
    Path(meeting_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)] id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)] attendee: String,
        #[diesel(sql_type = diesel::sql_types::Text)] status: String,
    }
    let rows: Vec<Row> = diesel::sql_query(
        "SELECT id, attendee, status FROM minutes_attendance \
         WHERE meeting_id = $1 AND branch_id = $2 ORDER BY attendee",
    )
    .bind::<diesel::sql_types::Uuid, _>(meeting_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    let items: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| serde_json::json!({ "id": r.id, "attendee": r.attendee, "status": r.status }))
        .collect();
    Ok(Json(serde_json::json!({ "items": items })))
}

pub async fn update_document(headers: HeaderMap, Path(id): Path<String>, Json(item): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id).map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id: {e}")))?;
    let title = match item.get("title") {
        Some(value) => {
            let raw = value.as_str().ok_or((StatusCode::BAD_REQUEST, "Title must be text".to_string()))?;
            Some(crate::forms::required_text("Title", raw)?)
        }
        None => None,
    };
    let content = match item.get("content") {
        Some(value) => Some(
            value.as_str().ok_or((StatusCode::BAD_REQUEST, "Content must be text".to_string()))?.to_string()
        ),
        None => None,
    };
    if title.is_none() && content.is_none() {
        return Err((StatusCode::BAD_REQUEST, "No editable fields provided".to_string()));
    }
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    #[derive(diesel::QueryableByName)]
    struct VersionRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        version: i64,
    }
    let rows: Vec<VersionRow> = diesel::sql_query(
        "UPDATE minutes_documents SET title = COALESCE($1, title), \
         content = COALESCE($2, content), version = version + 1, updated_at = NOW() \
         WHERE id = $3 AND branch_id = $4 RETURNING version",
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(title)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(content)
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn).map_err(db::map_diesel_err)?;
    let Some(row) = rows.into_iter().next() else {
        return Err((StatusCode::NOT_FOUND, "Document not found".to_string()));
    };
    Ok(Json(serde_json::json!({
        "success": true, "ok": true, "id": id, "version": row.version,
    })))
}

pub async fn start_meeting(headers: HeaderMap, Path(id): Path<String>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let parsed = Uuid::parse_str(&id).map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id: {e}")))?;
    let now = Utc::now();
    let updated = diesel::sql_query(
        "UPDATE minutes_meetings SET status = 'in_progress', meeting_date = $2 \
         WHERE id = $1 AND branch_id = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Timestamptz, _>(now)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn).map_err(db::map_diesel_err)?;
    if updated == 0 {
        let inserted = diesel::sql_query(
            "INSERT INTO minutes_meetings (id, title, meeting_date, duration_minutes, participants, status, created_at, branch_id)
             VALUES ($1, $2, $3, 0, '[]'::jsonb, 'in_progress', $4, $5)
             ON CONFLICT (id) DO NOTHING",
        )
        .bind::<diesel::sql_types::Uuid, _>(parsed)
        .bind::<diesel::sql_types::Text, _>(format!("Meeting {id}"))
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .bind::<diesel::sql_types::Timestamptz, _>(now)
        .bind::<diesel::sql_types::Uuid, _>(branch)
        .execute(&mut conn).map_err(db::map_diesel_err)?;
        if inserted == 0 {
            return Err((StatusCode::NOT_FOUND, "Meeting not found".to_string()));
        }
    }
    Ok(Json(serde_json::json!({"success": true, "ok": true, "id": id})))
}

pub async fn update_meeting(headers: HeaderMap, Path(id): Path<String>, Json(item): Json<serde_json::Value>) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let parsed = Uuid::parse_str(&id).map_err(|e| (StatusCode::BAD_REQUEST, format!("Invalid id: {e}")))?;
    let title = match item.get("title") {
        Some(value) => {
            let raw = value.as_str().ok_or((StatusCode::BAD_REQUEST, "Title must be text".to_string()))?;
            Some(crate::forms::required_text("Title", raw)?)
        }
        None => None,
    };
    let status = item.get("status").and_then(|v| v.as_str());
    if title.is_none() && status.is_none() {
        return Err((StatusCode::BAD_REQUEST, "No editable fields provided".to_string()));
    }
    ensure_schema_sync()?;
    let branch = resolve_branch(&headers);
    let pool = db::pool()?;
    let mut conn = pool.get().map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("Pool error: {e}")))?;
    let updated = diesel::sql_query(
        "UPDATE minutes_meetings SET title = COALESCE($1, title), \
         status = COALESCE($2, status) WHERE id = $3 AND branch_id = $4",
    )
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(title)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(status)
    .bind::<diesel::sql_types::Uuid, _>(parsed)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn).map_err(db::map_diesel_err)?;
    if updated == 0 { return Err((StatusCode::NOT_FOUND, "Meeting not found".to_string())); }
    Ok(Json(serde_json::json!({"success": true, "ok": true, "id": id})))
}