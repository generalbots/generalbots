//! #3154 — Zitadel user lifecycle calls used by the provisioning and
//! offboarding paths.
//!
//! The directory client (`ZitadelClient`) already knew how to create users,
//! reset passwords and manage organization memberships. It had no way to
//! *deactivate*, *reactivate*, *lock*, *delete* or to provision a **machine
//! user** (service account) and rotate its secret — which is exactly what
//! offboarding and integration accounts need.
//!
//! These functions talk to the Zitadel v2 UserService through the shared
//! [`AuthServiceTrait`] transport instead of reaching for a concrete client:
//! every caller (suite handlers, SCIM, bootstrap) already holds a
//! `dyn AuthServiceTrait` behind `AppState::auth_service`, and the transport
//! owns the PAT/OAuth token dance. They return the provider's refusal text when
//! it refuses, so a failed deactivation can never look like success.
//!
//! Endpoints (Zitadel v2 UserService):
//!
//! | operation | call |
//! |-----------|------|
//! | deactivate | `POST /v2/users/{id}/deactivate` |
//! | reactivate | `POST /v2/users/{id}/reactivate` |
//! | lock | `POST /v2/users/{id}/lock` |
//! | unlock | `POST /v2/users/{id}/unlock` |
//! | delete | `DELETE /v2/users/{id}` |
//! | machine user | `POST /management/v1/users/machine` (v2 answers 405) |
//! | add secret | `POST /v2/users/{id}/secret` |
//! | remove secret | `DELETE /v2/users/{id}/secret` |

use botlib::traits::AuthServiceTrait;
use serde_json::{json, Value};

/// Longest id accepted from a caller. Zitadel ids are short numeric strings;
/// the limit only stops a pathological path segment from being formatted into
/// a management URL.
const MAX_ID_LEN: usize = 128;

/// Validates a directory user id before it is interpolated into a management
/// path. Zitadel ids are numeric, but compiled/branded deployments can use
/// letters, `-` and `_`, so those are allowed and nothing else — no `/`, `?`,
/// `#` or `%` can ever reach the URL.
pub fn validate_directory_user_id(raw: &str) -> Result<String, String> {
    let id = raw.trim();
    if id.is_empty() {
        return Err("directory user id is empty".to_string());
    }
    if id.len() > MAX_ID_LEN {
        return Err("directory user id is too long".to_string());
    }
    if !id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err("directory user id has an invalid character".to_string());
    }
    Ok(id.to_string())
}

/// The provider's refusal text, when the reply is an error object.
///
/// The shared transport returns the parsed body and does not expose the HTTP
/// status, so the decision is made from the documented Zitadel error shape:
/// `{"code": <n>, "message": "<text>"}`. A success payload never carries both.
pub fn refusal_text(op: &str, payload: &Value) -> Option<String> {
    let code = payload.get("code").and_then(Value::as_i64)?;
    let message = payload
        .get("message")
        .and_then(Value::as_str)
        .unwrap_or("no message");
    Some(format!("{op} refused by the directory (code {code}): {message}"))
}

/// Runs a `POST` lifecycle call that carries no body of its own.
async fn lifecycle_post(
    auth: &dyn AuthServiceTrait,
    path: &str,
    op: &str,
) -> Result<Value, String> {
    let payload = auth
        .http_post(format!("{}{}", auth.api_url(), path), json!({}))
        .await
        .map_err(|e| format!("{op} request failed: {e}"))?;
    match refusal_text(op, &payload) {
        Some(refusal) => Err(refusal),
        None => Ok(payload),
    }
}

pub async fn deactivate_user(auth: &dyn AuthServiceTrait, user_id: &str) -> Result<(), String> {
    let id = validate_directory_user_id(user_id)?;
    lifecycle_post(auth, &format!("/v2/users/{id}/deactivate"), "deactivate user")
        .await
        .map(|_| ())
}

pub async fn reactivate_user(auth: &dyn AuthServiceTrait, user_id: &str) -> Result<(), String> {
    let id = validate_directory_user_id(user_id)?;
    lifecycle_post(auth, &format!("/v2/users/{id}/reactivate"), "reactivate user")
        .await
        .map(|_| ())
}

pub async fn lock_user(auth: &dyn AuthServiceTrait, user_id: &str) -> Result<(), String> {
    let id = validate_directory_user_id(user_id)?;
    lifecycle_post(auth, &format!("/v2/users/{id}/lock"), "lock user")
        .await
        .map(|_| ())
}

pub async fn unlock_user(auth: &dyn AuthServiceTrait, user_id: &str) -> Result<(), String> {
    let id = validate_directory_user_id(user_id)?;
    lifecycle_post(auth, &format!("/v2/users/{id}/unlock"), "unlock user")
        .await
        .map(|_| ())
}

/// Deletes the directory user. Used only when the caller explicitly chose
/// "delete" over "keep for audit" (see `admin_routes::offboarding`).
pub async fn delete_user(auth: &dyn AuthServiceTrait, user_id: &str) -> Result<(), String> {
    let id = validate_directory_user_id(user_id)?;
    auth.http_delete(format!("{}/v2/users/{id}", auth.api_url()))
        .await
        .map(|_| ())
        .map_err(|e| format!("delete user request failed: {e}"))
}

/// Creates a human user with a working password in one directory call.
///
/// `POST /v2/users/human` without a password leaves the account in
/// `USER_STATE_INITIAL`; a later password set is refused with "User is not yet
/// initialized". The v1 `_import` endpoint accepts the password in the same
/// payload and persists it, which is what the People form needs (criterion 1:
/// "creating a user in GB creates a working Zitadel login").
pub async fn create_human_user(
    auth: &dyn AuthServiceTrait,
    email: &str,
    first_name: &str,
    last_name: &str,
    username: &str,
    password: Option<&str>,
) -> Result<String, String> {
    let username = username.trim();
    if username.is_empty() || email.trim().is_empty() {
        return Err("username and email are required".to_string());
    }
    let mut body = json!({
        "userName": username,
        "profile": {
            "firstName": first_name,
            "lastName": last_name,
            "displayName": format!("{first_name} {last_name}").trim(),
        },
        "email": {
            "email": email.trim(),
            // The form's address is an administrator assertion, not a SCIM
            // unverified claim, so the account starts usable.
            "isEmailVerified": true,
        },
    });
    if let Some(password) = password {
        if let Some(object) = body.as_object_mut() {
            object.insert("password".to_string(), json!(password));
        }
    }
    let payload = auth
        .http_post(
            format!("{}/management/v1/users/human/_import", auth.api_url()),
            body,
        )
        .await
        .map_err(|e| format!("create user request failed: {e}"))?;
    if let Some(refusal) = refusal_text("create user", &payload) {
        return Err(refusal);
    }
    payload
        .get("userId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "create user returned no userId".to_string())
}

/// A machine user (service account) and the secret minted with it.
///
/// The secret is returned exactly once by Zitadel. Callers must never log it —
/// only the credential id may appear in an audit record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineCredential {
    pub user_id: String,
    pub secret: String,
}

/// Creates a machine user with bearer-token credentials.
///
/// The user is created with the legacy Management endpoint: on the bundled
/// Zitadel build `POST /v2/users/machine` answers 405 while
/// `POST /management/v1/users/machine` succeeds. The secret is then minted by
/// the v2 secret endpoint, so the caller still receives both halves.
pub async fn create_machine_user(
    auth: &dyn AuthServiceTrait,
    username: &str,
    name: &str,
    description: &str,
) -> Result<MachineCredential, String> {
    let username = username.trim();
    if username.is_empty() {
        return Err("service account username is empty".to_string());
    }
    let body = json!({
        "userName": username,
        "name": name,
        "description": description,
        "accessTokenType": "ACCESS_TOKEN_TYPE_BEARER",
    });
    let payload = auth
        .http_post(
            format!("{}/management/v1/users/machine", auth.api_url()),
            body,
        )
        .await
        .map_err(|e| format!("create machine user request failed: {e}"))?;
    if let Some(refusal) = refusal_text("create machine user", &payload) {
        return Err(refusal);
    }
    let user_id = payload
        .get("userId")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| "create machine user returned no userId".to_string())?
        .to_string();
    let secret = issue_machine_secret(auth, &user_id).await?;
    Ok(MachineCredential { user_id, secret })
}

/// Adds a **second** secret to an existing machine user.
///
/// This is step one of a zero-downtime rotation: the old secret keeps working
/// until the integration has been switched to the new one, and only then is
/// [`retire_machine_secret`] called. A single "replace" call would leave a
/// window in which every caller is unauthenticated.
pub async fn issue_machine_secret(
    auth: &dyn AuthServiceTrait,
    user_id: &str,
) -> Result<String, String> {
    let id = validate_directory_user_id(user_id)?;
    let payload = auth
        .http_post(format!("{}/v2/users/{id}/secret", auth.api_url()), json!({}))
        .await
        .map_err(|e| format!("add machine secret request failed: {e}"))?;
    if let Some(refusal) = refusal_text("add machine secret", &payload) {
        return Err(refusal);
    }
    payload
        .get("clientSecret")
        .or_else(|| payload.get("secret"))
        .and_then(Value::as_str)
        .filter(|secret| !secret.is_empty())
        .map(str::to_string)
        .ok_or_else(|| "add machine secret returned no secret".to_string())
}

/// Removes the machine user's previous secret — the **second** step of a
/// rotation, run after the integration has cut over.
pub async fn retire_machine_secret(
    auth: &dyn AuthServiceTrait,
    user_id: &str,
) -> Result<(), String> {
    let id = validate_directory_user_id(user_id)?;
    auth.http_delete(format!("{}/v2/users/{id}/secret", auth.api_url()))
        .await
        .map(|_| ())
        .map_err(|e| format!("remove machine secret request failed: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_and_branded_ids_are_accepted() {
        assert_eq!(
            validate_directory_user_id(" 380726576955786242 "),
            Ok("380726576955786242".to_string())
        );
        assert!(validate_directory_user_id("bot-service_a-1").is_ok());
    }

    #[test]
    fn path_metacharacters_are_rejected() {
        for bad in ["../admin", "1/2", "1?x=1", "1#frag", "1%2e", "", "   "] {
            assert!(
                validate_directory_user_id(bad).is_err(),
                "{bad:?} must not reach a management URL"
            );
        }
        let long = "9".repeat(MAX_ID_LEN + 1);
        assert!(validate_directory_user_id(&long).is_err());
    }

    #[test]
    fn an_error_body_is_recognised_as_a_refusal() {
        let refusal = json!({"code": 5, "message": "User not found (UserID = 1)"});
        let text = refusal_text("deactivate user", &refusal).unwrap_or_default();
        assert!(text.contains("code 5"), "got {text}");
        assert!(text.contains("User not found"), "got {text}");
    }

    #[test]
    fn a_success_body_is_not_a_refusal() {
        assert_eq!(refusal_text("deactivate user", &json!({})), None);
        // A bare message without a numeric code is not the documented shape.
        assert_eq!(refusal_text("deactivate user", &json!({"message": "ok"})), None);
    }
}
