//! Caller identity for the handoff console.
//!
//! #3438 — the handlers used to fall back to the nil branch when the request
//! carried no verified tenant claim. That silently showed an empty console to
//! a real signed-in agent, hiding a genuine 401 behind "no data" states. Every
//! route now resolves the tenant explicitly: a verified JWT claim first, then
//! the user→org binding for opaque suite sessions, and only then a 401.

use axum::http::{HeaderMap, StatusCode};
use uuid::Uuid;

use crate::db;

use botsecurity_core::tenant::{branch_from_claims, email_from_claims};

/// The account a handoff request acts for.
#[derive(Debug, Clone)]
pub struct Actor {
    pub branch_id: Uuid,
    /// Verified e-mail claim. The console creates an agent from it when the
    /// workspace has none yet, so there is no separate seat provisioning step.
    pub email: Option<String>,
    /// `sub` claim when it is a UUID (Zitadel ids are not always UUIDs).
    pub user_id: Option<Uuid>,
}

impl Actor {
    /// Display name derived from the address; never used as an identifier.
    pub fn display_name(&self) -> String {
        match self.email.as_deref() {
            Some(email) if !email.is_empty() => email
                .split('@')
                .next()
                .unwrap_or(email)
                .to_string(),
            _ => "Agent".to_string(),
        }
    }
}

/// Resolves the caller or answers 401 with an explicit, actionable message.
pub fn require_actor(headers: &HeaderMap) -> Result<Actor, (StatusCode, String)> {
    let email = email_from_claims(headers);
    let branch = branch_from_claims(headers).or_else(|| {
        let email = email.as_deref()?;
        let pool = db::pool().ok()?;
        let mut conn = pool.get().ok()?;
        botsecurity_core::tenant::branch_from_user_binding(&mut conn, email)
    });

    let Some(branch_id) = branch else {
        return Err((
            StatusCode::UNAUTHORIZED,
            "authentication required: sign in to the workspace to open Handoff".to_string(),
        ));
    };

    let user_id = botsecurity_core::tenant::user_id_from_claims(headers)
        .and_then(|sub| Uuid::parse_str(&sub).ok());

    Ok(Actor {
        branch_id,
        email,
        user_id,
    })
}

/// Canonical administrator role names (matches the shared RBAC resolver).
const ADMIN_ROLE_NAMES: &[&str] = &[
    "admin",
    "administrator",
    "superadmin",
    "super_admin",
    "super-admin",
    "super",
];

/// Roles from verified JWT claims or the opaque suite session cache.
fn request_roles(headers: &HeaderMap) -> Vec<String> {
    let Some(token) = botsecurity_core::scope::credential_token(headers) else {
        return Vec::new();
    };
    if let Ok(claims) = botsecurity_core::verified_jwt::verify_saas_jwt(&token) {
        if !claims.roles.is_empty() {
            return claims.roles;
        }
    }
    botsecurity_core::lookup_session_cache(&token)
        .map(|entry| entry.roles)
        .unwrap_or_default()
}

fn roles_are_admin(roles: &[String]) -> bool {
    roles.iter().any(|role| {
        let candidate = role.trim();
        ADMIN_ROLE_NAMES
            .iter()
            .any(|admin| candidate.eq_ignore_ascii_case(admin))
    })
}

/// Whether the request carries an authenticated administrator role.
pub fn is_admin(headers: &HeaderMap) -> bool {
    roles_are_admin(&request_roles(headers))
}

/// Admin gate for the explicit sample-fixture route.
pub fn require_admin(headers: &HeaderMap) -> Result<(), (StatusCode, String)> {
    if is_admin(headers) {
        Ok(())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            "administrator access is required to load the sample fixture".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::roles_are_admin;

    #[test]
    fn exact_admin_role_names_pass_and_near_misses_fail() {
        assert!(roles_are_admin(&["Admin".to_string()]));
        assert!(roles_are_admin(&["super_admin".to_string()]));
        assert!(!roles_are_admin(&["notadmin".to_string()]));
        assert!(!roles_are_admin(&["user".to_string(), "viewer".to_string()]));
        assert!(!roles_are_admin(&[]));
    }
}
