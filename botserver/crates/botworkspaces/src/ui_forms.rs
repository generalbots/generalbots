use super::*;
use axum::Extension;
use botsecurity_auth::auth_api::{AuthenticatedUser, Role};

pub async fn new_workspace_form(_state: WorkspaceScope) -> Html<String> {
    Html(
        r##"<div class="workspace-modal-card">
<div class="modal-header">
<h3 data-i18n="workspace-new-title">New workspace</h3>
<button type="button" class="btn-close" onclick="closeWorkspaceModal()">&times;</button>
</div>
<form class="workspace-form" hx-ext="json-enc" hx-post="/api/ui/workspaces/current/create" hx-swap="none" hx-on::after-request="if (event.detail.successful) { closeWorkspaceModal(); window.WorkspaceSwitch && window.WorkspaceSwitch.reload(); }">
<div class="form-group">
<label data-i18n="workspace-name-label">Name</label>
<input type="text" name="name" placeholder="My workspace" data-i18n-placeholder="workspace-name-placeholder" required />
</div>
<div class="form-group">
<label data-i18n="workspace-description-label">Description</label>
<textarea name="description" rows="3" placeholder="Describe this workspace" data-i18n-placeholder="workspace-description-placeholder"></textarea>
</div>
<div class="form-actions">
<button type="button" class="btn btn-secondary" onclick="closeWorkspaceModal()" data-i18n="action-cancel">Cancel</button>
<button type="submit" class="btn btn-primary" data-i18n="workspace-create">Create workspace</button>
</div>
</form></div>"##
            .to_string(),
    )
}

pub async fn new_page_form(
    _state: WorkspaceScope,
    Path(workspace_id): Path<Uuid>,
    Query(query): Query<UiPageListQuery>,
) -> Html<String> {
    let parent_input = match query.parent_id {
        Some(parent_id) => format!(r##"<input type="hidden" name="parent_id" value="{parent_id}" />"##),
        None => String::new(),
    };
    let action = if workspace_id.is_nil() {
        "/api/ui/workspaces/current/pages".to_string()
    } else {
        format!("/api/ui/workspaces/{workspace_id}/pages")
    };

    Html(format!(
        r##"<div class="workspace-modal-card">
<div class="modal-header">
<h3 data-i18n="workspace-new-page">New page</h3>
<button type="button" class="btn-close" onclick="closeWorkspaceModal()">&times;</button>
</div>
<form class="page-form" hx-ext="json-enc" hx-post="{action}" hx-swap="none" hx-on::after-request="if (event.detail.successful) closeWorkspaceModal()">
{parent_input}
<div class="form-group">
<label data-i18n="workspace-page-title-label">Title</label>
<input type="text" name="title" placeholder="Page title" data-i18n-placeholder="workspace-page-title-placeholder" required />
</div>
<div class="form-actions">
<button type="button" class="btn btn-secondary" onclick="closeWorkspaceModal()" data-i18n="action-cancel">Cancel</button>
<button type="submit" class="btn btn-primary" data-i18n="workspace-create-page">Create page</button>
</div>
</form></div>"##
    ))
}

pub async fn workspace_settings(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path(workspace_id): Path<Uuid>,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state("⚠️", "Database error", "Could not connect to database"));
    };

    let workspace: DbWorkspace = match aiworkspaces::table
        .filter(aiworkspaces::id.eq(workspace_id))
        .filter(aiworkspaces::branch_id.eq(state.branch_id))
        .first(&mut conn)
    {
        Ok(w) => w,
        Err(_) => {
            return Html(render_empty_state("❌", "Not found", "Workspace not found"));
        }
    };

    let name = html_escape(&workspace.name);
    let description = workspace.description.as_deref().map(html_escape).unwrap_or_default();
    let is_admin = !user.roles.contains(&Role::Anonymous)
        && matches!(
            workspace_role(&mut conn, &workspace, actor_id(&user)).ok().flatten(),
            Some(WorkspaceRole::Owner | WorkspaceRole::Admin)
        );
    let landing_action = if workspace_id.is_nil() {
        "/api/ui/workspaces/current/landing".to_string()
    } else {
        format!("/api/workspaces/{workspace_id}/landing")
    };

    fn landing_options(current: &str, include_settings: bool) -> String {
        let current = normalize_landing_value(current).unwrap_or_default();
        let mut options: Vec<(&str, &str, &str)> = vec![
            ("", "workspace-org-home-landing-product", "Product default"),
            ("organization_home", "workspace-org-home-title", "Organization Home"),
            ("chat", "", "Chat"),
            ("docs", "", "Docs"),
            ("tasks", "", "Tasks"),
            ("drive", "", "Drive"),
            ("xrm", "", "XRM"),
        ];
        if include_settings {
            options.push(("settings", "", "Settings"));
        }
        options
            .into_iter()
            .map(|(value, key, label)| {
                let selected = if value == current { " selected" } else { "" };
                let i18n = if key.is_empty() {
                    String::new()
                } else {
                    format!(r#" data-i18n="{key}""#)
                };
                format!(
                    r#"<option value="{value}"{selected}{i18n}>{label}</option>"#
                )
            })
            .collect::<Vec<_>>()
            .join("")
    }

    let settings: WorkspaceSettings =
        serde_json::from_value(workspace.settings.clone()).unwrap_or_default();
    let landing_form = if is_admin {
        format!(
            r##"<hr class="workspace-settings-divider" />
<form class="workspace-landing-form" hx-ext="json-enc" hx-put="{landing_action}" hx-swap="none" hx-on::after-request="if (event.detail.successful) {{ closeWorkspaceModal(); }}">
<h4 data-i18n="workspace-org-home-landing-section">Default landing</h4>
<div class="form-group">
<label data-i18n="workspace-org-home-landing-employee">Employee default landing</label>
<select name="default_landing">{employee_options}</select>
</div>
<div class="form-group">
<label data-i18n="workspace-org-home-landing-admin">Admin default landing</label>
<select name="default_landing_admin">{admin_options}</select>
</div>
<div class="form-actions">
<button type="submit" class="btn btn-primary" data-i18n="workspace-org-home-landing-save">Save landing</button>
</div>
</form>"##,
            employee_options = landing_options(
                settings.default_landing.as_deref().unwrap_or(""),
                false
            ),
            admin_options = landing_options(
                settings.default_landing_admin.as_deref().unwrap_or(""),
                true
            ),
        )
    } else {
        String::new()
    };

    Html(format!(
        r##"<div class="workspace-modal-card"><div class="modal-header">
<h3 data-i18n="workspace-settings">Workspace settings</h3>
<button type="button" class="btn-close" onclick="closeWorkspaceModal()">&times;</button>
</div>
<form class="workspace-settings-form" hx-ext="json-enc" hx-put="/api/workspaces/{workspace_id}" hx-swap="none" hx-on::after-request="if (event.detail.successful) {{ closeWorkspaceModal(); window.WorkspaceSwitch && window.WorkspaceSwitch.reload(); }}">
<div class="form-group">
<label data-i18n="workspace-name-label">Name</label>
<input type="text" name="name" value="{name}" required />
</div>
<div class="form-group">
<label data-i18n="workspace-description-label">Description</label>
<textarea name="description" rows="3">{description}</textarea>
</div>
<div class="form-actions">
<button type="button" class="btn btn-secondary" onclick="closeWorkspaceModal()" data-i18n="action-cancel">Cancel</button>
<button type="submit" class="btn btn-primary" data-i18n="action-save">Save changes</button>
</div>
</form>{landing_form}</div>"##
    ))
}

pub async fn add_member_form(
    _state: WorkspaceScope,
    Path(workspace_id): Path<Uuid>,
) -> Html<String> {
    let action = if workspace_id.is_nil() {
        "/api/ui/workspaces/current/members".to_string()
    } else {
        format!("/api/workspaces/{workspace_id}/members")
    };
    Html(format!(
        r##"<div class="workspace-modal-card">
<div class="modal-header">
<h3 data-i18n="workspace-add-member">Add member</h3>
<button type="button" class="btn-close" onclick="closeWorkspaceModal()">&times;</button>
</div>
<form class="add-member-form" hx-ext="json-enc" hx-post="{action}" hx-swap="none" hx-on::after-request="if (event.detail.successful) {{ closeWorkspaceModal(); window.workspaceMembers && window.workspaceMembers.reload(); }}">
<div class="form-group">
<label data-i18n="workspace-member-user-id">User ID</label>
<input type="text" name="user_id" placeholder="User UUID" data-i18n-placeholder="workspace-member-user-id-placeholder" required />
</div>
<div class="form-group">
<label data-i18n="workspace-member-role">Role</label>
<select name="role" required>
<option value="viewer" data-i18n="workspace-role-viewer">Viewer</option>
<option value="commenter" data-i18n="workspace-role-commenter">Commenter</option>
<option value="editor" data-i18n="workspace-role-editor">Editor</option>
<option value="admin" data-i18n="workspace-role-admin">Admin</option>
</select>
</div>
<div class="form-actions">
<button type="button" class="btn btn-secondary" onclick="closeWorkspaceModal()" data-i18n="action-cancel">Cancel</button>
<button type="submit" class="btn btn-primary" data-i18n="workspace-add-member-submit">Add member</button>
</div>
</form></div>"##
    ))
}

pub async fn search_results(
    state: WorkspaceScope,
    Path(workspace_id): Path<Uuid>,
    Query(query): Query<UiListQuery>,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state("⚠️", "Database error", "Could not connect to database"));
    };

    let search_term = match query.effective_search() {
        Some(s) if !s.is_empty() => s,
        _ => return Html(String::new()),
    };

    let pages: Vec<DbWorkspacePage> = aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .filter(aiworkspace_pages::is_template.eq(false))
        .order(aiworkspace_pages::updated_at.desc())
        .load(&mut conn)
        .unwrap_or_default();

    let matched: Vec<DbWorkspacePage> = pages
        .into_iter()
        .filter(|page| {
            page.properties.get("trashed") != Some(&serde_json::Value::Bool(true))
                && matches_query(&page.title, &page.content, &search_term)
        })
        .take(20)
        .collect();

    if matched.is_empty() {
        return Html(
            r##"<div class="empty-state">
<h3 data-i18n="workspace-search-empty-title">No results</h3>
<p data-i18n="workspace-search-empty-desc">No pages match your search</p>
</div>"##
                .to_string(),
        );
    }

    let mut items = String::new();
    for page in &matched {
        let title = html_escape(&page.title);
        let id = page.id;
        let icon = html_escape(page.icon_value.as_deref().unwrap_or("📄"));
        let updated = page.updated_at.format("%Y-%m-%d %H:%M").to_string();
        let snippet = html_escape(&snippet_for(&page.title, &page.content, &search_term));

        items.push_str(&format!(
            r##"<div class="search-result" data-id="{id}">
<span class="result-icon">{icon}</span>
<a class="result-title page-title" href="#" data-page-id="{id}">{title}</a>
<span class="result-snippet">{snippet}</span>
<span class="result-updated">{updated}</span>
</div>"##
        ));
    }

    Html(format!(
        r##"<div class="search-results">
<h4 data-i18n="workspace-search-results">Search results</h4>
<div class="result-list">{items}</div>
</div>"##
    ))
}
