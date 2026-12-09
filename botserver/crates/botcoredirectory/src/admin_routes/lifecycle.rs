//! #3154 — deactivate / reactivate a person in both halves of the stack.
//!
//! Criterion 2 of the issue ("deactivating in GB blocks login immediately")
//! needs two writes, and the issue names the failure mode when only one happens:
//! the directory keeps accepting the password, so "deactivated" is a label and
//! not a state. This handler performs both, audited, in a fixed order:
//!
//! 1. the identity provider deactivates the user (its login is refused);
//! 2. the local `users` row is marked inactive (the suite refuses the token);
//! 3. every suite session of that person is revoked (`login_sessions` too).
//!
//! If step 1 fails nothing local is changed — a partial deactivation is worse
//! than none, because the operator would believe the account is closed.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use botcore::shared::state::AppState;
use std::sync::Arc;

use super::{error_body, gb_user, missing_directory, ApiError};

/// `POST /api/directory/users/:id/deactivate`
pub async fn deactivate_user(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let directory_id = gb_user::validate_directory_id(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, error_body(&e)))?;

    let auth_service = state
        .auth_service
        .as_ref()
        .ok_or_else(missing_directory)?
        .lock()
        .await;
    let directory_result =
        crate::client::lifecycle::deactivate_user(&*auth_service, &directory_id).await;
    drop(auth_service);

    if let Err(refusal) = directory_result {
        crate::audit::record(
            "deactivate_user",
            "admin",
            &directory_id,
            &format!("failed: {refusal}"),
        );
        return Err((StatusCode::BAD_GATEWAY, error_body(&refusal)));
    }

    // The local half. A directory-only account (no `users` row) is reported as
    // such instead of being invented here.
    let (gb_account, sessions_revoked) = match gb_user::resolve_gb_user(&state, &directory_id, None) {
        Ok(Some(row)) => {
            let updated = gb_user::set_gb_active(&state, row.id, false);
            if let Err(error) = &updated {
                log::error!("deactivate_user: local account update failed: {error}");
            }
            let revoked =
                crate::auth_routes::revoke_user_sessions(&directory_id, &row.email, None).await;
            match updated {
                Ok(_) => ("deactivated".to_string(), revoked),
                Err(error) => (format!("failed: {error}"), revoked),
            }
        }
        Ok(None) => ("not_in_gb".to_string(), 0),
        Err(error) => (format!("failed: {error}"), 0),
    };

    crate::audit::record(
        "deactivate_user",
        "admin",
        &directory_id,
        &format!("ok: account={gb_account} sessions_revoked={sessions_revoked}"),
    );

    Ok(Json(serde_json::json!({
        "success": true,
        "user_id": directory_id,
        "directory": "deactivated",
        "gb_account": gb_account,
        "sessions_revoked": sessions_revoked,
    })))
}

/// `POST /api/directory/users/:id/reactivate`
///
/// Reactivation is deliberately narrower than deactivation: it re-enables the
/// identity and the account but never restores a session, so a returning person
/// signs in again.
pub async fn reactivate_user(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let directory_id = gb_user::validate_directory_id(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, error_body(&e)))?;

    let auth_service = state
        .auth_service
        .as_ref()
        .ok_or_else(missing_directory)?
        .lock()
        .await;
    let directory_result =
        crate::client::lifecycle::reactivate_user(&*auth_service, &directory_id).await;
    drop(auth_service);

    if let Err(refusal) = directory_result {
        crate::audit::record(
            "reactivate_user",
            "admin",
            &directory_id,
            &format!("failed: {refusal}"),
        );
        return Err((StatusCode::BAD_GATEWAY, error_body(&refusal)));
    }

    let gb_account = match gb_user::resolve_gb_user(&state, &directory_id, None) {
        Ok(Some(row)) => match gb_user::set_gb_active(&state, row.id, true) {
            Ok(_) => "reactivated".to_string(),
            Err(error) => format!("failed: {error}"),
        },
        Ok(None) => "not_in_gb".to_string(),
        Err(error) => format!("failed: {error}"),
    };

    crate::audit::record(
        "reactivate_user",
        "admin",
        &directory_id,
        &format!("ok: account={gb_account}"),
    );

    Ok(Json(serde_json::json!({
        "success": true,
        "user_id": directory_id,
        "directory": "active",
        "gb_account": gb_account,
    })))
}
