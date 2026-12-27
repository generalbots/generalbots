//! Verified tenant-scope resolution for the POS REST handlers (#2964).
//!
//! Every POS query filters on `branch_id`. That value must come from a
//! verified, server-minted JWT claim — never from a client-supplied header.
//! The cloud login only embeds a `branch_id` claim when the identity resolves
//! to a real workspace binding, so the global SaaS admin carries either a nil
//! or an absent claim. Refusing those made signed-in admin calls fail; an
//! anonymous caller must never inherit the global scope. A verified token
//! with no workspace branch is scoped to the explicit global tenant (nil),
//! while unverified/anonymous callers are still refused with 401.

use axum::http::{HeaderMap, StatusCode};
use botcore::shared::tenant;
use uuid::Uuid;

const DENIED: &str = "missing tenant claims: sign in again";

/// Resolves the caller's branch from verified claims, or from the session
/// cache for an opaque `gb_*` suite cookie. A verified SaaS JWT with no
/// workspace branch keeps the explicit global tenant (nil); unverified or
/// anonymous callers are still refused with 401.
pub(crate) fn resolve_branch(headers: &HeaderMap) -> Result<Uuid, (StatusCode, String)> {
    // `sub` is mandatory in a verified SaaS JWT. Its presence proves the
    // token passed signature/expiry verification, so a forged or anonymous
    // caller can never reach the global-scope fallback below.
    let verified = tenant::user_id_from_claims(headers).is_some();
    if verified {
        return branch_for_verified_claims(true, tenant::branch_from_claims(headers));
    }
    // #3622 keeps the suite session token in the HttpOnly cookie instead of
    // readable storage, so browser POS calls arrive without an Authorization
    // JWT. Resolve the opaque session the same way other workspace handlers
    // do: require a known organization, then map it to its active branch.
    if tenant::org_from_request(headers).is_none() {
        return branch_for_verified_claims(false, None);
    }
    let pool = crate::db::pool().map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, DENIED.to_string()))?;
    let mut conn = pool.get().map_err(|_| (StatusCode::SERVICE_UNAVAILABLE, DENIED.to_string()))?;
    branch_for_opaque_session(tenant::branch_from_request(headers, &mut conn))
}

/// An opaque session with an organization but no active workspace branch must
/// fail closed instead of inheriting the global nil branch.
fn branch_for_opaque_session(branch: Option<Uuid>) -> Result<Uuid, (StatusCode, String)> {
    branch.ok_or_else(|| {
        (
            StatusCode::FORBIDDEN,
            "no active workspace branch for this session".to_string(),
        )
    })
}

/// Pure decision helper: keeps the accept/reject boundary testable offline
/// without minting a JWT (signature verification is exercised by `verified`).
fn branch_for_verified_claims(
    verified: bool,
    claim: Option<Uuid>,
) -> Result<Uuid, (StatusCode, String)> {
    if !verified {
        return Err((StatusCode::UNAUTHORIZED, DENIED.to_string()));
    }
    Ok(claim.unwrap_or_else(Uuid::nil))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_verified_workspace_claim_is_used_verbatim() {
        let branch = Uuid::new_v4();
        assert_eq!(branch_for_verified_claims(true, Some(branch)), Ok(branch));
    }

    #[test]
    fn a_verified_nil_claim_is_the_global_admin_scope_not_a_401() {
        assert_eq!(
            branch_for_verified_claims(true, Some(Uuid::nil())),
            Ok(Uuid::nil())
        );
    }

    #[test]
    fn a_verified_token_without_a_branch_claim_gets_the_global_scope() {
        assert_eq!(branch_for_verified_claims(true, None), Ok(Uuid::nil()));
    }

    #[test]
    fn an_unverified_caller_is_denied_even_with_a_forged_branch_claim() {
        let forged = Uuid::new_v4();
        let (status, message) = branch_for_verified_claims(false, Some(forged))
            .expect_err("an unverified caller must be denied");
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(message, DENIED);
    }

    #[test]
    fn a_request_without_headers_is_denied() {
        assert_eq!(
            resolve_branch(&HeaderMap::new())
                .err()
                .map(|(status, _)| status),
            Some(StatusCode::UNAUTHORIZED)
        );
    }

    #[test]
    fn an_opaque_session_without_an_active_branch_is_denied() {
        let (status, _) = branch_for_opaque_session(None).expect_err("must fail closed");
        assert_eq!(status, StatusCode::FORBIDDEN);
    }

    #[test]
    fn an_opaque_session_uses_its_resolved_active_branch() {
        let branch = Uuid::new_v4();
        assert_eq!(branch_for_opaque_session(Some(branch)), Ok(branch));
    }

    #[test]
    fn a_non_jwt_header_is_denied() {
        let mut headers = HeaderMap::new();
        if let Ok(value) = "Bearer not-a-jwt".parse() {
            headers.insert("authorization", value);
        }
        assert_eq!(
            resolve_branch(&headers).err().map(|(status, _)| status),
            Some(StatusCode::UNAUTHORIZED)
        );
    }
}
