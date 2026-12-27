use axum::extract::Json;
use axum::http::{HeaderMap, StatusCode};
use diesel::RunQueryDsl;
use serde::Deserialize;
use uuid::Uuid;

use crate::db;
use crate::storage::ensure_schema_sync;

fn resolve_branch(headers: &HeaderMap) -> Uuid {
    botcore::shared::tenant::branch_from_claims(headers).unwrap_or_else(Uuid::nil)
}

#[derive(Debug, Deserialize)]
pub struct TranscriptForm {
    pub meeting_id: String,
    pub content: String,
    #[serde(default)]
    pub language: Option<String>,
}

const SUPPORTED_LANGUAGES: &[&str] = &[
    "pt-BR", "en-US", "es", "fr", "de", "it", "ja", "ko", "ru", "zh-CN",
];

/// Normalizes a language tag to one of the catalogues this app ships.
pub fn normalize_language(raw: Option<&str>) -> String {
    let value = raw.unwrap_or("").trim();
    if value.is_empty() {
        return "pt-BR".to_string();
    }
    if let Some(exact) = SUPPORTED_LANGUAGES
        .iter()
        .find(|lang| lang.eq_ignore_ascii_case(value))
    {
        return (*exact).to_string();
    }
    let lower = value.to_ascii_lowercase();
    let base = lower.split(|c| c == '-' || c == '_').next().unwrap_or("");
    match base {
        "pt" => "pt-BR".to_string(),
        "en" => "en-US".to_string(),
        "zh" => "zh-CN".to_string(),
        other if SUPPORTED_LANGUAGES.iter().any(|l| l.eq_ignore_ascii_case(other)) => {
            SUPPORTED_LANGUAGES
                .iter()
                .find(|l| l.eq_ignore_ascii_case(other))
                .map(|l| (*l).to_string())
                .unwrap_or_else(|| "pt-BR".to_string())
        }
        _ => "pt-BR".to_string(),
    }
}

/// Word count stored next to a transcript; shared with the sample fixture.
pub fn count_words(content: &str) -> i64 {
    i64::try_from(content.split_whitespace().count()).unwrap_or(i64::MAX)
}

/// Validates the transcript payload and returns the trimmed content, language
/// and word count. Empty transcripts are rejected instead of stored silently.
pub fn validate_transcript(
    meeting_id: &str,
    content: &str,
    language: Option<&str>,
) -> Result<(Uuid, String, String, i64), (StatusCode, String)> {
    let meeting = Uuid::parse_str(meeting_id.trim()).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            "meeting_id must be a UUID".to_string(),
        )
    })?;
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Transcript content is required".to_string(),
        ));
    }
    let lang = normalize_language(language);
    let words = count_words(trimmed);
    Ok((meeting, trimmed.to_string(), lang, words))
}

pub async fn create_transcript(
    headers: HeaderMap,
    Json(req): Json<TranscriptForm>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (meeting_id, content, language, word_count) =
        validate_transcript(&req.meeting_id, &req.content, req.language.as_deref())?;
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
    let meetings: Vec<IdRow> = diesel::sql_query(
        "SELECT id FROM minutes_meetings WHERE id = $1 AND branch_id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(meeting_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    if meetings.is_empty() {
        return Err((StatusCode::NOT_FOUND, "Meeting not found".to_string()));
    }

    // A retried submission (lost response) reuses the transcript already
    // stored for the same meeting instead of appending a duplicate.
    let existing: Vec<IdRow> = diesel::sql_query(
        "SELECT id FROM minutes_transcripts \
         WHERE branch_id = $1 AND meeting_id = $2 AND content = $3 \
         ORDER BY created_at DESC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .bind::<diesel::sql_types::Uuid, _>(meeting_id)
    .bind::<diesel::sql_types::Text, _>(&content)
    .load(&mut conn)
    .map_err(db::map_diesel_err)?;
    if let Some(row) = existing.into_iter().next() {
        return Ok(Json(serde_json::json!({
            "ok": true, "id": row.id, "meeting_id": meeting_id,
            "language": language, "word_count": word_count, "duplicate": true,
        })));
    }

    let id = Uuid::new_v4();
    diesel::sql_query(
        "INSERT INTO minutes_transcripts \
         (id, meeting_id, content, language, word_count, created_at, branch_id) \
         VALUES ($1, $2, $3, $4, $5, NOW(), $6)",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(meeting_id)
    .bind::<diesel::sql_types::Text, _>(&content)
    .bind::<diesel::sql_types::Text, _>(&language)
    .bind::<diesel::sql_types::BigInt, _>(word_count)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    .map_err(db::map_diesel_err)?;
    if let Err(e) = diesel::sql_query(
        "UPDATE minutes_meetings SET transcript_id = $1 \
         WHERE id = $2 AND branch_id = $3",
    )
    .bind::<diesel::sql_types::Uuid, _>(id)
    .bind::<diesel::sql_types::Uuid, _>(meeting_id)
    .bind::<diesel::sql_types::Uuid, _>(branch)
    .execute(&mut conn)
    {
        log::warn!("minutes transcript link skip: {e}");
    }
    Ok(Json(serde_json::json!({
        "ok": true, "id": id, "meeting_id": meeting_id,
        "language": language, "word_count": word_count, "duplicate": false,
    })))
}

#[cfg(test)]
#[path = "transcripts_tests.rs"]
mod transcripts_tests;
