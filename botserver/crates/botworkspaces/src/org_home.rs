//! Organization Home seeding and admin-safe context/seed handlers (#4542).
//!
//! The seeded page is a normal editable Workspace page: no new app, no direct
//! database mutation path for operators, and every write goes through the
//! regular workspace permission check (owner/admin only).

use super::*;
use crate::seed::{welcome_blocks, welcome_properties};
use axum::extract::Extension;
use axum::response::{IntoResponse, Response};
use botsecurity_auth::auth_api::{AuthenticatedUser, Role};
use diesel::prelude::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OrgHomeSeedOutcome {
    pub page_id: Uuid,
    pub created: bool,
}

/// Normalizes an admin-provided default landing. Empty clears the override;
/// "home"/"organization home" map to the Organization Home workspace app.
pub(crate) fn normalize_landing_value(raw: &str) -> Option<String> {
    let value = raw.trim().to_ascii_lowercase();
    if value.is_empty() {
        return None;
    }
    if matches!(value.as_str(), "organization_home" | "organization home" | "home") {
        return Some("organization_home".to_string());
    }
    if value.len() > 64
        || !value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
    {
        return None;
    }
    Some(value)
}

/// Maps a configured landing to the suite app id opened by the shell.
pub(crate) fn landing_app_id(value: Option<&str>) -> String {
    match value.map(str::trim).unwrap_or("") {
        "" | "organization_home" | "home" => "workspace".to_string(),
        other => other.to_ascii_lowercase(),
    }
}

fn setting_landing(settings: &serde_json::Value, key: &str) -> Option<String> {
    settings
        .get(key)
        .and_then(serde_json::Value::as_str)
        .and_then(normalize_landing_value)
}

fn settings_json_object(settings: &serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
    settings.as_object().cloned().unwrap_or_default()
}

#[derive(Debug, Deserialize)]
pub(crate) struct UpdateLandingRequest {
    #[serde(default)]
    pub default_landing: Option<String>,
    #[serde(default)]
    pub default_landing_admin: Option<String>,
}

pub(crate) fn find_org_home_page(
    conn: &mut PgConnection,
    workspace_id: Uuid,
) -> Result<Option<DbWorkspacePage>, WorkspacesError> {
    let pages: Vec<DbWorkspacePage> = aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .filter(aiworkspace_pages::is_template.eq(false))
        .order((
            aiworkspace_pages::position.asc(),
            aiworkspace_pages::created_at.asc(),
        ))
        .load(conn)
        .map_err(|error| WorkspacesError::DbError(error.to_string()))?;
    Ok(pages.into_iter().find(|page| {
        page.properties
            .get("org_home")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
            || page.title == "Organization Home"
            || (page.title == "Home"
                && page
                    .properties
                    .get("welcome")
                    .and_then(serde_json::Value::as_bool)
                    == Some(true))
    }))
}

/// Creates the Organization Home page once per workspace, or returns the
/// existing one (upgrading only its `org_home` property, never its blocks).
pub(crate) fn seed_organization_home(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> Result<OrgHomeSeedOutcome, WorkspacesError> {
    conn.transaction::<OrgHomeSeedOutcome, WorkspacesError, _>(|conn| {
        seed_organization_home_in_tx(conn, workspace_id, actor)
    })
}

/// Transaction-less core used when the caller already owns the transaction
/// (workspace creation and default workspace bootstrap).
pub(crate) fn seed_organization_home_in_tx(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> Result<OrgHomeSeedOutcome, WorkspacesError> {
    if let Some(mut existing) = find_org_home_page(conn, workspace_id)? {
        if existing
            .properties
            .get("org_home")
            .and_then(serde_json::Value::as_bool)
            != Some(true)
        {
            let mut properties = if existing.properties.is_object() {
                existing.properties.clone()
            } else {
                serde_json::json!({})
            };
            if let Some(object) = properties.as_object_mut() {
                object.insert("org_home".to_string(), serde_json::Value::Bool(true));
                object.insert("welcome".to_string(), serde_json::Value::Bool(true));
            }
            existing.properties = properties;
            diesel::update(
                aiworkspace_pages::table
                    .filter(aiworkspace_pages::id.eq(existing.id))
                    .filter(aiworkspace_pages::workspace_id.eq(workspace_id)),
            )
            .set(aiworkspace_pages::properties.eq(existing.properties.clone()))
            .execute(conn)
            .map_err(|error| WorkspacesError::DbError(error.to_string()))?;
        }
        return Ok(OrgHomeSeedOutcome {
            page_id: existing.id,
            created: false,
        });
    }

    // Keep the new home first without renumbering nested child pages.
    diesel::update(
        aiworkspace_pages::table
            .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
            .filter(aiworkspace_pages::parent_id.is_null())
            .filter(aiworkspace_pages::is_template.eq(false)),
    )
    .set(aiworkspace_pages::position.eq(aiworkspace_pages::position + 1))
    .execute(conn)
    .map_err(|error| WorkspacesError::DbError(error.to_string()))?;

    let now = Utc::now();
    let page = DbWorkspacePage {
        id: Uuid::new_v4(),
        workspace_id,
        parent_id: None,
        title: "Organization Home".to_string(),
        icon_type: Some("emoji".to_string()),
        icon_value: Some("🏠".to_string()),
        cover_image: None,
        content: welcome_blocks(),
        properties: welcome_properties(),
        is_template: false,
        template_id: None,
        is_public: false,
        public_edit: false,
        position: 0,
        created_by: actor,
        last_edited_by: Some(actor),
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(aiworkspace_pages::table)
        .values(&page)
        .execute(conn)
        .map_err(|error| WorkspacesError::DbError(error.to_string()))?;
    let _ = record_page_version(conn, &page, actor, Some("Seeded Organization Home"));
    Ok(OrgHomeSeedOutcome {
        page_id: page.id,
        created: true,
    })
}

async fn seed_org_home_response(
    state: WorkspaceScope,
    user: AuthenticatedUser,
    workspace_id: Uuid,
) -> Response {
    if user.roles.contains(&Role::Anonymous) {
        return WorkspacesError::PermissionDenied.into_response();
    }
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("org home seed database unavailable: {error}");
            return WorkspacesError::DbError(error.to_string()).into_response();
        }
    };
    let workspace: DbWorkspace = match aiworkspaces::table
        .filter(aiworkspaces::id.eq(workspace_id))
        .filter(aiworkspaces::branch_id.eq(state.branch_id))
        .first(&mut conn)
    {
        Ok(workspace) => workspace,
        Err(_) => return WorkspacesError::WorkspaceNotFound.into_response(),
    };
    let actor = actor_id(&user);
    if let Err(error) = require_workspace_permission(
        &mut conn,
        &workspace,
        actor,
        PagePermissionType::Share,
    ) {
        return error.into_response();
    }
    match seed_organization_home(&mut conn, workspace_id, actor) {
        Ok(outcome) => {
            let status = if outcome.created {
                StatusCode::CREATED
            } else {
                StatusCode::OK
            };
            (
                status,
                Json(serde_json::json!({
                    "ok": true,
                    "created": outcome.created,
                    "page_id": outcome.page_id,
                    "workspace_id": workspace_id,
                })),
            )
                .into_response()
        }
        Err(error) => error.into_response(),
    }
}

/// `POST /api/workspaces/:workspace_id/org-home` — admin-safe seed for an
/// existing workspace (owner/admin workspace role only).
pub(crate) async fn workspace_org_home_seed(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path(workspace_id): Path<Uuid>,
) -> Response {
    seed_org_home_response(state, user, workspace_id).await
}

/// `POST /api/ui/workspaces/current/org-home` — same path for the active
/// workspace chosen in the shell.
pub(crate) async fn workspace_current_org_home_seed(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
) -> Response {
    let Some(workspace_id) = resolve_current_workspace_id(&state) else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    seed_org_home_response(state, user, workspace_id).await
}

async fn update_landing_response(
    state: WorkspaceScope,
    user: AuthenticatedUser,
    workspace_id: Uuid,
    req: UpdateLandingRequest,
) -> Response {
    if user.roles.contains(&Role::Anonymous) {
        return WorkspacesError::PermissionDenied.into_response();
    }
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            log::warn!("workspace landing database unavailable: {error}");
            return WorkspacesError::DbError(error.to_string()).into_response();
        }
    };
    let workspace: DbWorkspace = match aiworkspaces::table
        .filter(aiworkspaces::id.eq(workspace_id))
        .filter(aiworkspaces::branch_id.eq(state.branch_id))
        .first(&mut conn)
    {
        Ok(workspace) => workspace,
        Err(_) => return WorkspacesError::WorkspaceNotFound.into_response(),
    };
    let actor = actor_id(&user);
    let role = match require_workspace_permission(
        &mut conn,
        &workspace,
        actor,
        PagePermissionType::Share,
    ) {
        Ok(role) => role,
        Err(error) => return error.into_response(),
    };
    let mut settings = settings_json_object(&workspace.settings);
    for (key, raw) in [
        ("default_landing", req.default_landing.as_deref()),
        ("default_landing_admin", req.default_landing_admin.as_deref()),
    ] {
        let Some(raw) = raw else { continue };
        if raw.trim().is_empty() {
            settings.remove(key);
            continue;
        }
        let Some(normalized) = normalize_landing_value(raw) else {
            return WorkspacesError::InvalidOperation(format!(
                "Invalid default landing for {key}"
            ))
            .into_response();
        };
        settings.insert(key.to_string(), serde_json::Value::String(normalized));
    }
    let settings_value = serde_json::Value::Object(settings);
    if let Err(error) = diesel::update(
        aiworkspaces::table
            .filter(aiworkspaces::id.eq(workspace_id))
            .filter(aiworkspaces::branch_id.eq(state.branch_id)),
    )
    .set((
        aiworkspaces::settings.eq(settings_value.clone()),
        aiworkspaces::updated_at.eq(Utc::now()),
    ))
    .execute(&mut conn)
    {
        return WorkspacesError::DbError(error.to_string()).into_response();
    }
    let default_landing = setting_landing(&settings_value, "default_landing")
        .unwrap_or_else(|| "organization_home".to_string());
    let default_landing_admin = setting_landing(&settings_value, "default_landing_admin")
        .unwrap_or_else(|| default_landing.clone());
    let admin = matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin);
    let effective = if admin {
        landing_app_id(Some(&default_landing_admin))
    } else {
        landing_app_id(Some(&default_landing))
    };
    Json(serde_json::json!({
        "ok": true,
        "workspace_id": workspace_id,
        "default_landing": default_landing,
        "default_landing_admin": default_landing_admin,
        "effective_default_landing": effective,
    }))
    .into_response()
}

/// `PUT /api/workspaces/:workspace_id/landing` — admin-safe role-aware
/// workspace landing configuration (owner/admin workspace role only).
pub(crate) async fn workspace_landing_update(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<UpdateLandingRequest>,
) -> Response {
    update_landing_response(state, user, workspace_id, req).await
}

/// `PUT /api/ui/workspaces/current/landing` — same path for the active
/// workspace chosen in the shell.
pub(crate) async fn workspace_current_landing_update(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<UpdateLandingRequest>,
) -> Response {
    let Some(workspace_id) = resolve_current_workspace_id(&state) else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    update_landing_response(state, user, workspace_id, req).await
}

/// `GET /api/ui/workspaces/current/context` — role-aware shell context.
///
/// The caller's workspace role decides whether Organization Home admin actions
/// are offered; the server still enforces the same permission on every write.
pub(crate) async fn workspace_current_context(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
) -> Response {
    let Some(workspace_id) = resolve_current_workspace_id(&state) else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let Ok(mut conn) = state.pool.get() else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    let workspace: DbWorkspace = match aiworkspaces::table
        .filter(aiworkspaces::id.eq(workspace_id))
        .filter(aiworkspaces::branch_id.eq(state.branch_id))
        .first(&mut conn)
    {
        Ok(workspace) => workspace,
        Err(_) => return WorkspacesError::WorkspaceNotFound.into_response(),
    };
    let role = if user.roles.contains(&Role::Anonymous) {
        None
    } else {
        workspace_role(&mut conn, &workspace, actor_id(&user))
            .ok()
            .flatten()
    };
    let org_home_page_id = find_org_home_page(&mut conn, workspace_id)
        .ok()
        .flatten()
        .map(|page| page.id);
    let can_admin = matches!(role, Some(WorkspaceRole::Owner | WorkspaceRole::Admin));
    let can_edit = matches!(
        role,
        Some(WorkspaceRole::Owner | WorkspaceRole::Admin | WorkspaceRole::Editor)
    );
    let default_landing = setting_landing(&workspace.settings, "default_landing")
        .unwrap_or_else(|| "organization_home".to_string());
    let default_landing_admin = setting_landing(&workspace.settings, "default_landing_admin")
        .unwrap_or_else(|| default_landing.clone());
    let effective_default_landing = if can_admin {
        landing_app_id(Some(&default_landing_admin))
    } else {
        landing_app_id(Some(&default_landing))
    };
    Json(serde_json::json!({
        "workspace_id": workspace_id,
        "role": role.map(|value| value.as_str()),
        "can_edit": can_edit,
        "can_admin": can_admin,
        "org_home_page_id": org_home_page_id,
        "default_landing": default_landing,
        "default_landing_admin": default_landing_admin,
        "effective_default_landing": effective_default_landing,
    }))
    .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn landing_values_are_normalized_and_role_mapped() {
        assert_eq!(
            normalize_landing_value(" Organization Home ").as_deref(),
            Some("organization_home")
        );
        assert_eq!(normalize_landing_value("workspace").as_deref(), Some("workspace"));
        assert_eq!(normalize_landing_value("settings").as_deref(), Some("settings"));
        assert_eq!(normalize_landing_value("   "), None);
        assert_eq!(normalize_landing_value("../escape"), None);
        assert_eq!(landing_app_id(Some("organization_home")), "workspace");
        assert_eq!(landing_app_id(Some("workspace")), "workspace");
        assert_eq!(landing_app_id(Some("settings")), "settings");
        assert_eq!(landing_app_id(None), "workspace");
    }
}
