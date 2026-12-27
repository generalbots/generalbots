//! Tenant scope for the Workspace shell and REST API (#3354).

pub use botsecurity_core::scope::{
    branch_from_claim, branch_from_jwt, branch_from_jwt_pool, email_from_jwt, email_from_session,
};

use super::{aiworkspace_pages, aiworkspaces, DbPool, WorkspacesState};
use axum::{
    extract::{FromRequestParts, Path},
    http::{request::Parts, StatusCode},
};
use diesel::prelude::*;
use std::{collections::HashMap, sync::Arc};
use uuid::Uuid;

/// Request-local branch for both the HTML shell and its backing REST API.
/// Never use the first global bot or a caller-provided branch header.
pub struct WorkspaceScope {
    pub(crate) pool: Arc<DbPool>,
    pub(crate) branch_id: Uuid,
    /// Workspace chosen in the shell switcher. Validated against the request
    /// branch before it is stored; an invalid or foreign id falls back to the
    /// branch's first workspace instead of widening access.
    pub(crate) selected_workspace_id: Option<Uuid>,
}

/// Reads one cookie value without adding another dependency.
pub(crate) fn cookie_value(headers: &axum::http::HeaderMap, name: &str) -> Option<String> {
    let raw = headers
        .get(axum::http::header::COOKIE)
        .and_then(|value| value.to_str().ok())?;
    raw.split(';').find_map(|part| {
        let mut pair = part.trim().splitn(2, '=');
        let key = pair.next()?.trim();
        if key != name {
            return None;
        }
        pair.next().map(|value| value.trim().to_string())
    })
}

#[axum::async_trait]
impl FromRequestParts<Arc<WorkspacesState>> for WorkspaceScope {
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<WorkspacesState>,
    ) -> Result<Self, Self::Rejection> {
        let Path(params) = Path::<HashMap<String, String>>::from_request_parts(parts, state)
            .await
            .map_err(|_| StatusCode::BAD_REQUEST)?;
        let token = botsecurity_core::scope::credential_token(&parts.headers)
            .ok_or(StatusCode::UNAUTHORIZED)?;
        let (branch, org, email) = if token.contains('.') {
            let claims = botsecurity_core::verified_jwt::verify_saas_jwt(&token)
                .map_err(|_| StatusCode::UNAUTHORIZED)?;
            (claims.branch_id, claims.org_id, claims.email)
        } else {
            let session =
                botsecurity_core::lookup_session_cache(&token).ok_or(StatusCode::UNAUTHORIZED)?;
            (None, session.organization_id, Some(session.email))
        };
        let mut conn = state
            .pool
            .get()
            .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
        let branch_id = if let Some(id) = branch {
            id
        } else {
            // An imported marketing contact is not a workspace membership.
            let email = email
                .filter(|email| !email.trim().is_empty())
                .ok_or(StatusCode::FORBIDDEN)?;
            botsecurity_core::tenant::branch_from_user_binding(&mut conn, &email)
                .ok_or(StatusCode::FORBIDDEN)?
        };
        if let Some(org_id) = org {
            // A session scoped to one organization may not fall through to
            // another membership held by the same user.
            botschema::bots::table
                .filter(botschema::bots::branch_id.eq(branch_id))
                .filter(botschema::bots::org_id.eq(org_id))
                .select(botschema::bots::id)
                .first::<Uuid>(&mut conn)
                .map_err(|_| StatusCode::FORBIDDEN)?;
        }
        if branch_id.is_nil() {
            return Err(StatusCode::FORBIDDEN);
        }

        // Current-workspace routes select by this branch directly. Explicit
        // resource URLs must pass the same check before any handler runs.
        if let Some(raw) = params.get("workspace_id") {
            let id = Uuid::parse_str(raw).map_err(|_| StatusCode::BAD_REQUEST)?;
            aiworkspaces::table
                .filter(aiworkspaces::id.eq(id))
                .filter(aiworkspaces::branch_id.eq(branch_id))
                .select(aiworkspaces::id)
                .first::<Uuid>(&mut conn)
                .map_err(|_| StatusCode::NOT_FOUND)?;
        }
        if let Some(raw) = params.get("page_id") {
            let id = Uuid::parse_str(raw).map_err(|_| StatusCode::BAD_REQUEST)?;
            aiworkspace_pages::table
                .inner_join(aiworkspaces::table)
                .filter(aiworkspace_pages::id.eq(id))
                .filter(aiworkspaces::branch_id.eq(branch_id))
                .select(aiworkspace_pages::id)
                .first::<Uuid>(&mut conn)
                .map_err(|_| StatusCode::NOT_FOUND)?;
        }

        let selected_workspace_id = cookie_value(&parts.headers, "gb_workspace_id")
            .and_then(|raw| Uuid::parse_str(&raw).ok())
            .filter(|id| {
                aiworkspaces::table
                    .filter(aiworkspaces::id.eq(*id))
                    .filter(aiworkspaces::branch_id.eq(branch_id))
                    .select(aiworkspaces::id)
                    .first::<Uuid>(&mut conn)
                    .is_ok()
            });

        Ok(Self {
            pool: Arc::clone(&state.pool),
            branch_id,
            selected_workspace_id,
        })
    }
}
