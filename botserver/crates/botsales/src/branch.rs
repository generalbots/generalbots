//! Caller-scope resolution shared by every sales handler (#734, #3077).

use axum::http::HeaderMap;
use uuid::Uuid;

pub(crate) type Pool =
    diesel::r2d2::Pool<diesel::r2d2::ConnectionManager<diesel::PgConnection>>;

/// Resolves the caller's tenant branch.
///
/// The server-minted `branch_id` claim wins; a verified token without that
/// claim (older logins, tokens minted before the claim existed) is resolved
/// through the shared XRM scope: JWT email (or suite session email) →
/// `xrm_contacts.branch_id` → user→org→branch binding. Only the nil global
/// branch is the last resort, and every query stays constrained to whatever
/// was resolved, so a tenant can never see another tenant's rows.
pub(crate) fn resolve_branch(headers: &HeaderMap, pool: &Pool) -> Uuid {
    botcore::shared::tenant::branch_from_claims(headers)
        .or_else(|| botsecurity_core::scope::branch_from_jwt_pool(headers, pool))
        .unwrap_or(Uuid::nil())
}
