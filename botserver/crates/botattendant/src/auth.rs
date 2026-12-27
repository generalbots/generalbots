//! Administrator gate for the explicit attendant sample fixture.

use axum::http::{HeaderMap, StatusCode};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Nullable, Text, Uuid as SqlUuid};
use uuid::Uuid;

const ADMIN_ROLE_NAMES: &[&str] = &[
    "admin",
    "administrator",
    "superadmin",
    "super_admin",
    "super-admin",
    "super",
];

#[derive(QueryableByName)]
struct AdminRow {
    #[diesel(sql_type = Bool)]
    is_admin: bool,
}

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

fn database_admin(conn: &mut diesel::PgConnection, headers: &HeaderMap) -> bool {
    let email = botsecurity_core::tenant::email_from_request(headers).unwrap_or_default();
    let user_id = botsecurity_core::tenant::user_id_from_request(headers)
        .and_then(|raw| Uuid::parse_str(&raw).ok());
    let query = "SELECT ( \
        EXISTS (SELECT 1 FROM users WHERE is_admin = TRUE \
                AND (id = $1::uuid OR ($2 <> '' AND lower(email) = lower($2)))) \
        OR EXISTS (SELECT 1 FROM user_organizations uo \
                   JOIN users u ON u.id = uo.user_id \
                   WHERE lower(uo.role) IN ('admin', 'administrator', 'owner', 'super_admin') \
                     AND (u.id = $1::uuid OR ($2 <> '' AND lower(u.email) = lower($2)))) \
    ) AS is_admin";
    diesel::sql_query(query)
        .bind::<Nullable<SqlUuid>, _>(user_id)
        .bind::<Text, _>(email)
        .get_result::<AdminRow>(conn)
        .map(|row| row.is_admin)
        .unwrap_or(false)
}

/// True when verified claims or the workspace membership grant administrator
/// access. The fixture is demo data and is never seeded by a non-admin caller.
pub fn is_admin(conn: &mut diesel::PgConnection, headers: &HeaderMap) -> bool {
    roles_are_admin(&request_roles(headers)) || database_admin(conn, headers)
}

/// Explicit 403 response for non-administrators.
pub fn require_admin(
    conn: &mut diesel::PgConnection,
    headers: &HeaderMap,
) -> Result<(), (StatusCode, String)> {
    if is_admin(conn, headers) {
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
