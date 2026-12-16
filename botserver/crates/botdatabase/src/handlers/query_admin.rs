//! Server-side administrator gate for the generic SQL runner (#3171).
//!
//! `authorize_bot_access` enforces tenant scoping only — never a role — so any
//! authenticated tenant user used to reach `/api/database/query`, which runs
//! SQL with the platform database credentials. The endpoint must require an
//! administrator (#1536). Identity comes from the verified JWT, the same source
//! the rest of the API uses: a signed role claim decides on its own, and a
//! token without roles (cloud login, #736) falls back to the RBAC group tables.

use super::*;
use botsecurity_auth::rbac_middleware::is_admin_group_name;
use botsecurity_core::verified_jwt::{bearer_token, verify_saas_jwt, VerifiedJwt};

/// The administrator role name the rest of the API uses.
const ADMIN_ROLE: &str = "admin";

/// Refuses the request unless the verified caller is an administrator.
///
/// The single-user desktop install (`no_security = true`) has no login session
/// and therefore no token: its local owner is the only principal, the same rule
/// the RBAC middleware applies (`AccessDecisionResult::allow("no_security
/// product: single-user install")`). Every other deployment needs a verified
/// administrator token.
pub(super) fn require_database_admin(
    headers: &HeaderMap,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if single_user_install() {
        return Ok(());
    }
    let token = bearer_token(headers)
        .ok_or_else(|| unauthorized("A signed-in administrator session is required to run SQL"))?;
    let claims = verify_saas_jwt(token).map_err(|reason| {
        log::debug!("database runner token refused: {reason}");
        unauthorized("A verified administrator session is required to run SQL")
    })?;

    if claims_are_admin(&claims) {
        return Ok(());
    }
    Err(forbidden("The administrator role is required to run SQL"))
}

/// Whether this process serves the single-user desktop profile. Always `false`
/// for server deployments, so a missing token never becomes an admin there.
fn single_user_install() -> bool {
    botcore::product::PRODUCT_CONFIG
        .read()
        .map(|product| product.no_security)
        .unwrap_or(false)
}

/// Whether the verified claims grant the administrator role.
///
/// A token that carries role claims decides on its own — those claims were
/// signed by the server, so a token saying `user` is never upgraded by a
/// database lookup.
fn claims_are_admin(claims: &VerifiedJwt) -> bool {
    if !claims.roles.is_empty() {
        return claims.roles.iter().any(|role| role == ADMIN_ROLE);
    }
    rbac_says_admin(claims)
}

/// Resolves the role from the RBAC tables for a token without role claims.
///
/// The user row is matched by the stable UUID first and by email second,
/// because cloud `sub` claims are numeric Zitadel ids and older rows were
/// created under a different id derivation (same rule as `resolve_user_role`).
/// A database failure answers "not admin" — the gate fails closed.
fn rbac_says_admin(claims: &VerifiedJwt) -> bool {
    let pool = match db::pool() {
        Ok(pool) => pool,
        Err((_, message)) => {
            log::warn!("database runner role check: main pool unavailable: {message}");
            return false;
        }
    };
    let mut conn = match pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("database runner role check: connection unavailable: {error}");
            return false;
        }
    };

    #[derive(diesel::QueryableByName)]
    struct GroupName {
        #[diesel(sql_type = diesel::sql_types::Text)]
        name: String,
    }

    let groups: Vec<GroupName> = match diesel::sql_query(
        "SELECT g.name FROM rbac_groups g \
         JOIN rbac_user_groups ug ON ug.group_id = g.id \
         WHERE g.is_active = true \
           AND (ug.user_id = $1 \
                OR ug.user_id = (SELECT u.id FROM users u \
                                 WHERE lower(u.email) = lower($2) AND u.is_active = true \
                                 LIMIT 1))",
    )
    .bind::<diesel::sql_types::Uuid, _>(stable_user_uuid(&claims.sub))
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(claims.email.as_deref())
    .load(&mut conn)
    {
        Ok(rows) => rows,
        Err(error) => {
            log::warn!("database runner role check query failed: {error}");
            return false;
        }
    };

    groups.iter().any(|group| is_admin_group_name(&group.name))
}

/// Maps a verified `sub` to the stable user UUID the RBAC tables use.
fn stable_user_uuid(sub: &str) -> uuid::Uuid {
    let sub = sub.trim();
    match uuid::Uuid::parse_str(sub) {
        Ok(id) => id,
        Err(_) => uuid::Uuid::new_v5(
            &uuid::Uuid::NAMESPACE_DNS,
            format!("zitadel:{sub}").as_bytes(),
        ),
    }
}

fn unauthorized(message: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::UNAUTHORIZED,
        Json(serde_json::json!({ "error": message })),
    )
}

fn forbidden(message: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({ "error": message })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use botsecurity_core::verified_jwt::VerifiedJwt;

    fn claims(roles: &[&str]) -> VerifiedJwt {
        VerifiedJwt {
            sub: "380726576955786242".to_string(),
            email: Some("owner@example.com".to_string()),
            org_id: None,
            branch_id: None,
            bot_id: None,
            roles: roles.iter().map(|role| role.to_string()).collect(),
            exp: 0,
            jti: None,
        }
    }

    #[test]
    fn signed_roles_decide_without_a_database_lookup() {
        assert!(claims_are_admin(&claims(&["admin"])));
        assert!(claims_are_admin(&claims(&["user", "admin"])));
        assert!(!claims_are_admin(&claims(&["user"])));
        // Exact match only: a near miss is never an administrator (#2633).
        assert!(!claims_are_admin(&claims(&["notadmin"])));
        assert!(!claims_are_admin(&claims(&["administrator"])));
    }

    #[test]
    fn stable_user_uuid_maps_zitadel_subjects() {
        let raw = "11111111-1111-1111-1111-111111111111";
        assert_eq!(Some(stable_user_uuid(raw)), uuid::Uuid::parse_str(raw).ok());

        let numeric = "380726576955786242";
        assert_eq!(
            stable_user_uuid(numeric),
            uuid::Uuid::new_v5(
                &uuid::Uuid::NAMESPACE_DNS,
                b"zitadel:380726576955786242"
            )
        );
        // Surrounding whitespace from a claim must not change the identity.
        assert_eq!(stable_user_uuid(" 1234 "), stable_user_uuid("1234"));
    }
}
