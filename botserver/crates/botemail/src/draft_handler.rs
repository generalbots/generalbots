use axum::{
    extract::{Path, State},
    Json,
};
use diesel::prelude::*;
use log::info;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::models::extract_user_from_session;
use crate::models::AppState;

#[derive(Debug, Deserialize)]
pub struct DraftRequest {
    pub account_id: String,
    pub to: String,
    pub cc: Option<String>,
    pub bcc: Option<String>,
    pub subject: Option<String>,
    pub body_html: Option<String>,
    pub body_text: Option<String>,
    pub draft_id: Option<String>,
    /// #3680 — client-generated stable identity for retry-safe autosave.
    #[serde(default)]
    pub client_draft_key: Option<String>,
    /// #3483 — unsent files survive close/reopen and a conflict as metadata
    /// (name, MIME type, size) so the composer can ask for them again.
    #[serde(default)]
    pub attachments: Option<serde_json::Value>,
}

#[derive(Debug, Serialize)]
pub struct DraftResponse {
    pub id: String,
    pub updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_draft_key: Option<String>,
}

#[derive(QueryableByName)]
struct TimestampRow {
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    ts: chrono::DateTime<chrono::Utc>,
}

pub async fn upsert_draft(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(req): Json<DraftRequest>,
) -> Result<Json<DraftResponse>, DraftError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| DraftError("Authentication required".into()))?;

    let account_uuid =
        Uuid::parse_str(&req.account_id).map_err(|_| DraftError("Invalid account ID".into()))?;

    let body_combined = match (req.body_html.as_deref(), req.body_text.as_deref()) {
        (Some(html), Some(text)) => format!("<!--html-->{html}\n{text}"),
        (Some(html), None) => html.to_string(),
        (None, Some(text)) => text.to_string(),
        (None, None) => String::new(),
    };
    let attachments = req
        .attachments
        .clone()
        .filter(serde_json::Value::is_array)
        .unwrap_or_else(|| serde_json::json!([]));

    let pool = state.pool.clone();
    let default_bot = state.get_default_bot.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut db = pool.get().map_err(|e| format!("DB pool error: {e}"))?;
        let client_key = match req.client_draft_key.as_deref().map(str::trim) {
            Some("") | None => None,
            Some(value)
                if value.len() <= 120
                    && value
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')) =>
            {
                Some(value.to_string())
            }
            Some(_) => return Err("Invalid client draft key".to_string()),
        };

        if let Some(ref draft_id_str) = req.draft_id {
            let draft_uuid = Uuid::parse_str(draft_id_str)
                .map_err(|_| "Invalid draft ID".to_string())?;

            let affected = diesel::sql_query(
                "UPDATE email_drafts SET \
                 to_address = $2, cc_address = $3, bcc_address = $4, \
                 subject = $5, body = $6, updated_at = NOW(), attachments = $8, \
                 client_draft_key = COALESCE($9, client_draft_key) \
                 WHERE id = $1 AND user_id = $7",
            )
            .bind::<diesel::sql_types::Uuid, _>(draft_uuid)
            .bind::<diesel::sql_types::Text, _>(&req.to)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.cc.as_deref())
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.bcc.as_deref())
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.subject.as_deref())
            .bind::<diesel::sql_types::Text, _>(&body_combined)
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .bind::<diesel::sql_types::Jsonb, _>(&attachments)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(client_key.as_deref())
            .execute(&mut db)
            .map_err(|e| format!("Draft update failed: {e}"))?;

            if affected == 0 {
                return Err("Draft not found or access denied".to_string());
            }

            // QueryableByName maps columns to the struct field name (`ts`),
            // so both timestamp selects must alias the column. Without this
            // the write committed but the response answered HTTP 500 with
            // "Column `ts` was not present in query" and no draft id (#4282).
            let row: TimestampRow = diesel::sql_query(
                "SELECT updated_at AS ts FROM email_drafts WHERE id = $1",
            )
            .bind::<diesel::sql_types::Uuid, _>(draft_uuid)
            .get_result(&mut db)
            .map_err(|e| format!("Failed to read updated_at: {e}"))?;

            Ok::<_, String>((draft_uuid, row.ts, client_key))
        } else {
            #[derive(QueryableByName)]
            struct IdRow {
                #[diesel(sql_type = diesel::sql_types::Uuid)]
                id: Uuid,
            }
            let existing_id = if let Some(ref key) = client_key {
                diesel::sql_query(
                    "SELECT id FROM email_drafts WHERE user_id = $1 AND client_draft_key = $2 LIMIT 1",
                )
                .bind::<diesel::sql_types::Uuid, _>(user_id)
                .bind::<diesel::sql_types::Text, _>(key)
                .get_result::<IdRow>(&mut db)
                .optional()
                .map_err(|e| format!("Draft key lookup failed: {e}"))?
                .map(|row| row.id)
            } else {
                None
            };

            let new_id = existing_id.unwrap_or_else(Uuid::new_v4);
            if existing_id.is_none() && client_key.is_none() {
                // #4282 — email_drafts.branch_id is NOT NULL after workspace scoping.
                let (branch_id, _) = crate::models::workspace_ids(&mut db, &default_bot)?;
                diesel::sql_query(
                    "INSERT INTO email_drafts \
                     (id, user_id, account_id, to_address, cc_address, bcc_address, subject, body, attachments, branch_id) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
                )
                .bind::<diesel::sql_types::Uuid, _>(new_id)
                .bind::<diesel::sql_types::Uuid, _>(user_id)
                .bind::<diesel::sql_types::Uuid, _>(account_uuid)
                .bind::<diesel::sql_types::Text, _>(&req.to)
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.cc.as_deref())
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.bcc.as_deref())
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.subject.as_deref())
                .bind::<diesel::sql_types::Text, _>(&body_combined)
                .bind::<diesel::sql_types::Jsonb, _>(&attachments)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .execute(&mut db)
                .map_err(|e| format!("Draft insert failed: {e}"))?;
                let row: TimestampRow = diesel::sql_query(
                    "SELECT created_at AS ts FROM email_drafts WHERE id = $1",
                )
                .bind::<diesel::sql_types::Uuid, _>(new_id)
                .get_result(&mut db)
                .map_err(|e| format!("Failed to read created_at: {e}"))?;
                return Ok::<_, String>((new_id, row.ts, None));
            }
            if existing_id.is_some() {
                diesel::sql_query(
                    "UPDATE email_drafts SET \
                     to_address = $2, cc_address = $3, bcc_address = $4, \
                     subject = $5, body = $6, updated_at = NOW(), attachments = $8, \
                     client_draft_key = COALESCE($9, client_draft_key) \
                     WHERE id = $1 AND user_id = $7",
                )
                .bind::<diesel::sql_types::Uuid, _>(new_id)
                .bind::<diesel::sql_types::Text, _>(&req.to)
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.cc.as_deref())
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.bcc.as_deref())
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.subject.as_deref())
                .bind::<diesel::sql_types::Text, _>(&body_combined)
                .bind::<diesel::sql_types::Uuid, _>(user_id)
                .bind::<diesel::sql_types::Jsonb, _>(&attachments)
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(client_key.as_deref())
                .execute(&mut db)
                .map_err(|e| format!("Draft update failed: {e}"))?;
            } else {
                // #4282 — email_drafts.branch_id is NOT NULL after workspace scoping.
                let (branch_id, _) = crate::models::workspace_ids(&mut db, &default_bot)?;

                diesel::sql_query(
                    "INSERT INTO email_drafts \
                     (id, user_id, account_id, to_address, cc_address, bcc_address, subject, body, attachments, branch_id, client_draft_key) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
                     ON CONFLICT (user_id, client_draft_key) WHERE client_draft_key IS NOT NULL DO NOTHING",
                )
                .bind::<diesel::sql_types::Uuid, _>(new_id)
                .bind::<diesel::sql_types::Uuid, _>(user_id)
                .bind::<diesel::sql_types::Uuid, _>(account_uuid)
                .bind::<diesel::sql_types::Text, _>(&req.to)
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.cc.as_deref())
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.bcc.as_deref())
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.subject.as_deref())
                .bind::<diesel::sql_types::Text, _>(&body_combined)
                .bind::<diesel::sql_types::Jsonb, _>(&attachments)
                .bind::<diesel::sql_types::Uuid, _>(branch_id)
                .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(client_key.as_deref())
                .execute(&mut db)
                .map_err(|e| format!("Draft insert failed: {e}"))?;
            }

            let final_id = if existing_id.is_some() {
                new_id
            } else if let Some(ref key) = client_key {
                // A concurrent autosave with the same key may have won the
                // insert; resolve to that row and refresh it with this payload.
                let row: IdRow = diesel::sql_query(
                    "SELECT id FROM email_drafts WHERE user_id = $1 AND client_draft_key = $2 LIMIT 1",
                )
                .bind::<diesel::sql_types::Uuid, _>(user_id)
                .bind::<diesel::sql_types::Text, _>(key)
                .get_result::<IdRow>(&mut db)
                .map_err(|e| format!("Draft key resolve failed: {e}"))?;
                if row.id != new_id {
                    diesel::sql_query(
                        "UPDATE email_drafts SET \
                         to_address = $2, cc_address = $3, bcc_address = $4, \
                         subject = $5, body = $6, updated_at = NOW(), attachments = $8 \
                         WHERE id = $1 AND user_id = $7",
                    )
                    .bind::<diesel::sql_types::Uuid, _>(row.id)
                    .bind::<diesel::sql_types::Text, _>(&req.to)
                    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.cc.as_deref())
                    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.bcc.as_deref())
                    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(req.subject.as_deref())
                    .bind::<diesel::sql_types::Text, _>(&body_combined)
                    .bind::<diesel::sql_types::Uuid, _>(user_id)
                    .bind::<diesel::sql_types::Jsonb, _>(&attachments)
                    .execute(&mut db)
                    .map_err(|e| format!("Draft update failed: {e}"))?;
                }
                row.id
            } else {
                new_id
            };

            let row: TimestampRow = diesel::sql_query(
                "SELECT updated_at AS ts FROM email_drafts WHERE id = $1",
            )
            .bind::<diesel::sql_types::Uuid, _>(final_id)
            .get_result(&mut db)
            .map_err(|e| format!("Failed to read updated_at: {e}"))?;

            Ok::<_, String>((final_id, row.ts, client_key))
        }
    })
    .await;

    let (id, ts, client_key) = result
        .map_err(|e| DraftError(format!("Task error: {e}")))?
        .map_err(DraftError)?;

    info!("Draft saved: id={id}");
    Ok(Json(DraftResponse {
        id: id.to_string(),
        updated_at: ts.to_rfc3339(),
        client_draft_key: client_key,
    }))
}

#[derive(QueryableByName)]
struct DraftRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    account_id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    to_address: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    cc_address: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    bcc_address: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
    subject: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    body: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    attachments: Value,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    updated_at: chrono::DateTime<chrono::Utc>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Varchar>)]
    client_draft_key: Option<String>,
}

/// #3483 — reopens a saved draft. The mailbox is not contacted: the stored
/// row is the draft, and the caller can keep editing it or send it.
pub async fn get_draft(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, DraftError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| DraftError("Authentication required".into()))?;
    let draft_id = Uuid::parse_str(&id).map_err(|_| DraftError("Invalid draft ID".into()))?;
    let pool = state.pool.clone();
    let row = tokio::task::spawn_blocking(move || {
        let mut db = pool.get().map_err(|e| format!("DB pool error: {e}"))?;
        let row: DraftRow = diesel::sql_query(
            "SELECT id, account_id, to_address, cc_address, bcc_address, subject, body, \
             attachments, updated_at, client_draft_key FROM email_drafts WHERE id = $1 AND user_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(draft_id)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result(&mut db)
        .map_err(|_| "Draft not found".to_string())?;
        Ok::<_, String>(row)
    })
    .await
    .map_err(|e| DraftError(format!("Task error: {e}")))?
    .map_err(DraftError)?;
    Ok(Json(json!({
        "id": row.id,
        "account_id": row.account_id,
        "to": row.to_address,
        "cc": row.cc_address,
        "bcc": row.bcc_address,
        "subject": row.subject,
        "body": row.body,
        "attachments": row.attachments,
        "updated_at": row.updated_at.to_rfc3339(),
        "client_draft_key": row.client_draft_key,
    })))
}

/// Discards a saved draft. Sending a draft calls this after the message is
/// accepted, so the Drafts view never keeps a sent copy.
pub async fn delete_draft(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(id): Path<String>,
) -> Result<Json<Value>, DraftError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| DraftError("Authentication required".into()))?;
    let draft_id = Uuid::parse_str(&id).map_err(|_| DraftError("Invalid draft ID".into()))?;
    let pool = state.pool.clone();
    let removed = tokio::task::spawn_blocking(move || {
        let mut db = pool.get().map_err(|e| format!("DB pool error: {e}"))?;
        diesel::sql_query("DELETE FROM email_drafts WHERE id = $1 AND user_id = $2")
            .bind::<diesel::sql_types::Uuid, _>(draft_id)
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .execute(&mut db)
            .map_err(|e| format!("Draft delete failed: {e}"))
    })
    .await
    .map_err(|e| DraftError(format!("Task error: {e}")))?
    .map_err(DraftError)?;
    if removed == 0 {
        return Err(DraftError("Draft not found".to_string()));
    }
    Ok(Json(json!({ "success": true, "id": draft_id })))
}

pub struct DraftError(pub String);

impl axum::response::IntoResponse for DraftError {
    fn into_response(self) -> axum::response::Response {
        let status = if self.0.contains("Authentication") {
            axum::http::StatusCode::UNAUTHORIZED
        } else if self.0.contains("Invalid client draft key") || self.0.contains("Invalid account ID") {
            axum::http::StatusCode::BAD_REQUEST
        } else if self.0.contains("not found") || self.0.contains("Invalid draft ID") {
            axum::http::StatusCode::NOT_FOUND
        } else {
            axum::http::StatusCode::INTERNAL_SERVER_ERROR
        };
        (status, self.0).into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_draft_request_defaults() {
        let req = DraftRequest {
            account_id: "00000000-0000-0000-0000-000000000001".into(),
            to: "user@example.com".into(),
            cc: None,
            bcc: None,
            subject: None,
            body_html: None,
            body_text: None,
            draft_id: None,
            client_draft_key: None,
            attachments: None,
        };
        assert!(req.cc.is_none());
        assert!(req.draft_id.is_none());
    }

    #[test]
    fn test_body_combined_html_only() {
        let html = Some("<p>Hello</p>".to_string());
        let text: Option<String> = None;
        let combined = match (html.as_deref(), text.as_deref()) {
            (Some(h), _) => h.to_string(),
            _ => String::new(),
        };
        assert_eq!(combined, "<p>Hello</p>");
    }
}
