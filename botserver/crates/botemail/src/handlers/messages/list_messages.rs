//! `POST /api/email/list` — reads a mailbox over IMAP.
//!
//! Split out of `decrypt_password.rs` so the send path (D1) and the folder
//! reader stay readable and each file stays within the repository size limit.
//!
//! #3206 — a rejected credential used to surface as plain-text HTTP 500 while
//! the Mail list kept rendering the last cached rows. The endpoint now authenticates
//! as the caller's own account, records the failure on `user_email_accounts` and
//! answers a JSON body that names the account, `stale`, `last_sync_at`,
//! `last_error` (raw, for the log) and `reason_code`/`reason` (the renderable
//! summary, #3230), so the UI can show the failure instead of a silent inbox.

use super::*;
#[cfg(feature = "mail")]
use crate::imap_folders::imap_folder_name;

#[cfg(feature = "mail")]
use axum::http::StatusCode;
#[cfg(feature = "mail")]
use axum::response::{IntoResponse, Response};

/// Row read before authenticating: the endpoint the session must open.
#[cfg(feature = "mail")]
#[derive(diesel::QueryableByName)]
struct ListAccountRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    imap_server: String,
    #[diesel(sql_type = diesel::sql_types::Integer)]
    imap_port: i32,
}

/// Why a live read did not reach the mailbox. `detail` stays in the log;
/// the variant selects the HTTP status and the catalogued message.
#[cfg(feature = "mail")]
enum ListFailure {
    NotFound,
    Auth { detail: String },
    Transport { detail: String },
    Folder { detail: String },
}

/// Maps a session error to the list failure variant: only a refused credential
/// is an auth failure, anything else is a transport problem. The raw text is
/// kept for the log; the response carries a short reason (#3230).
#[cfg(feature = "mail")]
fn session_failure(detail: String) -> ListFailure {
    match crate::mail_reason::classify(&detail) {
        crate::mail_reason::MailFailureReason::Auth => ListFailure::Auth { detail },
        _ => ListFailure::Transport { detail },
    }
}

#[cfg(feature = "mail")]
fn read_mailbox(
    conn: &mut diesel::PgConnection,
    account_uuid: Uuid,
    user_id: Uuid,
    folder: &str,
    limit: usize,
    offset: usize,
) -> Result<Vec<EmailResponse>, ListFailure> {
    let account = diesel::sql_query(
        "SELECT imap_server, imap_port FROM user_email_accounts \
         WHERE id = $1 AND user_id = $2 AND is_active = true",
    )
    .bind::<diesel::sql_types::Uuid, _>(account_uuid)
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<ListAccountRow>(conn)
    .optional()
    .map_err(|error| ListFailure::Transport {
        detail: format!("Account query failed: {error}"),
    })?
    .ok_or(ListFailure::NotFound)?;

    let auth = crate::imap_auth::resolve_imap_auth(conn, account_uuid).map_err(session_failure)?;

    let port = u16::try_from(account.imap_port).map_err(|_| ListFailure::Transport {
        detail: format!("IMAP port {} is out of range", account.imap_port),
    })?;
    let mut session =
        crate::imap_auth::open_session(&account.imap_server, port, &auth)
            .map_err(session_failure)?;

    let requested_folder = folder.to_string();
    let folder = imap_folder_name(&requested_folder);
    if let Err(mapped_error) = session.select(&folder) {
        if folder == requested_folder {
            return Err(ListFailure::Folder {
                detail: format!("Failed to select folder: {mapped_error:?}"),
            });
        }
        log::warn!(
            "IMAP folder {folder} unavailable, trying {requested_folder}: {mapped_error:?}"
        );
        if let Err(requested_error) = session.select(&requested_folder) {
            let optional = matches!(
                requested_folder.to_ascii_lowercase().as_str(),
                "sent" | "drafts" | "draft" | "trash" | "deleted" | "spam" | "junk" | "archive"
            );
            if optional {
                log::warn!(
                    "Optional mailbox {requested_folder} is absent; showing an empty folder"
                );
                return Ok(Vec::new());
            }
            return Err(ListFailure::Folder {
                detail: format!("Failed to select folder: {requested_error:?}"),
            });
        }
    }

    let messages = session
        .search("ALL")
        .map_err(|error| ListFailure::Transport {
            detail: format!("Failed to search emails: {error:?}"),
        })?;

    let mut recent_messages: Vec<_> = messages.iter().copied().collect();
    recent_messages.sort_by(|a, b| b.cmp(a));
    let recent_messages: Vec<_> = recent_messages
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect();

    let mut email_list = Vec::new();
    for seq in recent_messages {
        let fetch_result = session.fetch(seq.to_string(), "RFC822");
        let msgs = fetch_result.map_err(|error| ListFailure::Transport {
            detail: format!("Failed to fetch email: {error:?}"),
        })?;

        for msg in msgs.iter() {
            let body = msg.body().ok_or(ListFailure::Transport {
                detail: "No body found".to_string(),
            })?;
            let parsed = parse_mail(body).map_err(|error| ListFailure::Transport {
                detail: format!("Failed to parse email: {error:?}"),
            })?;

            let headers = parsed.get_headers();
            let subject = headers.get_first_value("Subject").unwrap_or_default();
            let from = headers.get_first_value("From").unwrap_or_default();
            let to = headers.get_first_value("To").unwrap_or_default();
            let date = headers.get_first_value("Date").unwrap_or_default();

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
            let preview_truncated = botlib::text::truncate_with_suffix(&preview, 150, "...");

            let (from_name, from_email) = parse_from_field(&from);
            let in_reply_to = headers
                .get_first_value("In-Reply-To")
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty());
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
                in_reply_to,
            });
        }
    }

    if let Err(error) = session.logout() {
        log::warn!("IMAP logout failed: {error}");
    }
    Ok(email_list)
}

/// Records a failed live read on the account so the account list and the
/// message-list banner explain the problem before the next sync pass runs.
#[cfg(feature = "mail")]
async fn record_account_error(
    pool: std::sync::Arc<crate::models::DbPool>,
    account_uuid: Uuid,
    detail: String,
) {
    let detail = detail.chars().take(1000).collect::<String>();
    let recorded = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;
        diesel::sql_query(
            "UPDATE user_email_accounts SET last_error = $1, last_error_at = now() WHERE id = $2",
        )
        .bind::<diesel::sql_types::Text, _>(&detail)
        .bind::<diesel::sql_types::Uuid, _>(account_uuid)
        .execute(&mut conn)
        .map(|_| ())
        .map_err(|e| format!("Failed to record the mail error: {e}"))
    })
    .await;

    match recorded {
        Ok(Ok(())) => {}
        Ok(Err(error)) => log::warn!("Mail error for {account_uuid} not recorded: {error}"),
        Err(error) => log::warn!("Mail error task for {account_uuid} failed: {error}"),
    }
}

#[cfg(feature = "mail")]
pub async fn list_emails(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(request): Json<ListEmailsRequest>,
) -> Response {
    let account_uuid = match Uuid::parse_str(&request.account_id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "success": false,
                    "stale": false,
                    "error_code": "invalid_account",
                    "message": "Invalid account ID",
                })),
            )
                .into_response()
        }
    };

    let user_id = match extract_user_from_session(&headers) {
        Ok(user_id) => user_id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({
                    "success": false,
                    "stale": false,
                    "error_code": "authentication_required",
                    "message": "Authentication required",
                })),
            )
                .into_response()
        }
    };

    let locale = botlib::i18n::locale_from_request(
        headers
            .get(botlib::i18n::LOCALE_HEADER)
            .and_then(|value| value.to_str().ok()),
        headers
            .get("accept-language")
            .and_then(|value| value.to_str().ok()),
    );

    let folder = request.folder.clone().unwrap_or_else(|| "INBOX".to_string());
    let limit = request.limit.unwrap_or(50);
    let offset = request.offset.unwrap_or(0);

    let pool = state.pool.clone();
    let outcome = tokio::task::spawn_blocking(move || {
        let mut conn = pool.get().map_err(|error| ListFailure::Transport {
            detail: format!("DB connection error: {error}"),
        })?;
        read_mailbox(&mut conn, account_uuid, user_id, &folder, limit, offset)
    })
    .await;

    let failure = match outcome {
        Ok(Ok(email_list)) => {
            return Json(ApiResponse {
                success: true,
                data: Some(email_list),
                message: None,
            })
            .into_response()
        }
        Ok(Err(failure)) => failure,
        Err(error) => ListFailure::Transport {
            detail: format!("List task failed: {error}"),
        },
    };

    let (status, code, message, detail) = match failure {
        ListFailure::NotFound => (
            StatusCode::NOT_FOUND,
            "account_not_found",
            "The mail account does not exist or is not yours".to_string(),
            String::new(),
        ),
        ListFailure::Auth { detail } => {
            let message = botlib::i18n::translate(
                &locale,
                "mail-ui-auth-failed",
                &[("server", "the mail server")],
            );
            (StatusCode::BAD_GATEWAY, "mail_auth_failed", message, detail)
        }
        ListFailure::Transport { detail } => (
            StatusCode::BAD_GATEWAY,
            "mail_unreachable",
            "The mail server could not be reached".to_string(),
            detail,
        ),
        ListFailure::Folder { detail } => (
            StatusCode::BAD_GATEWAY,
            "mail_folder_unavailable",
            "The requested folder is not available".to_string(),
            detail,
        ),
    };

    // A missing folder says nothing about the mailbox health, so it must not
    // mark the account as failing (the banner would then blame the credential).
    let (reason_code, reason) =
        crate::mail_reason::response_fields(Some(detail.as_str()), &locale);
    if code != "mail_folder_unavailable" && !detail.is_empty() {
        log::warn!("Mail list failed for account {account_uuid}: {detail}");
        record_account_error(state.pool.clone(), account_uuid, detail).await;
    }

    // Re-read the account health so the response states when the cache was last
    // good; the failure itself is already the `last_error` value.
    let health = account_health(state.pool.clone(), account_uuid, user_id).await;
    (
        status,
        Json(serde_json::json!({
            "success": false,
            "stale": true,
            "error_code": code,
            "account": health.0,
            "last_sync_at": health.1,
            // Raw transport text: the log and the DB keep it, the UI never
            // renders it; `reason_code`/`reason` are the renderable summary.
            "last_error": health.2,
            "reason_code": reason_code,
            "reason": reason,
            "message": message,
        })),
    )
        .into_response()
}

/// `(email, last_sync_at, last_error)` for the failed account, or empty values
/// when the row cannot be read.
#[cfg(feature = "mail")]
async fn account_health(
    pool: std::sync::Arc<crate::models::DbPool>,
    account_uuid: Uuid,
    user_id: Uuid,
) -> (Option<String>, Option<String>, Option<String>) {
    let health = tokio::task::spawn_blocking(move || {
        #[derive(diesel::QueryableByName)]
        struct HealthRow {
            #[diesel(sql_type = diesel::sql_types::Text)]
            email: String,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Timestamptz>)]
            last_sync_at: Option<chrono::DateTime<chrono::Utc>>,
            #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
            last_error: Option<String>,
        }
        let mut conn = pool.get().ok()?;
        diesel::sql_query(
            "SELECT email, last_sync_at, last_error FROM user_email_accounts \
             WHERE id = $1 AND user_id = $2",
        )
        .bind::<diesel::sql_types::Uuid, _>(account_uuid)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<HealthRow>(&mut conn)
        .optional()
        .ok()
        .flatten()
        .map(|row| {
            (
                Some(row.email),
                row.last_sync_at.map(|at| at.to_rfc3339()),
                row.last_error,
            )
        })
    })
    .await;

    match health {
        Ok(Some(value)) => value,
        _ => (None, None, None),
    }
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

#[cfg(all(test, feature = "mail"))]
mod tests {
    use super::{session_failure, ListFailure};

    /// #3206 / #3230 — a rejected credential must be classified as an auth
    /// failure (and therefore recorded on the account) instead of a generic
    /// outage, while a transport error stays a transport error.
    #[test]
    fn a_rejected_credential_is_an_auth_failure() {
        let detail = "IMAP login failed: No(No { information: \"[AUTHENTICATIONFAILED] Authentication failed\" })".to_string();
        assert!(matches!(session_failure(detail), ListFailure::Auth { .. }));

        let oauth = "IMAP XOAUTH2 failed: invalid bearer token".to_string();
        assert!(matches!(session_failure(oauth), ListFailure::Auth { .. }));

        let refused = "IMAP connect failed: connection refused".to_string();
        assert!(matches!(
            session_failure(refused),
            ListFailure::Transport { .. }
        ));

        let folder = "Failed to select folder: No".to_string();
        assert!(matches!(
            session_failure(folder),
            ListFailure::Transport { .. }
        ));
    }
}
