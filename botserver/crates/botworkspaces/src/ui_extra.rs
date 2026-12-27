//! Workspace switching, creation and member UI glue (#4790).

use super::*;
use axum::extract::Extension;
use botsecurity_auth::auth_api::AuthenticatedUser;
use diesel::prelude::*;

#[derive(Debug, Deserialize)]
pub struct SwitchWorkspaceRequest {
    pub workspace_id: Uuid,
}

fn workspace_cookie(id: Uuid) -> String {
    format!("gb_workspace_id={id}; Path=/; SameSite=Lax")
}

pub(crate) async fn workspace_switcher(state: WorkspaceScope) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html("<p>Workspace unavailable</p>".to_string());
    };
    let workspaces: Vec<(Uuid, String)> = aiworkspaces::table
        .filter(aiworkspaces::branch_id.eq(state.branch_id))
        .select((aiworkspaces::id, aiworkspaces::name))
        .order(aiworkspaces::created_at.asc())
        .load(&mut conn)
        .unwrap_or_default();
    let current = resolve_current_workspace_id(&state);
    let mut options = String::new();
    for (id, name) in workspaces {
        let selected = if Some(id) == current { " selected" } else { "" };
        options.push_str(&format!(
            r##"<option value="{id}"{selected}>{name}</option>"##,
            name = html_escape(&name)
        ));
    }
    if options.is_empty() {
        return Html(String::new());
    }
    Html(format!(
        r##"<label class="workspace-switcher-label" for="workspace-switcher" data-i18n="workspace-switch-label">Workspace</label>
<select id="workspace-switcher" class="workspace-switcher" name="workspace_id" data-i18n-aria-label="workspace-switch-label">{options}</select>"##
    ))
}

pub(crate) async fn workspace_current_switch(
    state: WorkspaceScope,
    Json(req): Json<SwitchWorkspaceRequest>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let Ok(mut conn) = state.pool.get() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "Database unavailable").into_response();
    };
    let exists: Result<Uuid, _> = aiworkspaces::table
        .filter(aiworkspaces::id.eq(req.workspace_id))
        .filter(aiworkspaces::branch_id.eq(state.branch_id))
        .select(aiworkspaces::id)
        .first(&mut conn);
    if exists.is_err() {
        return (StatusCode::NOT_FOUND, "Workspace not found").into_response();
    }
    let mut response = StatusCode::NO_CONTENT.into_response();
    if let Ok(value) = axum::http::HeaderValue::from_str(&workspace_cookie(req.workspace_id)) {
        response
            .headers_mut()
            .insert(axum::http::header::SET_COOKIE, value);
    }
    response
}

pub(crate) async fn workspace_ui_create(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<CreateWorkspaceRequest>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return (StatusCode::BAD_REQUEST, "Workspace name is required").into_response();
    }
    let request = CreateWorkspaceRequest {
        name,
        description: req.description,
    };
    match create_workspace(state, Extension(user), Json(request)).await {
        Ok(Json(workspace)) => {
            let mut response = StatusCode::CREATED.into_response();
            if let Ok(value) = axum::http::HeaderValue::from_str(&workspace_cookie(workspace.id)) {
                response
                    .headers_mut()
                    .insert(axum::http::header::SET_COOKIE, value);
            }
            if let Ok(value) = axum::http::HeaderValue::from_str(&format!(
                r#"{{"workspaceCreated":{{"id":"{}"}}}}"#,
                workspace.id
            )) {
                response.headers_mut().insert("HX-Trigger", value);
            }
            response
        }
        Err(error) => error.into_response(),
    }
}

pub(crate) async fn workspace_current_member_add(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<AddMemberRequest>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let Some(workspace_id) = resolve_current_workspace_id(&state) else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    match add_member(state, Extension(user), Path(workspace_id), Json(req)).await {
        Ok(status) => status.into_response(),
        Err(error) => error.into_response(),
    }
}
