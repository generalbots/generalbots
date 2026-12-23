pub(crate) use anyhow::{anyhow, Result};
pub(crate) use axum::{ body::Body, http::{header, Request, StatusCode}, middleware::Next, response::{IntoResponse, Response}, Json, };
pub(crate) use base64::{engine::general_purpose::URL_SAFE_NO_PAD as BASE64, Engine};
pub(crate) use chrono::{DateTime, Duration, Utc};
pub(crate) use hmac::{Hmac, Mac};
pub(crate) use rand::Rng;
pub(crate) use serde::{Deserialize, Serialize};
pub(crate) use sha2::Sha256;
pub(crate) use std::collections::HashMap;
pub(crate) use std::sync::Arc;
pub(crate) use tokio::sync::RwLock;
pub(crate) use tracing::warn;

const TOKEN_LENGTH: usize = 32;
const DEFAULT_TOKEN_EXPIRY_MINUTES: i64 = 60;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CsrfConfig {
    pub enabled: bool,
    pub token_expiry_minutes: i64,
    pub cookie_name: String,
    pub header_name: String,
    pub form_field_name: String,
    pub cookie_secure: bool,
    pub cookie_same_site: SameSite,
    pub exempt_paths: Vec<String>,
    pub exempt_methods: Vec<String>,
    pub double_submit_cookie: bool,
    /// State-changing requests to these paths are admitted only when their
    /// `Origin` (or `Referer`) matches the request host (#2815). These paths
    /// are typically also in `exempt_paths` because a browser form cannot
    /// carry the double-submit token; this check takes precedence over that
    /// exemption so a foreign site cannot perform a login/signup CSRF.
    /// Bearer-authenticated requests stay exempt.
    #[serde(default)]
    pub origin_check_paths: Vec<String>,
    /// Single-user desktop mode (`no_security=true`): enforce loopback
    /// Origin/Referer checks as the primary CSRF control so cross-site pages
    /// cannot drive the local API, while allowing trusted loopback origins to
    /// proceed without a double-submit token pair the WebView cannot provide.
    #[serde(default)]
    pub no_security_mode: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SameSite {
    Strict,
    Lax,
    None,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CsrfToken {
    pub token: String,
    pub session_id: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
}

impl std::fmt::Debug for CsrfToken {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CsrfToken")
            .field("session_bound", &self.session_id.is_some())
            .field("expires_at", &self.expires_at)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CsrfValidationResult {
    Valid,
    Missing,
    Invalid,
    Expired,
    SessionMismatch,
}

/// Shared cross-replica CSRF store hooks (#4560). The server wires these to
/// the PostgreSQL authority; tests and single-process builds leave them unset.
pub struct SharedCsrfStore {
    pub verify: Box<dyn Fn(&str, &str, i64) -> Result<Option<bool>, String> + Send + Sync>,
    pub issue: Box<dyn Fn(&str, &str, i64, i64) -> Result<(), String> + Send + Sync>,
}

static SHARED_CSRF_STORE: std::sync::OnceLock<SharedCsrfStore> = std::sync::OnceLock::new();

pub fn set_shared_csrf_store(store: SharedCsrfStore) {
    let _ = SHARED_CSRF_STORE.set(store);
}

#[must_use]
pub fn shared_csrf_store() -> Option<&'static SharedCsrfStore> {
    SHARED_CSRF_STORE.get()
}

#[must_use]
pub fn csrf_token_hash(token: &str) -> String {
    use sha2::Digest as _;
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub struct CsrfManager {
    config: CsrfConfig,
    secret: Vec<u8>,
    tokens: Arc<RwLock<HashMap<String, CsrfToken>>>,
}

#[derive(Clone)]
pub struct CsrfLayer {
    manager: Arc<CsrfManager>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_test_manager() -> CsrfManager {
        CsrfManager::from_secret("this-is-a-very-long-secret-key-for-testing-csrf")
            .expect("Failed to create manager")
    }

    #[tokio::test]
    async fn test_generate_and_validate_token() {
        let manager = create_test_manager();

        let token = manager.generate_token().await;
        assert!(!token.token.is_empty());
        assert!(token.is_valid());

        let result = manager.validate_token(&token.token).await;
        assert!(result.is_valid());
    }

    #[tokio::test]
    async fn test_token_with_session() {
        let manager = create_test_manager();
        let session_id = "test-session-123";

        let token = manager.generate_token_with_session(session_id).await;
        assert_eq!(token.session_id, Some(session_id.to_string()));

        let result = manager.validate_token_with_session(&token.token, session_id).await;
        assert!(result.is_valid());

        let result = manager.validate_token_with_session(&token.token, "wrong-session").await;
        assert_eq!(result, CsrfValidationResult::SessionMismatch);
    }

    #[test]
    fn test_session_binding_rejects_missing_empty_or_mismatched_values() {
        let token = CsrfToken::new(10);
        assert_eq!(
            token.validate_for(&token.token, Some("owner")),
            CsrfValidationResult::SessionMismatch
        );
        assert_eq!(
            token.validate_for("different", None),
            CsrfValidationResult::Invalid
        );
        let empty = token.clone().with_session(String::new());
        assert_eq!(
            empty.validate_for(&empty.token, Some("")),
            CsrfValidationResult::SessionMismatch
        );
        let bound = token.with_session("owner".into());
        assert_eq!(
            bound.validate_for(&bound.token, None),
            CsrfValidationResult::SessionMismatch
        );
        assert!(bound.validate_for(&bound.token, Some("owner")).is_valid());
    }

    #[test]
    fn test_invalid_csrf_lifetimes_expire_without_overflow() {
        for minutes in [0, -1, i64::MAX, i64::MIN] {
            let mut manager = create_test_manager();
            manager.config.token_expiry_minutes = minutes;
            assert!(!CsrfToken::new(minutes).is_valid());
            assert!(!manager.verify_signed_token(&manager.generate_signed_token()));
            assert!(manager.build_cookie("sample").contains("Max-Age=0;"));
        }
    }

    #[test]
    fn test_signed_token_requires_current_time_and_complete_fields() {
        let manager = create_test_manager();
        let data = format!("{}.{}", generate_token(), Utc::now().timestamp() + 3600);
        assert!(!manager.verify_signed_token(&format!("{data}.{}", manager.sign_data(&data))));
        let token = manager.generate_signed_token();
        assert!(!manager.verify_signed_token(&format!("{token}.")));
        assert!(!manager.verify_signed_token(&format!("extra.{token}")));
        assert!(manager.verify_signed_token(&token));
    }

    #[test]
    fn test_csrf_token_debug_omits_nonce_and_session() {
        let token = CsrfToken::new(10).with_session("sample-session-id".into());
        let diagnostic = format!("{token:#?}");
        assert!(!diagnostic.contains(&token.token));
        assert!(!diagnostic.contains("sample-session-id"));
        assert!(diagnostic.contains("session_bound"));
    }

    #[test]
    fn test_signed_token() {
        let manager = create_test_manager();

        let signed = manager.generate_signed_token();
        assert!(manager.verify_signed_token(&signed));
        assert!(!manager.verify_signed_token("invalid.token.here"));
    }

    #[test]
    fn test_double_submit_validation() {
        let manager = create_test_manager();

        let token = manager.generate_signed_token();
        let result = manager.validate_double_submit(&token, &token);
        assert!(result.is_valid());

        let result = manager.validate_double_submit(&token, "different-token");
        assert_eq!(result, CsrfValidationResult::Invalid);
    }

    #[tokio::test]
    async fn test_revoke_token() {
        let manager = create_test_manager();

        let token = manager.generate_token().await;
        assert!(manager.validate_token(&token.token).await.is_valid());

        manager.revoke_token(&token.token).await;
        assert_eq!(
            manager.validate_token(&token.token).await,
            CsrfValidationResult::Invalid
        );
    }

    #[test]
    fn test_exempt_paths() {
        let manager = create_test_manager();

        assert!(manager.is_exempt_path("/api/health"));
        assert!(manager.is_exempt_path("/api/version"));
        assert!(!manager.is_exempt_path("/api/users"));
    }

    #[test]
    fn test_exempt_methods() {
        let manager = create_test_manager();

        assert!(manager.is_exempt_method("GET"));
        assert!(manager.is_exempt_method("HEAD"));
        assert!(manager.is_exempt_method("OPTIONS"));
        assert!(!manager.is_exempt_method("POST"));
        assert!(!manager.is_exempt_method("PUT"));
        assert!(!manager.is_exempt_method("DELETE"));
    }

    #[test]
    fn test_extract_csrf_from_cookie() {
        let cookie = "session=abc123; csrf_token=xyz789; other=value";
        let token = extract_csrf_from_cookie(cookie, "csrf_token");
        assert_eq!(token, Some("xyz789".to_string()));

        let token = extract_csrf_from_cookie(cookie, "nonexistent");
        assert_eq!(token, None);
    }

    #[test]
    fn test_extract_csrf_from_form() {
        let body = "username=test&_csrf=abc123&password=secret";
        let token = extract_csrf_from_form(body, "_csrf");
        assert_eq!(token, Some("abc123".to_string()));

        let token = extract_csrf_from_form(body, "nonexistent");
        assert_eq!(token, None);
    }

    #[test]
    fn test_invalid_csrf_cookie_input_cannot_change_attributes() {
        let manager = create_test_manager();
        let cookie = manager.build_cookie("sample; Domain=example.invalid");
        assert!(cookie.starts_with("csrf_token=; Path=/; Max-Age=0"));
        assert!(!cookie.contains("Domain="));
        let config = CsrfConfig {
            cookie_name: "csrf; other".into(),
            ..CsrfConfig::default()
        };
        assert!(CsrfManager::new(config, &[1; 32]).is_err());
    }

    #[test]
    fn test_build_cookie() {
        let manager = create_test_manager();
        let cookie = manager.build_cookie("test-token");

        assert!(cookie.contains("csrf_token=test-token"));
        assert!(cookie.contains("Path=/"));
        assert!(
            !cookie.contains("HttpOnly"),
            "double-submit token must be readable by the page"
        );
        assert!(cookie.contains("SameSite=Strict"));
    }

    #[test]
    fn test_constant_time_compare() {
        assert!(constant_time_compare("abc123", "abc123"));
        assert!(!constant_time_compare("abc123", "abc124"));
        assert!(!constant_time_compare("abc", "abcd"));
        assert!(!constant_time_compare("", "a"));
    }

    #[test]
    fn test_same_site_as_str() {
        assert_eq!(SameSite::Strict.as_str(), "Strict");
        assert_eq!(SameSite::Lax.as_str(), "Lax");
        assert_eq!(SameSite::None.as_str(), "None");
    }

    #[tokio::test]
    async fn test_cleanup_expired() {
        let mut config = CsrfConfig::default();
        config.token_expiry_minutes = 0;
        let manager = CsrfManager::new(config, b"this-is-a-very-long-secret-key-for-testing")
            .expect("Failed to create manager");

        manager.generate_token().await;
        manager.generate_token().await;

        tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;

        let cleaned = manager.cleanup_expired().await;
        assert_eq!(cleaned, 2);
    }

    #[test]
    fn test_csrf_validation_result_messages() {
        assert_eq!(CsrfValidationResult::Valid.error_message(), "Valid");
        assert_eq!(CsrfValidationResult::Missing.error_message(), "CSRF token missing");
        assert_eq!(CsrfValidationResult::Invalid.error_message(), "CSRF token invalid");
        assert_eq!(CsrfValidationResult::Expired.error_message(), "CSRF token expired");
        assert_eq!(
            CsrfValidationResult::SessionMismatch.error_message(),
            "CSRF token session mismatch"
        );
    }
}

mod csrf_config;
mod same_site;
mod with_session;
mod is_valid;
mod from_secret;
mod csrf_middleware;
mod manager;
mod secret;

pub use from_secret::*;
pub use csrf_middleware::*;
pub use secret::*;
