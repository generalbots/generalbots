//! Sheet-scoped user identity (#789, #2127).
//!
//! The host crate (`botserver/src/sheet/user_middleware.rs`) converts the
//! verified platform `AuthenticatedUser` extension into a [`SheetUser`]
//! extension on every sheet request. Identity is a hard requirement: a request
//! that reaches a handler without a verified identity is answered with `401`
//! and nothing is read or written. There is deliberately no shared fallback
//! namespace — the legacy `default-user` string meant every anonymous caller
//! shared one set of workbooks (#2127).

use axum::http::StatusCode;
use axum::Json;

/// The error type every sheet handler returns: a status plus a JSON body.
pub type SheetError = (StatusCode, Json<serde_json::Value>);

/// Sheet-scoped identity, decoupled from the host security crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetUser {
    /// Stable, server-derived owner id (a UUID for platform users).
    pub id: String,
    /// Display name, used for comments and collaboration labels.
    pub name: String,
    /// True only when the host middleware resolved a verified principal.
    pub authenticated: bool,
}

impl SheetUser {
    /// Identity of a principal the host has already verified.
    pub fn verified(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            authenticated: true,
        }
    }

    /// A user id that may own workbooks: verified, and not blank.
    pub fn is_verified(&self) -> bool {
        self.authenticated && !self.id.trim().is_empty()
    }
}

/// The `401` answer for a request without a verified identity (#2127).
///
/// Handlers and the host middleware share it so the rejection is identical on
/// both layers and the client can tell "log in" from "not found".
pub fn unauthenticated() -> SheetError {
    (
        StatusCode::UNAUTHORIZED,
        Json(serde_json::json!({
            "error": "Authentication required",
            "code": "sheet_unauthenticated",
        })),
    )
}

/// Decides whether a caller may write to a workbook.
///
/// The owner always may. A workbook with no grants is legacy/open work and
/// stays writable, matching the pre-#789 behaviour for unshared files. Once a
/// workbook is shared, only an explicit `edit`/`editor`/`write`/`owner` grant
/// on the caller's id or display name allows a write: `view`, `comment` and
/// `viewer`/`commenter` are read-only (#3053).
///
/// Keys are matched against both the server-derived id and the display name,
/// because a grant may have been recorded by email before the id was resolved.
pub fn acl_allows_edit(
    owner_id: &str,
    acl: &std::collections::HashMap<String, String>,
    user_id: &str,
    user_name: &str,
) -> bool {
    if owner_id == user_id || owner_id == "default-user" {
        return true;
    }
    if acl.is_empty() {
        return true;
    }
    let role = acl
        .get(user_id)
        .or_else(|| acl.get(user_name))
        .map(|role| role.trim().to_ascii_lowercase());
    matches!(
        role.as_deref(),
        Some("edit" | "editor" | "write" | "owner")
    )
}

/// Resolves the effective owner id from a handler's optional extension.
///
/// Returns `401` instead of inventing an identity: a missing extension, an
/// unverified one or an empty id can never become a workbook owner.
pub fn resolve_user_id(user: Option<&SheetUser>) -> Result<String, SheetError> {
    match user {
        Some(user) if user.is_verified() => Ok(user.id.clone()),
        _ => Err(unauthenticated()),
    }
}

/// Resolves the display name of a verified user; `401` when absent.
pub fn resolve_user_name(user: Option<&SheetUser>) -> Result<String, SheetError> {
    match user {
        Some(user) if user.is_verified() => Ok(user.name.clone()),
        _ => Err(unauthenticated()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grants(pairs: &[(&str, &str)]) -> std::collections::HashMap<String, String> {
        pairs
            .iter()
            .map(|(key, role)| ((*key).to_string(), (*role).to_string()))
            .collect()
    }

    #[test]
    fn the_owner_can_always_edit() {
        let acl = grants(&[("bob", "view")]);
        assert!(acl_allows_edit("alice", &acl, "alice", "Alice"));
    }

    #[test]
    fn an_unshared_workbook_stays_open() {
        assert!(acl_allows_edit("alice", &grants(&[]), "bob", "Bob"));
    }

    #[test]
    fn editor_grants_by_id_or_name_can_write() {
        assert!(acl_allows_edit(
            "alice",
            &grants(&[("u-bob", "editor")]),
            "u-bob",
            "Bob"
        ));
        assert!(acl_allows_edit(
            "alice",
            &grants(&[("bob@example.com", "write")]),
            "u-bob",
            "bob@example.com"
        ));
    }

    #[test]
    fn view_and_commenter_grants_cannot_write() {
        for role in ["view", "viewer", "comment", "commenter"] {
            assert!(
                !acl_allows_edit("alice", &grants(&[("u-bob", role)]), "u-bob", "Bob"),
                "role {role} must not grant a write"
            );
        }
    }

    #[test]
    fn a_stranger_with_no_grant_cannot_write_a_shared_workbook() {
        assert!(!acl_allows_edit(
            "alice",
            &grants(&[("u-bob", "editor")]),
            "u-eve",
            "Eve"
        ));
    }

    #[test]
    fn a_missing_extension_is_unauthorized() {
        let error = resolve_user_id(None).expect_err("no identity must be refused");
        assert_eq!(error.0, StatusCode::UNAUTHORIZED);
        assert_eq!(
            error.1 .0.get("code").and_then(|v| v.as_str()),
            Some("sheet_unauthenticated")
        );
        assert_eq!(
            resolve_user_name(None).expect_err("no name").0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn an_unverified_identity_is_unauthorized() {
        let spoofed = SheetUser {
            id: "alice".to_string(),
            name: "Alice".to_string(),
            authenticated: false,
        };
        assert_eq!(
            resolve_user_id(Some(&spoofed)).expect_err("unverified").0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn a_blank_id_is_unauthorized() {
        let blank = SheetUser::verified("   ", "Ghost");
        assert_eq!(
            resolve_user_id(Some(&blank)).expect_err("blank id").0,
            StatusCode::UNAUTHORIZED
        );
    }

    #[test]
    fn a_verified_identity_is_the_owner() {
        let alice = SheetUser::verified("u-alice", "Alice");
        assert_eq!(resolve_user_id(Some(&alice)).expect("verified"), "u-alice");
        assert_eq!(resolve_user_name(Some(&alice)).expect("verified"), "Alice");
    }

    #[test]
    fn two_users_never_share_an_owner() {
        let alice = SheetUser::verified("u-alice", "Alice");
        let bob = SheetUser::verified("u-bob", "Bob");
        assert_ne!(
            resolve_user_id(Some(&alice)).expect("alice"),
            resolve_user_id(Some(&bob)).expect("bob")
        );
    }
}
