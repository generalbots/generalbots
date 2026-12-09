//! Tests for the principal the middleware installs when no credential verifies.
//!
//! Moved out of `middleware.rs` so that file stays under the 450-line limit;
//! the assertions are unchanged.

use super::{fallback_user, redact_auth_header};
use crate::auth_api::{config::AuthConfig, types::Role};

#[test]
fn fallback_user_is_anonymous_unless_auth_is_optional() {
    let authenticated = AuthConfig {
        require_auth: true,
        ..Default::default()
    };
    assert_eq!(fallback_user(&authenticated).username, "anonymous");

    // Only the single-user desktop profile turns `require_auth` off.
    let desktop = AuthConfig {
        require_auth: false,
        ..Default::default()
    };
    assert_eq!(fallback_user(&desktop).username, "local");
    assert!(fallback_user(&desktop).has_role(&Role::User));
}

#[test]
fn redacted_auth_header_never_contains_the_token() {
    // Uppercase letters in the token cannot collide with the lowercase hex
    // fingerprint, so the substring assertions are deterministic.
    let token = "SuperSecretTokenVALUE9876";
    let raw = format!("Bearer {token}");
    let redacted = redact_auth_header(Some(&raw));
    assert!(!redacted.contains(&raw), "raw header leaked: {redacted}");
    assert!(!redacted.contains(token), "token leaked: {redacted}");
    assert!(
        !redacted.contains("SuperSecret"),
        "token prefix leaked: {redacted}"
    );
    assert!(!redacted.contains("Bearer"), "scheme leaked: {redacted}");

    let bare = redact_auth_header(Some("BareSecretTokenVALUE1234"));
    assert!(!bare.contains("BareSecret"), "bare token leaked: {bare}");
    assert_eq!(redact_auth_header(None), "<absent>");
}
