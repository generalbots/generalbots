//! `POST /api/approvals/fixture` — admin-gated deterministic sample fixture
//! for the caller's tenant/branch (#4723).

use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Uuid as SqlUuid};
use std::sync::Arc;

use super::api::{approvals, principal, ApiResult};
use super::errors::{api_error, internal_error};
use super::fixtures::{SAMPLE_BRANCH_ID, SAMPLE_TENANT_ID};
use super::store::ApprovalStore;
use super::types::CallerPrincipal;
use crate::ConsentService;

const ADMIN_ROLE_NAMES: &[&str] = &[
    "admin",
    "administrator",
    "superadmin",
    "super_admin",
    "super-admin",
    "super",
];

fn roles_are_admin(roles: &[String]) -> bool {
    roles.iter().any(|role| {
        let candidate = role.trim();
        ADMIN_ROLE_NAMES
            .iter()
            .any(|admin| candidate.eq_ignore_ascii_case(admin))
    })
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

fn workspace_admin(service: &Arc<ConsentService>, caller: &CallerPrincipal) -> ApiResult<bool> {
    #[derive(QueryableByName)]
    struct AdminRow {
        #[diesel(sql_type = Bool)]
        is_admin: bool,
    }
    let mut conn = service
        .pool
        .get()
        .map_err(|error| internal_error(error, "botconsent::approvals::fixture_pool"))?;
    let found = diesel::sql_query(
        "SELECT COALESCE(u.is_admin, false) OR EXISTS ( \
             SELECT 1 FROM user_organizations uo \
             WHERE uo.user_id = u.id \
               AND LOWER(COALESCE(uo.role, '')) IN \
                   ('admin', 'administrator', 'owner', 'super_admin') \
         ) AS is_admin \
         FROM users u WHERE u.id = $1 LIMIT 1",
    )
    .bind::<SqlUuid, _>(caller.user_id)
    .get_result::<AdminRow>(&mut conn)
    .optional()
    .map_err(|error| internal_error(error, "botconsent::approvals::fixture_admin"))?
    .map(|row| row.is_admin)
    .unwrap_or(false);
    Ok(found)
}

fn caller_is_admin(
    service: &Arc<ConsentService>,
    headers: &HeaderMap,
    caller: &CallerPrincipal,
) -> ApiResult<bool> {
    if roles_are_admin(&request_roles(headers)) {
        return Ok(true);
    }
    workspace_admin(service, caller)
}

/// Seeds the deterministic sample fixture into the sample branch automatically
/// when the signed-in caller belongs to the dedicated sample tenant. Other
/// workspaces are untouched until an administrator calls the fixture route.
pub(super) fn ensure_sample_fixture(store: &ApprovalStore, caller: &CallerPrincipal) {
    let sample_tenant = SAMPLE_TENANT_ID.to_string();
    let sample_branch = SAMPLE_BRANCH_ID.to_string();
    if caller.tenant != sample_tenant && caller.branch != sample_branch {
        return;
    }
    if let Err(error) = store.seed_fixture(&caller.tenant, &sample_branch) {
        tracing::warn!("botconsent: approvals sample fixture skipped: {error}");
    }
}

/// `POST /api/approvals/fixture` — seeds the fixture into the caller's
/// tenant/branch; reruns insert nothing.
pub async fn seed_fixture(
    State(service): State<Arc<ConsentService>>,
    headers: HeaderMap,
) -> ApiResult<Json<serde_json::Value>> {
    let caller = principal(&service, &headers)?;
    if !caller_is_admin(&service, &headers, &caller)? {
        return Err(api_error(
            StatusCode::FORBIDDEN,
            "forbidden",
            "administrator access is required to load the sample fixture",
        ));
    }
    let branch = if caller.branch.trim().is_empty() {
        caller.tenant.clone()
    } else {
        caller.branch.clone()
    };
    let report = approvals(&service)
        .seed_fixture(&caller.tenant, &branch)
        .map_err(|error| internal_error(error, "botconsent::approvals::fixture"))?;
    Ok(Json(serde_json::json!({
        "fixture": report.fixture,
        "tenant": report.tenant,
        "branch_id": report.branch_id,
        "inserted": report.inserted,
        "skipped": report.skipped,
        "record_ids": report.record_ids,
    })))
}

#[cfg(test)]
mod tests {
    use super::roles_are_admin;

    #[test]
    fn admin_roles_match_exactly() {
        assert!(roles_are_admin(&["Admin".to_string()]));
        assert!(roles_are_admin(&["super_admin".to_string()]));
        assert!(!roles_are_admin(&["notadmin".to_string()]));
        assert!(!roles_are_admin(&[]));
    }
}
