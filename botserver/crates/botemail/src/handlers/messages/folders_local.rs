//! Local folder management for the Mail navigation pane (#3482).
//!
//! Folders are a local view over `email_messages.folder`. The poller writes
//! whatever the provider reports (`INBOX`, `Sent`, `Drafts`, …); a folder the
//! user creates is remembered in `email_folders` so it stays visible before
//! the first message lands in it. Nothing here talks IMAP: renaming or
//! removing a folder changes this mailbox cache only, and the answer says so.
//! Provider-side folder administration is not implemented, and the command
//! reports that explicitly instead of pretending it happened.

use super::*;

/// Folders that belong to the mail protocol and its fixed views. They can be
/// filled, emptied and read, never renamed or removed.
const SYSTEM_FOLDERS: [&str; 9] = [
    "inbox", "sent", "drafts", "trash", "archive", "spam", "junk", "outbox", "starred",
];

pub(crate) fn is_system_folder(name: &str) -> bool {
    SYSTEM_FOLDERS
        .iter()
        .any(|folder| folder.eq_ignore_ascii_case(name.trim()))
}

/// A folder name must be a single path segment: no separators, no control
/// characters, no leading dot (which would hide it from the navigation).
fn valid_folder_name(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 100 {
        return None;
    }
    let invalid = trimmed.starts_with('.')
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.chars().any(|c| c.is_control());
    if invalid {
        return None;
    }
    Some(trimmed.to_string())
}

async fn resolve_account(
    pool: &crate::models::DbPool,
    user_id: Uuid,
    account_id: Option<Uuid>,
) -> Result<Uuid, String> {
    if let Some(id) = account_id {
        let mut conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
        #[derive(diesel::QueryableByName)]
        struct Row {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            id: Uuid,
        }
        let found = diesel::sql_query(
            "SELECT id FROM user_email_accounts WHERE id = $1 AND user_id = $2 AND is_active = true",
        )
        .bind::<diesel::sql_types::Uuid, _>(id)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<Row>(&mut conn)
        .optional()
        .map_err(|e| format!("Account lookup failed: {e}"))?;
        return found
            .map(|row| row.id)
            .ok_or_else(|| "That mailbox is not available to you.".to_string());
    }
    let mut conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
    #[derive(diesel::QueryableByName)]
    struct Row {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    diesel::sql_query(
        "SELECT id FROM user_email_accounts WHERE user_id = $1 AND is_active = true \
         ORDER BY is_primary DESC, created_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<Row>(&mut conn)
    .optional()
    .map_err(|e| format!("Account lookup failed: {e}"))?
    .map(|row| row.id)
    .ok_or_else(|| "No mailbox is connected yet.".to_string())
}

/// True when the folder already exists for that account, either in the folder
/// catalogue or because a message is filed there.
fn folder_exists(conn: &mut crate::models::DbConn, account_id: Uuid, name: &str) -> Result<bool, String> {
    #[derive(diesel::QueryableByName)]
    struct Count {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let in_catalogue = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM email_folders \
         WHERE account_id = $1 AND LOWER(folder_name) = LOWER($2)",
    )
    .bind::<diesel::sql_types::Uuid, _>(account_id)
    .bind::<diesel::sql_types::Text, _>(name)
    .get_result::<Count>(conn)
    .map_err(|e| format!("Folder lookup failed: {e}"))?;
    if in_catalogue.count > 0 {
        return Ok(true);
    }
    let in_messages = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM email_messages \
         WHERE account_id = $1 AND LOWER(folder) = LOWER($2)",
    )
    .bind::<diesel::sql_types::Uuid, _>(account_id)
    .bind::<diesel::sql_types::Text, _>(name)
    .get_result::<Count>(conn)
    .map_err(|e| format!("Folder lookup failed: {e}"))?;
    Ok(in_messages.count > 0)
}

/// Creates an empty local folder. It appears immediately in the navigation;
/// it is not created on the provider until a message is filed into it (and
/// that part is local-only, as the response states).
pub async fn create_folder(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<FolderCreateRequest>,
) -> Result<Json<ApiResponse<FolderChange>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    let name = valid_folder_name(&request.name)
        .ok_or_else(|| EmailError("A folder name is required.".to_string()))?;
    if is_system_folder(&name) {
        return Ok(Json(folder_refused(
            "That name belongs to a system folder. Choose another name.",
        )));
    }
    let pool = state.pool.clone();
    let outcome = tokio::task::spawn_blocking(move || -> Result<FolderChange, String> {
        let account_id = futures_block_on(resolve_account(&pool, user_id, request.account_id))?;
        let mut conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
        if folder_exists(&mut conn, account_id, &name)? {
            return Err(format!("A folder named \"{name}\" already exists."));
        }
        diesel::sql_query(
            "INSERT INTO email_folders \
             (id, account_id, folder_name, folder_path, unread_count, total_count, created_at, updated_at) \
             VALUES ($1, $2, $3, $3, 0, 0, NOW(), NOW())",
        )
        .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
        .bind::<diesel::sql_types::Uuid, _>(account_id)
        .bind::<diesel::sql_types::Text, _>(&name)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to create the folder: {e}"))?;
        Ok(FolderChange {
            folder: name,
            moved: 0,
            local_only: true,
        })
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?;
    Ok(Json(match outcome {
        Ok(change) => ApiResponse {
            success: true,
            data: Some(change),
            message: Some("Folder created in this mailbox.".to_string()),
        },
        Err(message) => ApiResponse {
            success: false,
            data: None,
            message: Some(message),
        },
    }))
}

/// Renames a local folder and re-files every message in it. System folders
/// and a name that already exists are refused, so the navigation never holds
/// two rows with the same text.
pub async fn rename_folder(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<FolderRenameRequest>,
) -> Result<Json<ApiResponse<FolderChange>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    if is_system_folder(&request.from) {
        return Ok(Json(folder_refused(
            "System folders cannot be renamed.",
        )));
    }
    let from = valid_folder_name(&request.from)
        .ok_or_else(|| EmailError("The folder to rename is missing.".to_string()))?;
    let to = valid_folder_name(&request.to)
        .ok_or_else(|| EmailError("A new folder name is required.".to_string()))?;
    if is_system_folder(&to) {
        return Ok(Json(folder_refused(
            "That name belongs to a system folder. Choose another name.",
        )));
    }
    let pool = state.pool.clone();
    let outcome = tokio::task::spawn_blocking(move || -> Result<FolderChange, String> {
        let account_id = futures_block_on(resolve_account(&pool, user_id, request.account_id))?;
        let mut conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
        if folder_exists(&mut conn, account_id, &to)? {
            return Err(format!("A folder named \"{to}\" already exists."));
        }
        diesel::sql_query(
            "UPDATE email_folders SET folder_name = $3, folder_path = $3, updated_at = NOW() \
             WHERE account_id = $1 AND folder_name = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(account_id)
        .bind::<diesel::sql_types::Text, _>(&from)
        .bind::<diesel::sql_types::Text, _>(&to)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to rename the folder: {e}"))?;
        let moved = diesel::sql_query(
            "UPDATE email_messages SET folder = $3 \
             WHERE account_id = $1 AND folder = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(account_id)
        .bind::<diesel::sql_types::Text, _>(&from)
        .bind::<diesel::sql_types::Text, _>(&to)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to re-file the messages: {e}"))?;
        Ok(FolderChange {
            folder: to,
            moved,
            local_only: true,
        })
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?;
    Ok(Json(match outcome {
        Ok(change) => ApiResponse {
            success: true,
            data: Some(change),
            message: Some("Folder renamed in this mailbox.".to_string()),
        },
        Err(message) => ApiResponse {
            success: false,
            data: None,
            message: Some(message),
        },
    }))
}

/// Removes a local folder. Its messages move to Trash, never disappear, and
/// the answer states how many were re-filed.
pub async fn delete_folder(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<FolderDeleteRequest>,
) -> Result<Json<ApiResponse<FolderChange>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    if is_system_folder(&request.name) {
        return Ok(Json(folder_refused("System folders cannot be removed.")));
    }
    let name = valid_folder_name(&request.name)
        .ok_or_else(|| EmailError("The folder to remove is missing.".to_string()))?;
    let pool = state.pool.clone();
    let outcome = tokio::task::spawn_blocking(move || -> Result<FolderChange, String> {
        let account_id = futures_block_on(resolve_account(&pool, user_id, request.account_id))?;
        let mut conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
        let moved = diesel::sql_query(
            "UPDATE email_messages SET folder = 'trash' \
             WHERE account_id = $1 AND folder = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(account_id)
        .bind::<diesel::sql_types::Text, _>(&name)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to move the messages to Trash: {e}"))?;
        diesel::sql_query(
            "DELETE FROM email_folders WHERE account_id = $1 AND folder_name = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(account_id)
        .bind::<diesel::sql_types::Text, _>(&name)
        .execute(&mut conn)
        .map_err(|e| format!("Failed to remove the folder: {e}"))?;
        Ok(FolderChange {
            folder: name,
            moved,
            local_only: true,
        })
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?;
    Ok(Json(match outcome {
        Ok(change) => ApiResponse {
            success: true,
            data: Some(change),
            message: Some("Folder removed from this mailbox.".to_string()),
        },
        Err(message) => ApiResponse {
            success: false,
            data: None,
            message: Some(message),
        },
    }))
}

/// Files a selection into a folder (Move to, drag and drop, category menus
/// that move mail). Archive and Trash are valid destinations; a custom folder
/// is remembered in `email_folders` so it stays in the navigation.
pub async fn move_emails_bulk(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<BulkMoveRequest>,
) -> Result<Json<ApiResponse<FolderChange>>, EmailError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| EmailError("Authentication required".to_string()))?;
    let folder = valid_folder_name(&request.folder)
        .ok_or_else(|| EmailError("A destination folder is required.".to_string()))?;
    let pool = state.pool.clone();
    let outcome = tokio::task::spawn_blocking(move || -> Result<FolderChange, String> {
        let ids = crate::conversation_store::owned_message_ids(&pool, user_id, &request.ids)?;
        if ids.is_empty() {
            return Err("Nothing was moved: the selection is no longer in this mailbox.".to_string());
        }
        let mut conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
        #[derive(diesel::QueryableByName)]
        struct AccountRow {
            #[diesel(sql_type = diesel::sql_types::Uuid)]
            account_id: Uuid,
        }
        let accounts: Vec<AccountRow> = diesel::sql_query(
            "SELECT DISTINCT m.account_id FROM email_messages m WHERE m.id = ANY($1)",
        )
        .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&ids)
        .load(&mut conn)
        .map_err(|e| format!("Failed to resolve the destination account: {e}"))?;
        if !is_system_folder(&folder) {
            for account in &accounts {
                if folder_exists(&mut conn, account.account_id, &folder)? {
                    continue;
                }
                diesel::sql_query(
                    "INSERT INTO email_folders \
                     (id, account_id, folder_name, folder_path, unread_count, total_count, created_at, updated_at) \
                     VALUES ($1, $2, $3, $3, 0, 0, NOW(), NOW())",
                )
                .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
                .bind::<diesel::sql_types::Uuid, _>(account.account_id)
                .bind::<diesel::sql_types::Text, _>(&folder)
                .execute(&mut conn)
                .map_err(|e| format!("Failed to remember the destination folder: {e}"))?;
            }
        }
        let moved = diesel::sql_query("UPDATE email_messages SET folder = $2 WHERE id = ANY($1)")
            .bind::<diesel::sql_types::Array<diesel::sql_types::Uuid>, _>(&ids)
            .bind::<diesel::sql_types::Text, _>(&folder)
            .execute(&mut conn)
            .map_err(|e| format!("Failed to move the messages: {e}"))?;
        Ok(FolderChange {
            folder,
            moved,
            local_only: true,
        })
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?;
    Ok(Json(match outcome {
        Ok(change) => ApiResponse {
            success: true,
            data: Some(change),
            message: Some("Messages moved in this mailbox.".to_string()),
        },
        Err(message) => ApiResponse {
            success: false,
            data: None,
            message: Some(message),
        },
    }))
}

fn folder_refused(message: &str) -> ApiResponse<FolderChange> {
    ApiResponse {
        success: false,
        data: None,
        message: Some(message.to_string()),
    }
}

/// `resolve_account` is `async` for symmetry with the handler layer, but it
/// only performs blocking pool work: run it inside the blocking task.
fn futures_block_on<F: std::future::Future>(future: F) -> F::Output {
    futures::executor::block_on(future)
}

#[cfg(test)]
mod tests {
    use super::{is_system_folder, valid_folder_name};

    #[test]
    fn system_folders_are_protected() {
        for name in ["INBOX", "Sent", "Trash", "archive", "Spam"] {
            assert!(is_system_folder(name), "{name} must be a system folder");
        }
        assert!(!is_system_folder("Projects"));
    }

    #[test]
    fn a_folder_is_one_visible_path_segment() {
        assert_eq!(valid_folder_name(" Projects ").as_deref(), Some("Projects"));
        assert_eq!(valid_folder_name(""), None);
        assert_eq!(valid_folder_name("a/b"), None);
        assert_eq!(valid_folder_name("../x"), None);
        assert_eq!(valid_folder_name(".hidden"), None);
        assert_eq!(valid_folder_name(&"x".repeat(101)), None);
    }
}
