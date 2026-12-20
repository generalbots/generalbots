//! One-shot mailbox sync for the Mail app's retry action (#3206).
//!
//! The banner above a stale list posts here, the account is synced once, and
//! the same list fragment is rendered again: either the banner is gone or it
//! names the failure that remains.

use super::*;
use axum::extract::Query;
use axum::response::IntoResponse;

/// `POST /api/email/accounts/:account_id/sync?folder=inbox`
pub async fn sync_account_now(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(account_id): Path<String>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> axum::response::Response {
    let user_id = match extract_user_from_session(&headers) {
        Ok(user_id) => user_id,
        Err(_) => {
            return axum::response::Html(
                r#"<div class="empty-state"><h3>Authentication required</h3><p>Please sign in to sync a mailbox</p></div>"#
                    .to_string(),
            )
            .into_response();
        }
    };
    let account_uuid = match Uuid::parse_str(&account_id) {
        Ok(uuid) => uuid,
        Err(_) => {
            return axum::response::Html(
                r#"<div class="empty-state"><h3>Invalid account</h3></div>"#.to_string(),
            )
            .into_response()
        }
    };

    // The sync touches the Mail server and the user's mailbox: only the owner
    // may trigger it.
    let pool = state.pool.clone();
    let owned = tokio::task::spawn_blocking(move || -> Result<bool, String> {
        #[derive(diesel::QueryableByName)]
        struct OwnedRow {
            #[diesel(sql_type = diesel::sql_types::Integer)]
            one: i32,
        }
        let mut conn = pool.get().map_err(|error| format!("DB pool error: {error}"))?;
        let found = diesel::sql_query(
            "SELECT 1 AS one FROM user_email_accounts \
             WHERE id = $1 AND user_id = $2 AND is_active = true LIMIT 1",
        )
        .bind::<diesel::sql_types::Uuid, _>(account_uuid)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<OwnedRow>(&mut conn)
        .optional()
        .map_err(|error| format!("Ownership query failed: {error}"))?;
        Ok(found.is_some_and(|row| row.one == 1))
    })
    .await;

    match owned {
        Ok(Ok(true)) => {}
        Ok(Ok(false)) => {
            return axum::response::Html(
                r#"<div class="empty-state"><h3>Mailbox not found</h3><p>The account does not exist or is not yours</p></div>"#
                    .to_string(),
            )
            .into_response()
        }
        Ok(Err(error)) => {
            log::warn!("Mailbox sync ownership check failed: {error}");
            return axum::response::Html(
                r#"<div class="empty-state"><h3>Could not verify the mailbox</h3></div>"#.to_string(),
            )
            .into_response();
        }
        Err(error) => {
            log::warn!("Mailbox sync ownership task failed: {error}");
            return axum::response::Html(
                r#"<div class="empty-state"><h3>Could not verify the mailbox</h3></div>"#.to_string(),
            )
            .into_response();
        }
    }

    if let Err(error) = crate::sync_account_now(&state.pool, account_uuid).await {
        log::warn!("Manual mailbox sync failed for {account_uuid}: {error}");
    }

    let folder = params
        .get("folder")
        .cloned()
        .unwrap_or_else(|| "inbox".to_string());
    crate::handlers::htmx::render_mail_list(&state, user_id, &folder)
        .await
        .into_response()
}
