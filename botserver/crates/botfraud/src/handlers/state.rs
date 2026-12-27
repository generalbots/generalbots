//! Shared HTTP state and tenant resolution for the fraud endpoints.

use crate::engine::FraudEngine;
use axum::http::HeaderMap;
use botsecurity_core::tenant;
use botsecurity_core::verified_jwt::{bearer_token, verify_saas_jwt, VerifiedJwt};
use diesel::PgConnection;
use uuid::Uuid;

pub use botlib::db_pool::DbPool;

use super::error::ApiError;

#[derive(Clone)]
pub struct FraudState {
    pub pool: DbPool,
    pub engine: FraudEngine,
}

impl FraudState {
    pub fn new(pool: DbPool) -> Self {
        let engine = FraudEngine::new(pool.clone());
        Self { pool, engine }
    }
}

/// Authenticated caller of a fraud data endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Caller {
    pub branch: Uuid,
    pub user_id: Option<Uuid>,
    pub read_only: bool,
}

impl Caller {
    pub fn require_write(&self) -> Result<(), ApiError> {
        if self.read_only {
            Err(ApiError::forbidden())
        } else {
            Ok(())
        }
    }
}

fn request_session_token(headers: &HeaderMap) -> Option<String> {
    if let Some(token) = bearer_token(headers) {
        let trimmed = token.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    for value in headers.get_all("cookie") {
        let Ok(raw) = value.to_str() else { continue };
        for part in raw.split(';') {
            let Some((name, value)) = part.trim().split_once('=') else {
                continue;
            };
            if name.trim() == "gb-access-token" && !value.is_empty() {
                return Some(value.trim().to_string());
            }
        }
    }
    None
}

fn caller_roles(headers: &HeaderMap) -> Vec<String> {
    let Some(token) = request_session_token(headers) else {
        return Vec::new();
    };
    match verify_saas_jwt(&token) {
        Ok(claims) if !claims.roles.is_empty() => claims.roles,
        _ => botsecurity_core::lookup_session_cache(&token)
            .map(|entry| entry.roles)
            .unwrap_or_default(),
    }
}

fn read_only_roles(roles: &[String]) -> bool {
    !roles.is_empty()
        && roles.iter().all(|role| {
            matches!(
                role.trim().to_ascii_lowercase().as_str(),
                "viewer" | "read_only" | "readonly" | "guest"
            )
        })
}

/// Resolves the authenticated caller for app data endpoints.
///
/// Signed JWT claims (Bearer header or the HttpOnly SSO cookie) win; opaque
/// `gb_*` suite sessions resolve their branch through the shared tenant
/// helper. Anonymous or unverified callers get 401 instead of silently
/// reading/writing the global nil branch.
pub fn resolve_caller(
    headers: &HeaderMap,
    conn: &mut PgConnection,
) -> Result<Caller, ApiError> {
    let read_only = read_only_roles(&caller_roles(headers));
    let user_id = tenant::user_id_from_request(headers)
        .and_then(|raw| Uuid::parse_str(raw.trim()).ok());
    if tenant::user_id_from_claims(headers).is_some() {
        let branch = tenant::branch_from_claims(headers).unwrap_or_else(Uuid::nil);
        return Ok(Caller {
            branch,
            user_id,
            read_only,
        });
    }
    if tenant::org_from_request(headers).is_some() || tenant::email_from_request(headers).is_some() {
        let branch = tenant::branch_from_request(headers, conn).unwrap_or_else(Uuid::nil);
        return Ok(Caller {
            branch,
            user_id,
            read_only,
        });
    }
    Err(ApiError::unauthorized())
}

/// Tenant of a **verified** token: the workspace branch first, then the owning
/// organization. No payload byte is read until `verify_saas_jwt` has pinned
/// HS256 and checked the signature, expiry and subject, so a forged
/// `branch_id`/`org_id`/`role` claim cannot select another tenant (#2773).
fn branch_from_verified(claims: &VerifiedJwt) -> Option<Uuid> {
    claims.branch_id.or(claims.org_id)
}

/// Verified tenant branch of the request, or `None` for an absent, unsigned,
/// tampered, foreign-key or expired token.
fn verified_branch(headers: &HeaderMap) -> Option<Uuid> {
    let claims = verify_saas_jwt(bearer_token(headers)?).ok()?;
    branch_from_verified(&claims)
}

/// Resolves the caller's tenant branch from the verified JWT claims, never from
/// client-supplied query params (issue #734). Falls back to the global nil
/// branch for anonymous/internal callers so system-wide operations still work.
pub fn resolve_branch(headers: &HeaderMap) -> Uuid {
    verified_branch(headers).unwrap_or(Uuid::nil())
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::HeaderValue;
    use botsecurity_core::verified_jwt::VerifiedJwt;

    const BRANCH: &str = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb";
    const ORG: &str = "cccccccc-cccc-cccc-cccc-cccccccccccc";

    fn verified(branch: Option<&str>, org: Option<&str>) -> VerifiedJwt {
        VerifiedJwt {
            sub: "user-1".to_string(),
            email: None,
            org_id: org.and_then(|value| Uuid::parse_str(value).ok()),
            branch_id: branch.and_then(|value| Uuid::parse_str(value).ok()),
            bot_id: None,
            roles: Vec::new(),
            exp: chrono::Utc::now().timestamp() + 3600,
            jti: None,
        }
    }

    #[test]
    fn verified_branch_wins_over_org() {
        assert_eq!(
            branch_from_verified(&verified(Some(BRANCH), Some(ORG))),
            Some(Uuid::parse_str(BRANCH).expect("uuid"))
        );
    }

    #[test]
    fn org_is_the_fallback_when_no_branch_is_signed() {
        assert_eq!(
            branch_from_verified(&verified(None, Some(ORG))),
            Some(Uuid::parse_str(ORG).expect("uuid"))
        );
        assert_eq!(branch_from_verified(&verified(None, None)), None);
    }

    #[test]
    fn missing_token_uses_the_global_branch() {
        assert_eq!(resolve_branch(&HeaderMap::new()), Uuid::nil());
    }

    #[test]
    fn forged_branch_claim_is_ignored() {
        // `alg:none` payload claiming another tenant's branch/org and the
        // `admin` role. The old base64 decoder trusted it outright (#2773).
        let forged = "eyJhbGciOiJub25lIn0.eyJicmFuY2hfaWQiOiJiYmJiYmJiYi1iYmJiLWJiYmItYmJiYi1iYmJiYmJiYmJiYmIiLCJvcmdfaWQiOiJjY2NjY2NjYy1jY2NjLWNjY2MtY2NjYy1jY2NjY2NjY2NjY2MiLCJyb2xlIjoiYWRtaW4iLCJleHAiOjQxMDI0NDQ4MDAsInN1YiI6IjAwMDAwMDAwLTAwMDAtMDAwMC0wMDAwLTAwMDAwMDAwMDAwMSJ9.";
        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {forged}")).expect("header"),
        );
        assert!(verified_branch(&headers).is_none());
        assert_eq!(resolve_branch(&headers), Uuid::nil());
    }

    #[test]
    fn viewer_only_roles_are_read_only_but_mixed_roles_can_write() {
        assert!(read_only_roles(&["viewer".to_string()]));
        assert!(read_only_roles(&["Read_Only".to_string(), "guest".to_string()]));
        assert!(!read_only_roles(&[]));
        assert!(!read_only_roles(&["user".to_string()]));
        assert!(!read_only_roles(&["admin".to_string(), "viewer".to_string()]));
    }

    #[test]
    fn read_only_callers_are_forbidden_from_writes() {
        let caller = Caller {
            branch: Uuid::new_v4(),
            user_id: None,
            read_only: true,
        };
        assert_eq!(caller.require_write().err().map(|e| e.code), Some("permission_denied"));
        let writer = Caller { read_only: false, ..caller };
        assert!(writer.require_write().is_ok());
    }
}
