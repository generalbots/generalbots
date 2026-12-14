use super::*;

// Bulk folder updates are conversation-aware (#3232): an id that names a
// conversation (`UUIDv5`) expands to every message of it, so archiving or
// deleting a row can never leave a half-thread behind. Plain message ids
// (search results) keep acting on one message.
//
// #3481 — one-click archive is reversible. The archive command answers the
// original folder and read state of every message it moved, and the restore
// command puts them back. Nothing here keeps a server-side undo stack: the
// caller holds the snapshot it was given, so a reload cannot resurrect a
// stale archive and two tabs never fight over one global undo slot.

/// One message as it was before an archive, enough to undo it.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ArchivedEntry {
    pub id: Uuid,
    pub folder: String,
    pub is_read: bool,
}

/// What the archive actually changed, plus the ids that matched nothing.
#[derive(Debug, serde::Serialize)]
pub struct ArchiveOutcome {
    pub archived: Vec<ArchivedEntry>,
    pub skipped: Vec<Uuid>,
}

#[derive(Debug, serde::Deserialize)]
pub struct RestoreRequest {
    pub entries: Vec<ArchivedEntry>,
}

#[derive(Debug, serde::Serialize)]
pub struct RestoreOutcome {
    pub restored: usize,
    pub failed: Vec<Uuid>,
}

pub async fn archive_emails_bulk(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<BulkActionRequest>,
) -> Result<Json<ApiResponse<ArchiveOutcome>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    let pool = state.pool.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let ids = crate::conversation_store::owned_message_ids(&pool, user_id, &request.ids)?;
        if ids.is_empty() {
            return Ok::<_, String>(ArchiveOutcome {
                archived: Vec::new(),
                skipped: request.ids.clone(),
            });
        }
        let mut db_conn = pool
            .get()
            .map_err(|e| format!("DB connection error: {e}"))?;
        // Snapshot first: the undo command needs the folder and the unread
        // state each message had before the move (#3481).
        #[derive(diesel::QueryableByName)]
        struct Before {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
            #[diesel(sql_type = diesel::sql_types::Varchar)]
            folder: String,
            #[diesel(sql_type = diesel::sql_types::Bool)]
            is_read: bool,
        }
        let before = diesel::sql_query(
            "SELECT m.id, m.folder, COALESCE(m.is_read, false) AS is_read \
             FROM email_messages m \
             WHERE m.id = ANY($1)",
        )
        .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&ids)
        .load::<Before>(&mut db_conn)
        .map_err(|e| format!("Failed to read the messages to archive: {e}"))?;
        if before.is_empty() {
            return Ok::<_, String>(ArchiveOutcome {
                archived: Vec::new(),
                skipped: request.ids.clone(),
            });
        }
        let archived: Vec<ArchivedEntry> = before
            .iter()
            .map(|row| ArchivedEntry {
                id: row.id,
                folder: row.folder.clone(),
                is_read: row.is_read,
            })
            .collect();
        let archived_ids: Vec<Uuid> = archived.iter().map(|entry| entry.id).collect();
        diesel::sql_query("UPDATE email_messages SET folder = 'archive' WHERE id = ANY($1)")
            .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&archived_ids)
            .execute(&mut db_conn)
            .map_err(|e| format!("Failed to archive emails: {e}"))?;
        let skipped: Vec<Uuid> = ids
            .into_iter()
            .filter(|id| !archived_ids.contains(id))
            .collect();
        Ok::<_, String>(ArchiveOutcome { archived, skipped })
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?
    .map_err(EmailError)?;

    if outcome.archived.is_empty() {
        // #3481 — an empty update must not read as success.
        return Ok(Json(ApiResponse {
            success: false,
            data: Some(outcome),
            message: Some("Nothing was archived: the selection is no longer in this mailbox.".to_string()),
        }));
    }
    let message = if outcome.skipped.is_empty() {
        "Archived".to_string()
    } else {
        format!(
            "Archived {} of {} messages; {} were no longer available.",
            outcome.archived.len(),
            outcome.archived.len() + outcome.skipped.len(),
            outcome.skipped.len()
        )
    };
    Ok(Json(ApiResponse {
        success: true,
        data: Some(outcome),
        message: Some(message),
    }))
}

/// Puts every message back into the folder and read state the archive
/// snapshot recorded. Scoped to the caller's accounts, one row at a time so a
/// failure names the ids it could not restore (#3481).
pub async fn restore_emails_bulk(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<RestoreRequest>,
) -> Result<Json<ApiResponse<RestoreOutcome>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    let pool = state.pool.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let mut db_conn = pool
            .get()
            .map_err(|e| format!("DB connection error: {e}"))?;
        let mut restored = 0usize;
        let mut failed: Vec<Uuid> = Vec::new();
        for entry in &request.entries {
            let folder = entry.folder.trim();
            if folder.is_empty() || folder.len() > 255 {
                failed.push(entry.id);
                continue;
            }
            let changed = diesel::sql_query(
                "UPDATE email_messages m SET folder = $3, is_read = $4 \
                 FROM user_email_accounts a \
                 WHERE m.id = $1 AND a.id = m.account_id AND a.user_id = $2",
            )
            .bind::<diesel::sql_types::Uuid, _>(entry.id)
            .bind::<diesel::sql_types::Uuid, _>(user_id)
            .bind::<diesel::sql_types::Text, _>(folder)
            .bind::<diesel::sql_types::Bool, _>(entry.is_read)
            .execute(&mut db_conn)
            .map_err(|e| format!("Failed to restore an archived message: {e}"))?;
            if changed > 0 {
                restored += 1;
            } else {
                failed.push(entry.id);
            }
        }
        Ok::<_, String>(RestoreOutcome { restored, failed })
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?
    .map_err(EmailError)?;

    let success = outcome.restored > 0;
    let message = if success && outcome.failed.is_empty() {
        format!("Restored {} messages", outcome.restored)
    } else if success {
        format!(
            "Restored {} of {} messages; {} were no longer available.",
            outcome.restored,
            outcome.restored + outcome.failed.len(),
            outcome.failed.len()
        )
    } else {
        "Nothing was restored: the messages are no longer available.".to_string()
    };
    Ok(Json(ApiResponse {
        success,
        data: Some(outcome),
        message: Some(message),
    }))
}

pub async fn mark_emails_read_bulk(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<BulkMarkReadRequest>,
) -> Result<Json<ApiResponse<()>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    let pool = state.pool.clone();
    let updated = tokio::task::spawn_blocking(move || {
        let ids = crate::conversation_store::owned_message_ids(&pool, user_id, &request.ids)?;
        if ids.is_empty() {
            return Ok::<_, String>(0usize);
        }
        let mut db_conn = pool
            .get()
            .map_err(|e| format!("DB connection error: {e}"))?;
        let changed = diesel::sql_query("UPDATE email_messages SET is_read = $1 WHERE id = ANY($2)")
            .bind::<diesel::sql_types::Bool, _>(request.is_read)
            .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&ids)
            .execute(&mut db_conn)
            .map_err(|e| format!("Failed to mark emails as read: {e}"))?;
        Ok::<_, String>(changed)
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?
    .map_err(EmailError)?;

    if updated == 0 {
        return Ok(Json(ApiResponse {
            success: false,
            data: Some(()),
            message: Some("Nothing was updated: the selection is no longer in this mailbox.".to_string()),
        }));
    }
    Ok(Json(ApiResponse {
        success: true,
        data: Some(()),
        message: Some("Emails updated successfully".to_string()),
    }))
}

pub async fn delete_emails_bulk(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<BulkActionRequest>,
) -> Result<Json<ApiResponse<()>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    let pool = state.pool.clone();
    let changed = tokio::task::spawn_blocking(move || {
        let ids = crate::conversation_store::owned_message_ids(&pool, user_id, &request.ids)?;
        if ids.is_empty() {
            return Ok::<_, String>(0usize);
        }
        let mut db_conn = pool
            .get()
            .map_err(|e| format!("DB connection error: {e}"))?;
        diesel::sql_query("UPDATE email_messages SET folder = 'trash' WHERE id = ANY($1)")
            .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&ids)
            .execute(&mut db_conn)
            .map_err(|e| format!("Failed to delete emails: {e}"))
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?
    .map_err(EmailError)?;

    if changed == 0 {
        return Ok(Json(ApiResponse {
            success: false,
            data: Some(()),
            message: Some("Nothing was deleted: the selection is no longer in this mailbox.".to_string()),
        }));
    }
    Ok(Json(ApiResponse {
        success: true,
        data: Some(()),
        message: Some("Emails deleted successfully".to_string()),
    }))
}

#[cfg(test)]
mod tests {
    use super::{ArchivedEntry, RestoreRequest};

    #[test]
    fn a_restore_request_carries_the_original_folder_and_read_state() {
        let request: RestoreRequest = serde_json::from_str(
            r#"{"entries":[{"id":"00000000-0000-0000-0000-000000000001","folder":"INBOX","is_read":false}]}"#,
        )
        .expect("restore request parses");
        assert_eq!(request.entries.len(), 1);
        let entry: &ArchivedEntry = &request.entries[0];
        assert_eq!(entry.folder, "INBOX");
        assert!(!entry.is_read);
    }

    #[test]
    fn an_archive_snapshot_serializes_the_undo_fields() {
        let entry = ArchivedEntry {
            id: uuid::Uuid::nil(),
            folder: "Sent".to_string(),
            is_read: true,
        };
        let json = serde_json::to_string(&entry).expect("snapshot serializes");
        assert!(json.contains("\"folder\":\"Sent\""));
        assert!(json.contains("\"is_read\":true"));
    }
}
