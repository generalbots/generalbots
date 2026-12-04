//! Tenant and owner scope for video projects (GHSA-rp5g-2pq5-ghh7).
//!
//! Every video project belongs to one organization and one creator. Before
//! this module the HTTP handlers passed `None` where a scope was expected, so
//! the list query dropped its organization predicate entirely and every
//! project/child-object handler acted on a bare UUID. The caller is now
//! resolved from the verified [`AuthenticatedUser`] request extension and every
//! project query carries both predicates.
//!
//! A project the caller does not own is reported as `404`, never `403`: a
//! `403` would confirm that the UUID exists.
//!
//! A caller without an organization (service accounts and some legacy
//! sessions) is scoped to its own user id, which keeps the value non-null and
//! keeps the caller confined to the projects it created — the same rule
//! `botproject` applies. There is no admin bypass: botvideo never had a
//! platform-admin predicate, so none is introduced here.

use axum::http::StatusCode;
use axum::Json;
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde_json::{json, Value};
use uuid::Uuid;

/// JSON body returned when a request has no verified identity or no access.
pub type ScopeRejection = (StatusCode, Json<Value>);

/// Verified owner of a video project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProjectScope {
    /// Organization the caller's projects are stored under.
    pub organization_id: Uuid,
    /// Creator id the caller's projects must carry.
    pub user_id: Uuid,
}

impl ProjectScope {
    /// Builds the scope from the verified request identity.
    ///
    /// Returns `None` for a principal that must never own data — anonymous,
    /// desktop-local (nil user id) and bot/service identities that do not pass
    /// [`AuthenticatedUser::is_authenticated`].
    pub fn from_user(user: &AuthenticatedUser) -> Option<Self> {
        if !user.is_authenticated() || user.user_id.is_nil() {
            return None;
        }
        Some(Self {
            organization_id: user.organization_id.unwrap_or(user.user_id),
            user_id: user.user_id,
        })
    }

    /// Whether a stored project belongs to this scope.
    ///
    /// Applied as a query predicate and re-checked on the loaded row; neither
    /// half of the predicate may be omitted.
    pub fn owns(&self, organization_id: Option<Uuid>, created_by: Option<Uuid>) -> bool {
        created_by == Some(self.user_id) && organization_id == Some(self.organization_id)
    }
}

/// `401` for a request with no verified identity.
pub fn unauthorized() -> ScopeRejection {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({ "error": "Authentication required" })),
    )
}

/// `404` for a project the caller does not own.
pub fn project_not_found() -> ScopeRejection {
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": "Project not found" })),
    )
}

/// `404` for a child object (clip, layer, track, keyframe, export) that does
/// not exist or whose parent project the caller does not own.
pub fn child_not_found(child: &'static str) -> ScopeRejection {
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "error": format!("{child} not found") })),
    )
}

/// `500` for a query or storage failure on a scoped route.
pub fn internal_error() -> ScopeRejection {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!(crate::safe_error::SafeErrorResponse::internal_error())),
    )
}

/// Resolves the scope or the `401` response to return.
pub fn scope_for(user: &AuthenticatedUser) -> Result<ProjectScope, ScopeRejection> {
    ProjectScope::from_user(user).ok_or_else(unauthorized)
}

/// Authorizes a project the request names directly, before it is read or
/// written. A foreign project and a missing one answer the same `404`.
pub async fn require_project(
    engine: &crate::engine::VideoEngine,
    scope: &ProjectScope,
    project_id: Uuid,
) -> Result<(), ScopeRejection> {
    match engine.load_owned_project(scope, project_id).await {
        Ok(_) => Ok(()),
        Err(diesel::result::Error::NotFound) => Err(project_not_found()),
        Err(error) => {
            log::error!("Failed to load video project {project_id}: {error}");
            Err(internal_error())
        }
    }
}

/// Maps a child-object lookup failure to its response.
///
/// `NotFound` covers both "no such object" and "the parent project belongs to
/// somebody else", so the caller learns nothing about a foreign id.
pub fn child_rejection(error: diesel::result::Error, child: &'static str) -> ScopeRejection {
    match error {
        diesel::result::Error::NotFound => child_not_found(child),
        other => {
            log::error!("Failed to authorize {child} request: {other}");
            internal_error()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(org: Option<Uuid>, id: Uuid) -> AuthenticatedUser {
        let mut user = AuthenticatedUser::new(id, "alice".to_string());
        user.organization_id = org;
        user
    }

    #[test]
    fn anonymous_and_nil_identities_have_no_scope() {
        assert!(ProjectScope::from_user(&AuthenticatedUser::anonymous()).is_none());
        assert!(ProjectScope::from_user(&AuthenticatedUser::desktop_local()).is_none());
    }

    #[test]
    fn the_organization_claim_is_the_scope() {
        let org = Uuid::new_v4();
        let id = Uuid::new_v4();
        let scope = ProjectScope::from_user(&user(Some(org), id));
        assert_eq!(
            scope,
            Some(ProjectScope {
                organization_id: org,
                user_id: id
            })
        );
    }

    #[test]
    fn an_organization_less_caller_is_scoped_to_itself() {
        let id = Uuid::new_v4();
        let scope = ProjectScope::from_user(&user(None, id)).expect("scope");
        assert_eq!(scope.organization_id, id);
        assert_eq!(scope.user_id, id);
    }

    #[test]
    fn ownership_requires_both_organization_and_creator() {
        let org = Uuid::new_v4();
        let other_org = Uuid::new_v4();
        let id = Uuid::new_v4();
        let other = Uuid::new_v4();
        let scope = ProjectScope {
            organization_id: org,
            user_id: id,
        };
        assert!(scope.owns(Some(org), Some(id)));
        assert!(!scope.owns(Some(other_org), Some(id)), "foreign org");
        assert!(!scope.owns(Some(org), Some(other)), "foreign creator");
        assert!(!scope.owns(None, Some(id)), "unowned org stamped row");
        assert!(!scope.owns(Some(org), None), "unowned creator stamped row");
        assert!(!scope.owns(None, None), "legacy unscoped row");
    }
}
