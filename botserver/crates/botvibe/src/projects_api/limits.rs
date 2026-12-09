//! `projects_api::limits` — the Vibe limit surface the Settings panel edits
//! (#3246).
//!
//! Three numbers used to come from `VIBE_*` variables: how many projects of one
//! kind a branch may keep, how long one run may take, and the price of a model
//! missing from the price table. They are stored in the branch `vibe_policy`
//! record and, for the two run-scoped values, in the project record
//! (`payload.vibe_limits`). See [`crate::policy`] for the resolution order.
//!
//! * `GET  /api/vibe/policy?branch_id=`           — effective branch limits
//! * `PUT  /api/vibe/policy`                      — edit them (org admin)
//! * `GET  /api/vibe/projects/:id/limits`         — effective project limits
//! * `PUT  /api/vibe/projects/:id/limits`         — edit them (developer+)

use super::*;
use crate::policy::{self, VibePolicy, VibePolicyUpdate};
use axum::extract::Query;

#[derive(Debug, Serialize)]
pub struct PolicyResponse {
    pub success: bool,
    pub policy: Option<VibePolicy>,
    pub error: Option<String>,
}

type PolicyResult = (StatusCode, Json<PolicyResponse>);

fn ok(policy: VibePolicy) -> PolicyResult {
    (
        StatusCode::OK,
        Json(PolicyResponse {
            success: true,
            policy: Some(policy),
            error: None,
        }),
    )
}

fn err_response(msg: String) -> PolicyResult {
    log::error!("Vibe limits API error: {msg}");
    (
        StatusCode::OK,
        Json(PolicyResponse {
            success: false,
            policy: None,
            error: Some(msg),
        }),
    )
}

fn forbidden(msg: String) -> PolicyResult {
    log::warn!("Vibe limits API forbidden: {msg}");
    (
        StatusCode::FORBIDDEN,
        Json(PolicyResponse {
            success: false,
            policy: None,
            error: Some(msg),
        }),
    )
}

#[derive(Debug, Default, Deserialize)]
pub struct PolicyQuery {
    /// Branch to read. Absent means the default policy (the nil branch has no
    /// record), which is what a caller that only wants to know the defaults
    /// asks for.
    #[serde(default)]
    pub branch_id: Option<Uuid>,
}

/// `GET /api/vibe/policy` — any signed-in user may read the limits that apply
/// to a branch; only an admin may change them.
pub(crate) async fn get_policy(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<PolicyQuery>,
) -> PolicyResult {
    if user.user_id.is_nil() {
        return forbidden("forbidden: anonymous users cannot read Vibe limits".into());
    }
    let branch_id = query.branch_id.unwrap_or_else(Uuid::nil);
    ok(policy::load(registry.pool(), branch_id))
}

/// `PUT /api/vibe/policy` — org admin edits the branch record.
pub(crate) async fn put_policy(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(user): Extension<AuthenticatedUser>,
    Json(update): Json<VibePolicyUpdate>,
) -> PolicyResult {
    if user.user_id.is_nil() {
        return forbidden("forbidden: anonymous users cannot change Vibe limits".into());
    }
    match rbac.is_org_admin(user.user_id) {
        Ok(true) => {}
        Ok(false) => return forbidden("forbidden: org admin role required".into()),
        Err(e) => return err_response(e),
    }
    let branch_id = match update.branch_id {
        Some(id) if !id.is_nil() => id,
        _ => return err_response("branch_id is required".into()),
    };
    // Overlay the request onto the stored record so a partial update (only the
    // cap, say) keeps the other two values.
    let mut merged = policy::load(registry.pool(), branch_id);
    update.apply_to(&mut merged);
    match policy::save(registry.pool(), branch_id, &merged) {
        Ok(saved) => ok(saved),
        Err(e) => err_response(e),
    }
}

/// `GET /api/vibe/projects/:project_id/limits` — the effective limits for one
/// project (its own record over the branch record over the code default).
pub(crate) async fn get_project_limits(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
) -> PolicyResult {
    if user.user_id.is_nil() {
        return forbidden("forbidden: anonymous users cannot read Vibe limits".into());
    }
    if let Err(e) = rbac.require_role(user.user_id, project_id, ProjectRole::Viewer) {
        return forbidden(e);
    }
    match registry.get(project_id) {
        Ok(Some(project)) => ok(policy::effective_for_project(registry.pool(), &project)),
        Ok(None) => err_response(format!("project {project_id} not found")),
        Err(e) => err_response(e),
    }
}

/// `PUT /api/vibe/projects/:project_id/limits` — developer+ edits the run-scoped
/// limits stored in the project record.
pub(crate) async fn put_project_limits(
    Extension(registry): Extension<ProjectRegistryRef>,
    Extension(rbac): Extension<ProjectRbac>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(project_id): Path<Uuid>,
    Json(update): Json<VibePolicyUpdate>,
) -> PolicyResult {
    if user.user_id.is_nil() {
        return forbidden("forbidden: anonymous users cannot change Vibe limits".into());
    }
    // The panel that shows these limits is the branch-policy panel, which only
    // an org admin may save; an org admin must be able to edit the project
    // record too, even without a `project_members` row of their own (#3246).
    let org_admin = match rbac.is_org_admin(user.user_id) {
        Ok(value) => value,
        Err(e) => return err_response(e),
    };
    if !org_admin {
        if let Err(e) = rbac.require_role(user.user_id, project_id, ProjectRole::Developer) {
            return forbidden(e);
        }
    }
    if update.max_projects_per_kind.is_some() {
        return err_response(
            "max_projects_per_kind is branch-scoped: use PUT /api/vibe/policy".into(),
        );
    }
    match policy::save_project_limits(registry.pool(), project_id, &update) {
        Ok(saved) => ok(saved),
        Err(e) => err_response(e),
    }
}
