//! Tenant branch-scope resolution — a re-export of the single shared
//! implementation in `botsecurity_core::scope` (#1347).
//!
//! Nine crates used to carry their own copy of this module; scope is the
//! most security-relevant helper in the tree, so one implementation now
//! guards every tenant boundary and the per-crate modules only re-export
//! it to keep `crate::scope::` call sites working.

pub use botsecurity_core::scope::{
    branch_from_claim, email_from_jwt, email_from_session,
};

/// Branch scope for XRM handlers with provider/customer ownership isolation:
/// a provider-only staff identity never resolves a linked buyer's branch.
pub fn branch_from_jwt(
    headers: &axum::http::HeaderMap,
    conn: &mut diesel::PgConnection,
) -> Option<uuid::Uuid> {
    let branch = botsecurity_core::scope::branch_from_jwt(headers, conn);
    let branch =
        crate::commercial_isolation::restrict_branch_for_provider_staff(conn, headers, branch);
    match branch {
        Some(id) if !id.is_nil()
            && !crate::commercial_scope::authorize_xrm_branch(conn, headers, id) =>
        {
            Some(uuid::Uuid::nil())
        }
        other => other,
    }
}

/// Pool variant of [`branch_from_jwt`] with the same isolation guard.
pub fn branch_from_jwt_pool(
    headers: &axum::http::HeaderMap,
    pool: &diesel::r2d2::Pool<diesel::r2d2::ConnectionManager<diesel::PgConnection>>,
) -> Option<uuid::Uuid> {
    let mut conn = pool.get().ok()?;
    branch_from_jwt(headers, &mut conn)
}
