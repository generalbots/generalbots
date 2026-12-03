//! `POST /api/email/list` — reads a mailbox over IMAP.
//!
//! Split out of `decrypt_password.rs` so the send path (D1) and the folder
//! reader stay readable and each file stays within the repository size limit.

use super::*;
#[cfg(feature = "mail")]
use crate::imap_folders::imap_folder_name;

#[cfg(feature = "mail")]
pub async fn list_emails(
    State(state): State<Arc<AppState>>,
    Json(request): Json<ListEmailsRequest>,
) -> Result<Json<ApiResponse<Vec<EmailResponse>>>, EmailError> {
    let account_uuid = Uuid::parse_str(&request.account_id)
        .map_err(|_| EmailError("Invalid account ID".to_string()))?;

    let (imap_server, imap_port, username, encrypted_password) = {
        let pool = state.pool.clone();
        let account_info = tokio::task::spawn_blocking(move || {
            let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;

            let result: ImapCredentialsRow = diesel::sql_query(
                "SELECT imap_server, imap_port, username, password_encrypted FROM user_email_accounts WHERE id = $1 AND is_active = true"
            )
            .bind::<diesel::sql_types::Uuid, _>(account_uuid)
            .get_result(&mut db_conn)
            .map_err(|e| format!("Account not found: {e}"))?;

            Ok::<_, String>(result)
        })
        .await
        .map_err(|e| EmailError(format!("Task join error: {e}")))?.map_err(EmailError)?;

        (
            account_info.imap_server,
            account_info.imap_port,
            account_info.username,
            account_info.password_encrypted,
        )
    };

    let password = decrypt_password(&encrypted_password).map_err(EmailError)?;
    let client = imap::ClientBuilder::new(imap_server.as_str(), imap_port as u16)
        .connect()
        .map_err(|e| EmailError(format!("Failed to connect to IMAP: {e:?}")))?;

    let mut session = client
        .login(&username, &password)
        .map_err(|e| EmailError(format!("Login failed: {e:?}")))?;

    let requested_folder = request.folder.unwrap_or_else(|| "INBOX".to_string());
    let folder = imap_folder_name(&requested_folder);
    if let Err(mapped_error) = session.select(&folder) {
        if folder == requested_folder {
            return Err(EmailError(format!(
                "Failed to select folder: {mapped_error:?}"
            )));
        }
        log::warn!("IMAP folder {folder} unavailable, trying {requested_folder}: {mapped_error:?}");
        if let Err(requested_error) = session.select(&requested_folder) {
            let optional = matches!(
                requested_folder.to_ascii_lowercase().as_str(),
                "sent" | "drafts" | "draft" | "trash" | "deleted" | "spam" | "junk" | "archive"
            );
            if !optional {
                return Err(EmailError(format!(
                    "Failed to select folder: {requested_error:?}"
                )));
            }
            log::warn!("Optional mailbox {requested_folder} is absent; showing an empty folder");
            return Ok(Json(ApiResponse {
                success: true,
                data: Some(Vec::new()),
                message: Some("Folder is not available on this mailbox".to_string()),
            }));
        }
    }

    let messages = session
        .search("ALL")
        .map_err(|e| EmailError(format!("Failed to search emails: {e:?}")))?;

    let mut email_list = Vec::new();
    let limit = request.limit.unwrap_or(50);
    let offset = request.offset.unwrap_or(0);

    let mut recent_messages: Vec<_> = messages.iter().copied().collect();
    recent_messages.sort_by(|a, b| b.cmp(a));
    let recent_messages: Vec<_> = recent_messages
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect();

    for seq in recent_messages {
        let fetch_result = session.fetch(seq.to_string(), "RFC822");
        let msgs = fetch_result.map_err(|e| EmailError(format!("Failed to fetch email: {e:?}")))?;

        for msg in msgs.iter() {
            let body = msg
                .body()
                .ok_or_else(|| EmailError("No body found".to_string()))?;
            let parsed = parse_mail(body)
                .map_err(|e| EmailError(format!("Failed to parse email: {e:?}")))?;

            let headers = parsed.get_headers();
            let subject = headers
                .get_first_value("Subject")
                .unwrap_or_else(String::new);
            let from = headers.get_first_value("From").unwrap_or_else(String::new);
            let to = headers.get_first_value("To").unwrap_or_else(String::new);
            let date = headers.get_first_value("Date").unwrap_or_else(String::new);

            let body_text = parsed
                .subparts
                .iter()
                .find(|p| p.ctype.mimetype == "text/plain")
                .map_or_else(
                    || body_or_empty(parsed.get_body()),
                    |bp| body_or_empty(bp.get_body()),
                );
            let body_html = parsed
                .subparts
                .iter()
                .find(|p| p.ctype.mimetype == "text/html")
                .map_or_else(String::new, |bp| body_or_empty(bp.get_body()));

            let preview: String = body_text.lines().take(3).collect::<Vec<_>>().join(" ");
            // Mail bodies are arbitrary text; cut on a char boundary.
            let preview_truncated = botlib::text::truncate_with_suffix(&preview, 150, "...");

            let (from_name, from_email) = parse_from_field(&from);
            let has_attachments = !crate::attachments::collect(&parsed).is_empty();

            email_list.push(EmailResponse {
                id: seq.to_string(),
                from_name,
                from_email,
                to,
                subject,
                preview: preview_truncated,
                body: if body_html.is_empty() {
                    body_text
                } else {
                    body_html
                },
                date: format_email_time(&date),
                time: format_email_time(&date),
                read: false,
                folder: folder.clone(),
                has_attachments,
            });
        }
    }

    if let Err(e) = session.logout() {
        log::warn!("IMAP logout failed: {e}");
    }
    Ok(Json(ApiResponse {
        success: true,
        data: Some(email_list),
        message: None,
    }))
}

#[cfg(not(feature = "mail"))]
pub async fn list_emails(
    State(_state): State<Arc<AppState>>,
    Json(_request): Json<ListEmailsRequest>,
) -> Result<Json<ApiResponse<Vec<EmailResponse>>>, EmailError> {
    Ok(Json(ApiResponse {
        success: false,
        data: Some(Vec::new()),
        message: Some("Mail feature not enabled".to_string()),
    }))
}
