//! Canvas-scoped caller identity (#2735).
//!
//! The host (`botserver/src/canvas/user_middleware.rs`) bridges the verified
//! platform `AuthenticatedUser` extension into this crate's [`CanvasUser`].
//! Handlers take the extractor, so a request that reaches a collaboration
//! route without a verified principal is answered `401` before any canvas row
//! is read or written. No identity is ever taken from a request body or a
//! client-supplied header: that is what made the grantee forgeable.

use axum::extract::FromRequestParts;
use axum::http::{request::Parts, StatusCode};
use axum::response::{IntoResponse, Response};
use uuid::Uuid;

/// A principal the host auth middleware has already verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CanvasUser {
    pub user_id: Uuid,
}

impl CanvasUser {
    /// Builds an identity from a server-verified principal.
    pub fn new(user_id: Uuid) -> Self {
        Self { user_id }
    }

    /// A nil id is the anonymous principal and can never own or edit a canvas.
    pub fn is_verified(&self) -> bool {
        !self.user_id.is_nil()
    }
}

/// Rendered when a canvas request carries no verified identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CanvasUnauthorized;

impl IntoResponse for CanvasUnauthorized {
    fn into_response(self) -> Response {
        (
            StatusCode::UNAUTHORIZED,
            "Authentication required".to_string(),
        )
            .into_response()
    }
}

#[axum::async_trait]
impl<S> FromRequestParts<S> for CanvasUser
where
    S: Send + Sync,
{
    type Rejection = CanvasUnauthorized;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<CanvasUser>()
            .cloned()
            .filter(CanvasUser::is_verified)
            .ok_or(CanvasUnauthorized)
    }
}

#[cfg(test)]
#[path = "auth_tests.rs"]
mod tests;

/// Resolve the active branch's actual default bot for this request. The host
/// callback has no request identity and cannot select a tenant safely.
pub struct CanvasContext {
    pub pool: std::sync::Arc<crate::DbPool>,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
}

impl CanvasContext {
    pub(crate) fn resolve(
        state: &crate::CanvasState,
        headers: &axum::http::HeaderMap,
        user_id: Uuid,
    ) -> Result<Self, StatusCode> {
        use botsecurity_core::{canonical_identity, tenant};
        use diesel::prelude::*;
        use diesel::sql_types::{Nullable, Uuid as SqlUuid};

        let subject = tenant::user_id_from_request(headers).ok_or(StatusCode::UNAUTHORIZED)?;
        if user_id.is_nil() || canonical_identity::canonical_user_id(&subject) != Some(user_id) {
            return Err(StatusCode::FORBIDDEN);
        }
        let org_id = tenant::org_from_request(headers).filter(|id| !id.is_nil())
            .ok_or(StatusCode::FORBIDDEN)?;
        let branch = tenant::branch_from_claims(headers);
        // Opaque sessions can lack a branch. Only an unambiguous active
        // workspace with a single default bot is usable in that case.
        #[derive(QueryableByName)]
        struct Row {
            #[diesel(sql_type = Nullable<SqlUuid>)]
            bot_id: Option<Uuid>,
            #[diesel(sql_type = SqlUuid)]
            branch_id: Uuid,
        }
        let mut conn = state.pool.get().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let rows = diesel::sql_query(
            "SELECT b.id AS bot_id, r.id AS branch_id FROM branches r
             LEFT JOIN bots b ON b.branch_id = r.id AND b.org_id = r.org_id
                AND b.is_default_for_branch AND b.is_active
             WHERE r.org_id = $1 AND r.is_active AND ($2 IS NULL OR r.id = $2)
             LIMIT 2"
        ).bind::<SqlUuid, _>(org_id)
         .bind::<Nullable<SqlUuid>, _>(branch)
         .load::<Row>(&mut conn).map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let [row] = rows.as_slice() else { return Err(StatusCode::FORBIDDEN) };
        let bot_id = row.bot_id.filter(|id| !id.is_nil()).ok_or(StatusCode::FORBIDDEN)?;
        if row.branch_id.is_nil() {
            return Err(StatusCode::FORBIDDEN);
        }
        Ok(Self { pool: state.pool.clone(), org_id, branch_id: row.branch_id, bot_id })
    }
}

#[axum::async_trait]
impl FromRequestParts<std::sync::Arc<crate::CanvasState>> for CanvasContext {
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &std::sync::Arc<crate::CanvasState>,
    ) -> Result<Self, Self::Rejection> {
        let user = parts.extensions.get::<CanvasUser>().ok_or(StatusCode::UNAUTHORIZED)?;
        Self::resolve(state, &parts.headers, user.user_id)
    }
}
