use super::*;
use crate::auth::CanvasUser;
use crate::tenant_scope::CanvasApiError;

fn internal(context: &str, error: impl std::fmt::Display) -> CanvasApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("{context}: {error}"))
}

/// Workspace-level collaborator (distinct users granted access to any canvas
/// in the caller's scope, with their permission role) — #1248.
#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceCollaborator {
    pub email: String,
    pub username: String,
    pub role: String,
}

#[derive(diesel::QueryableByName)]
pub(crate) struct WorkspaceCollaboratorRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    email: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    username: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    role: String,
}

impl WorkspaceCollaboratorRow {
    fn into_collaborator(self) -> WorkspaceCollaborator {
        WorkspaceCollaborator {
            email: self.email,
            username: self.username,
            role: self.role,
        }
    }
}

/// #1248 — workspace collaborators for the Canvas app's `loadCollaborators()`:
/// `GET /api/canvas/collaborators` (no canvas id). Returns every user granted
/// access to any canvas in the caller's `(org, bot)` scope, deduplicated.
/// #2735: the scope comes from `get_bot_context`, never from the request.
pub(crate) async fn list_workspace_collaborators(
    State(state): State<Arc<CanvasState>>,
    caller: CanvasUser,
) -> Result<Json<Vec<WorkspaceCollaborator>>, CanvasApiError> {
    log::debug!(
        "canvas workspace collaborators requested by {}",
        caller.user_id
    );
    let mut conn = state.pool.get().map_err(|e| internal("DB error", e))?;
    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);

    let rows = diesel::sql_query(
        "SELECT DISTINCT u.email AS email, u.username AS username, cc.permission AS role \
         FROM canvas_collaborators cc \
         JOIN canvases c ON c.id = cc.canvas_id \
         JOIN users u ON u.id = cc.user_id \
         WHERE c.org_id = $1 AND c.bot_id = $2 \
         ORDER BY u.email",
    )
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .bind::<diesel::sql_types::Uuid, _>(bot_id)
    .load::<WorkspaceCollaboratorRow>(&mut conn)
    .map_err(|e| internal("Query error", e))?;

    Ok(Json(
        rows.into_iter().map(|r| r.into_collaborator()).collect(),
    ))
}
