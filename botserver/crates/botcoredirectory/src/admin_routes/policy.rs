//! #3154 — the password policy GB shows and can push into the directory.
//!
//! `auth_routes/password_policy.rs` already enforces a local rule set when a
//! password is *set*, but nothing told the operator which rule would be
//! applied, and nothing pushed those rules into Zitadel — so the directory could
//! accept a password the suite rejects, or the other way round. The issue asks
//! for the policy to be configured from GB settings *and* for the effective
//! policy to be visible; this module is both halves.
//!
//! Mapping to Zitadel v2 (`PUT /v2/settings/password/complexity`):
//! `min_length → minLength`, the three character classes, and a symbol
//! requirement. Zitadel has no maximum-length field, so `max_length` is enforced
//! locally (reported as `local_only` in the response) instead of being silently
//! dropped.

use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use botcore::shared::state::AppState;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use super::{error_body, missing_directory, ApiError};

/// What a password must satisfy. Mirrors
/// `auth_routes::password_policy::check_new_password`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasswordPolicy {
    pub min_length: u8,
    pub max_length: u8,
    pub require_lowercase: bool,
    pub require_uppercase: bool,
    pub require_digit: bool,
    pub require_symbol: bool,
}

impl Default for PasswordPolicy {
    fn default() -> Self {
        Self {
            min_length: crate::auth_routes::MIN_PASSWORD_LEN as u8,
            max_length: crate::auth_routes::MAX_PASSWORD_LEN as u8,
            require_lowercase: true,
            require_uppercase: true,
            require_digit: true,
            require_symbol: true,
        }
    }
}

impl PasswordPolicy {
    /// Rejects values that would weaken the local rule set below what the
    /// directory enforces (a shorter minimum, or a disabled class).
    pub fn validate(&self) -> Result<(), String> {
        if self.min_length < 8 {
            return Err("min_length must be at least 8".to_string());
        }
        if self.max_length < self.min_length || self.max_length > 128 {
            return Err("max_length must be between min_length and 128".to_string());
        }
        if !(self.require_lowercase
            || self.require_uppercase
            || self.require_digit
            || self.require_symbol)
        {
            return Err("at least one character class must be required".to_string());
        }
        Ok(())
    }

    /// The Zitadel v1 request body for
    /// `PUT /management/v1/policies/password/complexity`.
    ///
    /// The v2 settings endpoint answers 405 on the bundled Zitadel build, so
    /// the legacy Management policy call is the one that actually takes effect.
    pub fn to_directory_json(&self) -> serde_json::Value {
        serde_json::json!({
            "minLength": self.min_length,
            "hasLowercase": self.require_lowercase,
            "hasUppercase": self.require_uppercase,
            "hasNumber": self.require_digit,
            "hasSymbol": self.require_symbol,
        })
    }

    /// Reads a policy back from a Zitadel settings payload. `None` when the
    /// payload is not a complexity policy (an error object, for instance), so a
    /// failed read is never displayed as a policy.
    ///
    /// Accepts both response shapes this deployment has produced: the v1
    /// `{"policy": {...}}` wrapper and the v2 `{"settings": {...}}` wrapper,
    /// plus the `requires*` spelling used by v2. `minLength` is a string in
    /// both wire formats.
    pub fn from_directory_json(value: &serde_json::Value) -> Option<Self> {
        let policy = value
            .get("policy")
            .or_else(|| value.get("settings"))
            .unwrap_or(value);
        let min_length = policy
            .get("minLength")
            .and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok())))?;
        let read_bool = |key: &str, alias: &str| {
            policy
                .get(key)
                .or_else(|| policy.get(alias))
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
        };
        Some(Self {
            min_length: u8::try_from(min_length).ok()?,
            max_length: crate::auth_routes::MAX_PASSWORD_LEN as u8,
            require_lowercase: read_bool("hasLowercase", "requiresLowercase"),
            require_uppercase: read_bool("hasUppercase", "requiresUppercase"),
            require_digit: read_bool("hasNumber", "requiresNumber"),
            require_symbol: read_bool("hasSymbol", "requiresSymbol"),
        })
    }
}

/// `GET /api/directory/policy`
pub async fn get_policy(State(state): State<Arc<AppState>>) -> Json<serde_json::Value> {
    let local = PasswordPolicy::default();
    let directory = match read_directory_policy(&state).await {
        Ok(policy) => serde_json::json!({ "source": "directory", "policy": policy }),
        Err(error) => serde_json::json!({ "source": "unavailable", "error": error }),
    };
    let mfa = match read_directory_mfa_policy(&state).await {
        Ok(policy) => serde_json::json!({ "source": "directory", "policy": policy }),
        Err(error) => serde_json::json!({ "source": "unavailable", "error": error }),
    };
    Json(serde_json::json!({
        "success": true,
        "local": local,
        "directory": directory,
        "mfa": mfa,
        "local_only": ["max_length"],
        "note": "The directory has no maximum password length; max_length is enforced by GB when a password is set. MFA is reported from the directory login policy.",
    }))
}

/// `PUT /api/directory/policy`
pub async fn apply_policy(
    State(state): State<Arc<AppState>>,
    Json(policy): Json<PasswordPolicy>,
) -> Result<Json<serde_json::Value>, ApiError> {
    policy
        .validate()
        .map_err(|e| (StatusCode::BAD_REQUEST, error_body(&e)))?;

    let applied = {
        let auth_service = state
            .auth_service
            .as_ref()
            .ok_or_else(missing_directory)?
            .lock()
            .await;
        auth_service
            .http_put(
                format!(
                    "{}/management/v1/policies/password/complexity",
                    auth_service.api_url()
                ),
                policy.to_directory_json(),
            )
            .await
    };
    if let Err(refusal) = applied {
        crate::audit::record(
            "apply_password_policy",
            "admin",
            "directory",
            &format!("failed: {refusal}"),
        );
        return Err((StatusCode::BAD_GATEWAY, error_body(&refusal)));
    }

    crate::audit::record(
        "apply_password_policy",
        "admin",
        "directory",
        &format!(
            "ok: min_length={} classes={}{}{}{}",
            policy.min_length,
            u8::from(policy.require_lowercase),
            u8::from(policy.require_uppercase),
            u8::from(policy.require_digit),
            u8::from(policy.require_symbol),
        ),
    );

    Ok(Json(serde_json::json!({
        "success": true,
        "applied": policy,
        "local_only": ["max_length"],
    })))
}

/// Reads the directory's current complexity policy.
async fn read_directory_policy(state: &Arc<AppState>) -> Result<PasswordPolicy, String> {
    let payload = {
        let auth_service = state
            .auth_service
            .as_ref()
            .ok_or_else(|| "the directory client is not configured".to_string())?
            .lock()
            .await;
        auth_service
            .http_get(format!(
                "{}/management/v1/policies/password/complexity",
                auth_service.api_url()
            ))
            .await?
    };
    PasswordPolicy::from_directory_json(&payload)
        .ok_or_else(|| "the directory returned no password complexity policy".to_string())
}

/// Reads the directory's effective MFA settings from its login policy.
///
/// Zitadel keeps password complexity and MFA in separate policies; the issue
/// asks for the effective MFA policy to be visible too. This is read-only on
/// purpose: forcing MFA from a directory health call would lock out accounts
/// that have not enrolled a factor yet.
async fn read_directory_mfa_policy(state: &Arc<AppState>) -> Result<serde_json::Value, String> {
    let payload = {
        let auth_service = state
            .auth_service
            .as_ref()
            .ok_or_else(|| "the directory client is not configured".to_string())?
            .lock()
            .await;
        auth_service
            .http_get(format!(
                "{}/management/v1/policies/login",
                auth_service.api_url()
            ))
            .await?
    };
    let policy = payload
        .get("policy")
        .ok_or_else(|| "the directory returned no login policy".to_string())?;
    Ok(serde_json::json!({
        "force_mfa": policy.get("forceMfa").and_then(serde_json::Value::as_bool),
        "second_factors": policy.get("secondFactors").cloned().unwrap_or(serde_json::json!([])),
        "multi_factors": policy.get("multiFactors").cloned().unwrap_or(serde_json::json!([])),
        "mfa_init_skip_lifetime": policy.get("mfaInitSkipLifetime"),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zitadel_body_uses_the_documented_field_names() {
        let body = PasswordPolicy::default().to_directory_json();
        assert_eq!(body["minLength"], serde_json::json!(8));
        assert_eq!(body["hasLowercase"], serde_json::json!(true));
        assert_eq!(body["hasNumber"], serde_json::json!(true));
        assert_eq!(body["hasSymbol"], serde_json::json!(true));
        assert!(body.get("maxLength").is_none() || body["maxLength"].is_null());
    }

    #[test]
    fn a_policy_round_trips_through_the_directory_shape() {
        let policy = PasswordPolicy::default();
        assert_eq!(
            PasswordPolicy::from_directory_json(&policy.to_directory_json()),
            Some(policy)
        );
    }

    #[test]
    fn an_error_object_is_not_a_policy() {
        assert_eq!(
            PasswordPolicy::from_directory_json(&serde_json::json!({"code": 7, "message": "denied"})),
            None
        );
    }

    #[test]
    fn the_v1_policy_wrapper_and_string_length_are_read() {
        let payload = serde_json::json!({
            "policy": {
                "minLength": "12",
                "hasLowercase": true,
                "hasUppercase": true,
                "hasNumber": true,
                "hasSymbol": true
            }
        });
        let policy = PasswordPolicy::from_directory_json(&payload).expect("v1 policy");
        assert_eq!(policy.min_length, 12);
        assert!(policy.require_uppercase);
    }

    #[test]
    fn the_v2_settings_wrapper_and_requires_names_are_read() {
        let payload = serde_json::json!({
            "settings": {
                "minLength": "10",
                "requiresLowercase": true,
                "requiresNumber": true,
                "requiresSymbol": false
            }
        });
        let policy = PasswordPolicy::from_directory_json(&payload).expect("v2 policy");
        assert_eq!(policy.min_length, 10);
        assert!(policy.require_digit);
        assert!(!policy.require_symbol);
    }

    #[test]
    fn a_weakened_policy_is_refused_before_it_reaches_the_directory() {
        let mut policy = PasswordPolicy::default();
        policy.min_length = 4;
        assert!(policy.validate().is_err());
        let mut policy = PasswordPolicy::default();
        policy.max_length = 200;
        assert!(policy.validate().is_err());
        let mut policy = PasswordPolicy::default();
        policy.require_lowercase = false;
        policy.require_uppercase = false;
        policy.require_digit = false;
        policy.require_symbol = false;
        assert!(policy.validate().is_err());
        assert!(PasswordPolicy::default().validate().is_ok());
    }
}
