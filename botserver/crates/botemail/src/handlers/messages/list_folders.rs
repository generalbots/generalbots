use super::*;

#[cfg(feature = "mail")]
pub async fn list_folders(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(account_id): Path<String>,
) -> Result<Json<ApiResponse<Vec<FolderInfo>>>, (axum::http::StatusCode, String)> {
    let account_uuid = Uuid::parse_str(&account_id).map_err(|_| {
        (
            axum::http::StatusCode::BAD_REQUEST,
            "Invalid account ID".to_string(),
        )
    })?;
    // `user_id` is a diesel column/unit struct in this module's glob imports;
    // a same-named `let` would be a pattern, not a binding.
    let caller_id = extract_user_from_session(&headers).map_err(|_| {
        (
            axum::http::StatusCode::UNAUTHORIZED,
            "Sign in required".to_string(),
        )
    })?;

    let (imap_server, imap_port, username, encrypted_password) = {
        let pool = state.pool.clone();
        let account_info = tokio::task::spawn_blocking(move || {
            let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;

            let result: ImapCredentialsRow = diesel::sql_query(
                "SELECT imap_server, imap_port, username, password_encrypted \
                 FROM user_email_accounts \
                 WHERE id = $1 AND user_id = $2 AND is_active = true"
            )
            .bind::<diesel::sql_types::Uuid, _>(account_uuid)
            .bind::<diesel::sql_types::Uuid, _>(caller_id)
            .get_result(&mut db_conn)
            .map_err(|e| format!("Account not found: {e}"))?;

            Ok::<_, String>(result)
        })
        .await
        .map_err(|e| {
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                format!("Task join error: {e}"),
            )
        })?
        .map_err(|e| {
            if e.starts_with("DB connection error") {
                (
                    axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                    "Mail account store unavailable".to_string(),
                )
            } else {
                // A foreign or unknown account is indistinguishable from
                // missing: do not disclose whether the UUID exists.
                (axum::http::StatusCode::NOT_FOUND, "Account not found".to_string())
            }
        })?;

        (
            account_info.imap_server,
            account_info.imap_port,
            account_info.username,
            account_info.password_encrypted,
        )
    };

    let password = decrypt_password(&encrypted_password)
        .map_err(|_| (axum::http::StatusCode::BAD_GATEWAY, "Mail account unavailable".to_string()))?;
    let client = imap::ClientBuilder::new(imap_server.as_str(), imap_port as u16)
        .connect()
        .map_err(|_| (axum::http::StatusCode::BAD_GATEWAY, "Mail server unreachable".to_string()))?;
    let mut session = client
        .login(&username, &password)
        .map_err(|_| (axum::http::StatusCode::BAD_GATEWAY, "Mail sign-in failed".to_string()))?;

    let folders = session
        .list(None, Some("*"))
        .map_err(|_| (axum::http::StatusCode::BAD_GATEWAY, "Folder listing failed".to_string()))?;

    let folder_list: Vec<FolderInfo> = folders
        .iter()
        .map(|f| FolderInfo {
            name: f.name().to_string(),
            path: f.name().to_string(),
            unread_count: 0,
            total_count: 0,
        })
        .collect();

    if let Err(e) = session.logout() {
        log::warn!("IMAP logout failed: {e}");
    }
    Ok(Json(ApiResponse {
        success: true,
        data: Some(folder_list),
        message: None,
    }))
}
#[cfg(not(feature = "mail"))]
pub async fn list_folders(
    State(_state): State<Arc<AppState>>,
    Path(_account_id): Path<String>,
) -> Result<Json<ApiResponse<Vec<FolderInfo>>>, (axum::http::StatusCode, String)> {
    Ok(Json(ApiResponse {
        success: false,
        data: Some(Vec::new()),
        message: Some("Mail feature not enabled".to_string()),
    }))
}
