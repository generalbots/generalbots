//! `GET /api/email/accounts` — the caller's mailboxes and their sync health.
//!
//! Split out of `accounts.rs` (#3230) so each account file stays small. The
//! response carries the stored `last_error` (full transport text, for the log)
//! next to `reason_code` and `reason`, the only failure text a client renders.

use axum::{extract::State, Json};
use diesel::prelude::*;
use std::sync::Arc;
use uuid::Uuid;

use crate::models::{extract_user_from_session, AppState, EmailError};
use crate::schema::user_email_accounts::dsl::{
    created_at, display_name, email, id, imap_port, imap_server, is_active, is_primary,
    smtp_port, smtp_server, user_email_accounts, user_id,
};
use crate::types::{ApiResponse, EmailAccountResponse};

pub async fn list_email_accounts(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> Result<Json<ApiResponse<Vec<EmailAccountResponse>>>, EmailError> {
    let Ok(current_user_id) = extract_user_from_session(&headers) else {
        return Err(EmailError("Authentication required".to_string()));
    };
    let locale = botlib::i18n::locale_from_request(
        headers
            .get(botlib::i18n::LOCALE_HEADER)
            .and_then(|value| value.to_str().ok()),
        headers
            .get("accept-language")
            .and_then(|value| value.to_str().ok()),
    );

    let pool = state.pool.clone();
    let accounts = tokio::task::spawn_blocking(move || {
        let mut db_conn = pool.get().map_err(|e| format!("DB connection error: {e}"))?;

        let results = user_email_accounts
            .filter(user_id.eq(current_user_id))
            .filter(is_active.eq(true))
            .order((is_primary.desc(), created_at.desc()))
            .select((
                id,
                email,
                display_name,
                imap_server,
                imap_port,
                smtp_server,
                smtp_port,
                is_primary,
                is_active,
                created_at,
                crate::schema::user_email_accounts::auth_mode,
                crate::schema::user_email_accounts::last_sync_at,
                crate::schema::user_email_accounts::last_error,
            ))
            .load::<(
                Uuid,
                String,
                Option<String>,
                String,
                i32,
                String,
                i32,
                bool,
                bool,
                chrono::DateTime<chrono::Utc>,
                String,
                Option<chrono::DateTime<chrono::Utc>>,
                Option<String>,
            )>(&mut db_conn)
            .map_err(|e| format!("Query failed: {e}"))?;

        Ok::<_, String>(results)
    })
    .await
    .map_err(|e| EmailError(format!("Task join error: {e}")))?;
    let accounts = accounts.map_err(EmailError)?;

    let account_list: Vec<EmailAccountResponse> = accounts
        .into_iter()
        .map(|account| {
            let (
                acc_id,
                acc_email,
                acc_display_name,
                acc_imap_server,
                acc_imap_port,
                acc_smtp_server,
                acc_smtp_port,
                acc_is_primary,
                acc_is_active,
                acc_created_at,
                acc_auth_mode,
                acc_last_sync_at,
                acc_last_error,
            ) = account;
            let (reason_code, reason) =
                crate::mail_reason::response_fields(acc_last_error.as_deref(), &locale);
            EmailAccountResponse {
                id: acc_id.to_string(),
                email: acc_email,
                display_name: acc_display_name,
                imap_server: acc_imap_server,
                imap_port: acc_imap_port as u16,
                smtp_server: acc_smtp_server,
                smtp_port: acc_smtp_port as u16,
                is_primary: acc_is_primary,
                is_active: acc_is_active,
                created_at: acc_created_at.to_rfc3339(),
                auth_mode: acc_auth_mode,
                last_sync_at: acc_last_sync_at.map(|at| at.to_rfc3339()),
                last_error: acc_last_error,
                reason_code,
                reason,
            }
        })
        .collect();

    Ok(Json(ApiResponse {
        success: true,
        data: Some(account_list),
        message: None,
    }))
}
