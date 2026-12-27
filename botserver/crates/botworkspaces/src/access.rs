//! Membership and page permission checks shared by workspace mutations (#4790).

use super::*;
use botsecurity_auth::auth_api::{AuthenticatedUser, Role};
use diesel::prelude::*;

pub(crate) fn actor_id(user: &AuthenticatedUser) -> Uuid {
    if user.roles.contains(&Role::Anonymous) {
        Uuid::nil()
    } else {
        user.user_id
    }
}

/// Resolves the caller's role in a workspace. Explicit members win, then the
/// creator. A workspace with no member rows is the legacy branch-shared
/// default created on first open, so branch users keep access to it.
pub(crate) fn workspace_role(
    conn: &mut PgConnection,
    workspace: &DbWorkspace,
    user_id: Uuid,
) -> Result<Option<WorkspaceRole>, WorkspacesError> {
    let member: Option<String> = aiworkspace_members::table
        .filter(aiworkspace_members::workspace_id.eq(workspace.id))
        .filter(aiworkspace_members::user_id.eq(user_id))
        .select(aiworkspace_members::role)
        .first(conn)
        .optional()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    if let Some(label) = member {
        return Ok(Some(WorkspaceRole::from_label(&label)));
    }
    if workspace.created_by == user_id {
        return Ok(Some(WorkspaceRole::Owner));
    }
    let member_count: i64 = aiworkspace_members::table
        .filter(aiworkspace_members::workspace_id.eq(workspace.id))
        .count()
        .get_result(conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    if member_count == 0 {
        return Ok(Some(WorkspaceRole::Owner));
    }
    Ok(None)
}

pub(crate) fn require_workspace_permission(
    conn: &mut PgConnection,
    workspace: &DbWorkspace,
    user_id: Uuid,
    required: PagePermissionType,
) -> Result<WorkspaceRole, WorkspacesError> {
    let Some(role) = workspace_role(conn, workspace, user_id)? else {
        return Err(WorkspacesError::PermissionDenied);
    };
    let allowed = match required {
        PagePermissionType::View => true,
        PagePermissionType::Edit => matches!(
            role,
            WorkspaceRole::Owner | WorkspaceRole::Admin | WorkspaceRole::Editor
        ),
        PagePermissionType::Comment => matches!(
            role,
            WorkspaceRole::Owner
                | WorkspaceRole::Admin
                | WorkspaceRole::Editor
                | WorkspaceRole::Commenter
        ),
        PagePermissionType::Share | PagePermissionType::Delete => {
            matches!(role, WorkspaceRole::Owner | WorkspaceRole::Admin)
        }
    };
    if !allowed {
        return Err(WorkspacesError::PermissionDenied);
    }
    Ok(role)
}

pub(crate) fn require_page_permission(
    conn: &mut PgConnection,
    page: &DbWorkspacePage,
    user_id: Uuid,
    required: PagePermissionType,
) -> Result<WorkspaceRole, WorkspacesError> {
    let workspace: DbWorkspace = aiworkspaces::table
        .filter(aiworkspaces::id.eq(page.workspace_id))
        .first(conn)
        .map_err(|_| WorkspacesError::WorkspaceNotFound)?;
    let role = workspace_role(conn, &workspace, user_id)?
        .ok_or(WorkspacesError::PermissionDenied)?;
    let mut page_model = db_to_page(page.clone(), Vec::new());
    if permission_table_exists(conn) {
        apply_page_permission_rows(conn, &mut page_model)?;
    }
    if !check_page_permission(&page_model, user_id, role, required) {
        return Err(WorkspacesError::PermissionDenied);
    }
    Ok(role)
}

pub(crate) fn require_editor(
    conn: &mut PgConnection,
    workspace_id: Uuid,
    user_id: Uuid,
) -> Result<(), WorkspacesError> {
    let workspace: DbWorkspace = aiworkspaces::table
        .filter(aiworkspaces::id.eq(workspace_id))
        .first(conn)
        .map_err(|_| WorkspacesError::WorkspaceNotFound)?;
    require_workspace_permission(conn, &workspace, user_id, PagePermissionType::Edit).map(|_| ())
}
