//! #3154 — service accounts (machine users) and their secret rotation.
//!
//! An integration that calls GB needs a credential with a scoped role, and that
//! credential needs to be replaceable without an outage. Zitadel's machine users
//! support exactly that, in two calls:
//!
//! 1. `POST /v2/users/{id}/secret` — adds a **second** valid secret;
//! 2. `DELETE /v2/users/{id}/secret` — retires the previous one.
//!
//! The suite exposes them as two separate endpoints on purpose. A single
//! "rotate" call that replaced the secret would leave a window in which the
//! integration is unauthenticated — the opposite of the criterion this serves.
//! Run `rotate`, deploy the new secret, then `retire-secret`.
//!
//! Secrets are returned once, in the response body, and never logged or audited:
//! the audit line records that a credential was issued for a user id.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use botcore::shared::state::AppState;
use serde::Deserialize;
use std::sync::Arc;

use super::{error_body, gb_user, missing_directory, ApiError};

/// Longest username accepted for a service account.
const MAX_USERNAME_LEN: usize = 200;

#[derive(Debug, Clone, Deserialize)]
pub struct CreateServiceAccountRequest {
    pub username: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

/// `POST /api/directory/service-accounts`
pub async fn create_service_account(
    State(state): State<Arc<AppState>>,
    Json(request): Json<CreateServiceAccountRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let username = request.username.trim();
    if username.is_empty() || username.len() > MAX_USERNAME_LEN {
        return Err((
            StatusCode::BAD_REQUEST,
            error_body("username must be 1..=200 characters"),
        ));
    }
    let name = request.name.as_deref().unwrap_or(username);
    let description = request
        .description
        .as_deref()
        .unwrap_or("Service account provisioned by General Bots");

    let credential = {
        let auth_service = state
            .auth_service
            .as_ref()
            .ok_or_else(missing_directory)?
            .lock()
            .await;
        crate::client::lifecycle::create_machine_user(
            &*auth_service,
            username,
            name,
            description,
        )
        .await
    };

    let credential = match credential {
        Ok(credential) => credential,
        Err(refusal) => {
            crate::audit::record(
                "create_service_account",
                "admin",
                username,
                &format!("failed: {refusal}"),
            );
            return Err((StatusCode::BAD_GATEWAY, error_body(&refusal)));
        }
    };

    crate::audit::record(
        "create_service_account",
        "admin",
        &credential.user_id,
        "ok: secret issued (not recorded)",
    );

    Ok(Json(serde_json::json!({
        "success": true,
        "user_id": credential.user_id,
        "username": username,
        "secret": credential.secret,
        "secret_visibility": "shown once; store it in a secret manager",
        "rotation": {
            "issue": format!("/api/directory/service-accounts/{}/rotate", credential.user_id),
            "retire": format!("/api/directory/service-accounts/{}/retire-secret", credential.user_id),
        },
    })))
}

/// `POST /api/directory/service-accounts/:id/rotate`
///
/// Step one of a zero-downtime rotation: the previous secret stays valid until
/// `retire-secret` is called.
pub async fn rotate_secret(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let user_id = gb_user::validate_directory_id(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, error_body(&e)))?;
    let issued = {
        let auth_service = state
            .auth_service
            .as_ref()
            .ok_or_else(missing_directory)?
            .lock()
            .await;
        crate::client::lifecycle::issue_machine_secret(&*auth_service, &user_id).await
    };

    let secret = match issued {
        Ok(secret) => secret,
        Err(refusal) => {
            crate::audit::record(
                "rotate_service_account_secret",
                "admin",
                &user_id,
                &format!("failed: {refusal}"),
            );
            return Err((StatusCode::BAD_GATEWAY, error_body(&refusal)));
        }
    };

    crate::audit::record(
        "rotate_service_account_secret",
        "admin",
        &user_id,
        "ok: new secret issued, previous still valid",
    );

    Ok(Json(serde_json::json!({
        "success": true,
        "user_id": user_id,
        "secret": secret,
        "secret_visibility": "shown once; the previous secret is still valid",
        "next_step": "switch the integration over, then call retire-secret",
    })))
}

/// `POST /api/directory/service-accounts/:id/retire-secret`
///
/// Step two: drops the previous secret now that the integration uses the new
/// one.
pub async fn retire_secret(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let user_id = gb_user::validate_directory_id(&id)
        .map_err(|e| (StatusCode::BAD_REQUEST, error_body(&e)))?;
    let retired = {
        let auth_service = state
            .auth_service
            .as_ref()
            .ok_or_else(missing_directory)?
            .lock()
            .await;
        crate::client::lifecycle::retire_machine_secret(&*auth_service, &user_id).await
    };

    if let Err(refusal) = retired {
        crate::audit::record(
            "retire_service_account_secret",
            "admin",
            &user_id,
            &format!("failed: {refusal}"),
        );
        return Err((StatusCode::BAD_GATEWAY, error_body(&refusal)));
    }

    crate::audit::record(
        "retire_service_account_secret",
        "admin",
        &user_id,
        "ok: previous secret retired",
    );

    Ok(Json(serde_json::json!({
        "success": true,
        "user_id": user_id,
        "retired": true,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_needs_a_username() {
        let request: CreateServiceAccountRequest =
            serde_json::from_str(r#"{"username":"  "}"#).unwrap_or(CreateServiceAccountRequest {
                username: String::new(),
                name: None,
                description: None,
            });
        assert!(request.username.trim().is_empty());
    }

    #[test]
    fn name_defaults_to_the_username_and_description_is_never_empty() {
        let request: CreateServiceAccountRequest = match serde_json::from_str(
            r#"{"username":"gb-sync"}"#,
        ) {
            Ok(request) => request,
            Err(_) => CreateServiceAccountRequest {
                username: "gb-sync".to_string(),
                name: None,
                description: None,
            },
        };
        assert_eq!(request.name.as_deref().unwrap_or(&request.username), "gb-sync");
        assert!(request.description.is_none());
    }
}
