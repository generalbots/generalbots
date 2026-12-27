use super::*;
use axum::extract::Extension;
use axum::response::IntoResponse;
use botsecurity_auth::auth_api::AuthenticatedUser;

pub async fn workspace_count(state: WorkspaceScope) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html("0".to_string());
    };

    let branch_id = state.branch_id;

    let count: i64 = aiworkspaces::table
        .filter(aiworkspaces::branch_id.eq(branch_id))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    Html(count.to_string())
}

pub async fn workspace_detail(
    state: WorkspaceScope,
    Path(workspace_id): Path<Uuid>,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state(
            "⚠️",
            "Database Error",
            "Could not connect to database",
        ));
    };

    let workspace: DbWorkspace = match aiworkspaces::table
        .filter(aiworkspaces::id.eq(workspace_id))
        .first(&mut conn)
    {
        Ok(w) => w,
        Err(_) => {
            return Html(render_empty_state("❌", "Not Found", "Workspace not found"));
        }
    };

    let member_count: i64 = aiworkspace_members::table
        .filter(aiworkspace_members::workspace_id.eq(workspace_id))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let page_count: i64 = aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let name = html_escape(&workspace.name);
    let description = workspace
        .description
        .as_deref()
        .map(html_escape)
        .unwrap_or_else(|| "No description".to_string());
    let icon = workspace
        .icon_value
        .as_deref()
        .map(html_escape)
        .unwrap_or_else(|| "📁".to_string());
    let created = workspace.created_at.format("%Y-%m-%d %H:%M").to_string();
    let updated = workspace.updated_at.format("%Y-%m-%d %H:%M").to_string();

    Html(format!(
        r##"<div class="workspace-detail">
<div class="workspace-header">
<span class="workspace-icon-large">{icon}</span>
<div class="workspace-title">
<h2>{name}</h2>
<p class="workspace-description">{description}</p>
</div>
</div>
<div class="workspace-stats">
<div class="stat">
<span class="stat-label">Members</span>
<span class="stat-value">{member_count}</span>
</div>
<div class="stat">
<span class="stat-label">Pages</span>
<span class="stat-value">{page_count}</span>
</div>
</div>
<div class="workspace-dates">
<span>Created: {created}</span>
<span>Updated: {updated}</span>
</div>
<div class="workspace-actions">
<button class="btn btn-primary" hx-get="/api/ui/workspaces/{workspace_id}/pages" hx-target="#workspace-content" hx-swap="innerHTML">
View Pages
</button>
<button class="btn btn-secondary" hx-get="/api/ui/workspaces/{workspace_id}/members" hx-target="#workspace-content" hx-swap="innerHTML">
Manage Members
</button>
<button class="btn btn-secondary" hx-get="/api/ui/workspaces/{workspace_id}/settings" hx-target="#modal-content" hx-swap="innerHTML">
Settings
</button>
</div>
</div>"##
    ))
}

pub async fn ui_workspace_pages(
    state: WorkspaceScope,
    Path(workspace_id): Path<Uuid>,
    Query(query): Query<UiPageListQuery>,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state(
            "⚠️",
            "Database Error",
            "Could not connect to database",
        ));
    };

    let all_pages: Vec<DbWorkspacePage> = aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .filter(aiworkspace_pages::is_template.eq(false))
        .order((
            aiworkspace_pages::position.asc(),
            aiworkspace_pages::created_at.asc(),
        ))
        .load(&mut conn)
        .unwrap_or_default();
    let visible: Vec<DbWorkspacePage> = all_pages
        .into_iter()
        .filter(|page| page.properties.get("trashed") != Some(&serde_json::Value::Bool(true)))
        .collect();

    let filter = query.filter.as_deref().unwrap_or_default();
    let mut root_pages: Vec<DbWorkspacePage> = visible
        .iter()
        .filter(|page| page.parent_id == query.parent_id)
        .cloned()
        .collect();
    if query.parent_id.is_none() && filter == "favorites" {
        root_pages.retain(|page| {
            page.properties.get("favorite").and_then(|v| v.as_bool()) == Some(true)
        });
    } else if query.parent_id.is_none() && filter == "recent" {
        root_pages.retain(|page| page.properties.get("recent_at").is_some());
        root_pages.sort_by(|a, b| {
            let key = |page: &DbWorkspacePage| {
                page.properties
                    .get("recent_at")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string()
            };
            key(b).cmp(&key(a))
        });
    }

    if root_pages.is_empty() && query.parent_id.is_none() {
        let (title, description) = match filter {
            "favorites" => ("No Favorites", "Star a page to keep it here."),
            "recent" => ("Nothing Opened Yet", "Pages you open show up here."),
            _ => ("No Pages", "Create your first page to get started"),
        };
        return Html(render_empty_state("📄", title, description));
    }

    fn render_branch(
        all: &[DbWorkspacePage],
        pages: &[DbWorkspacePage],
        include_children: bool,
    ) -> String {
        let mut html = String::new();
        for page in pages {
            let children: Vec<DbWorkspacePage> = if include_children {
                all.iter()
                    .filter(|candidate| candidate.parent_id == Some(page.id))
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            };
            let child_count: i64 = if include_children {
                children.len() as i64
            } else {
                all.iter()
                    .filter(|candidate| candidate.parent_id == Some(page.id))
                    .count() as i64
            };
            let child_html = render_branch(all, &children, true);
            html.push_str(&render_page_item(page, child_count, &child_html));
        }
        html
    }

    let include_children = query.parent_id.is_some()
        || (filter.is_empty() && query.filter.is_none());
    Html(render_branch(&visible, &root_pages, include_children))
}

pub async fn ui_workspace_members(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path(workspace_id): Path<Uuid>,
) -> axum::response::Response {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state(
            "⚠️",
            "Database Error",
            "Could not connect to database",
        ))
        .into_response();
    };
    let workspace: DbWorkspace = match aiworkspaces::table
        .filter(aiworkspaces::id.eq(workspace_id))
        .filter(aiworkspaces::branch_id.eq(state.branch_id))
        .first(&mut conn)
    {
        Ok(workspace) => workspace,
        Err(_) => return (StatusCode::NOT_FOUND, "Workspace not found").into_response(),
    };
    if workspace_role(&mut conn, &workspace, actor_id(&user))
        .ok()
        .flatten()
        .is_none()
    {
        return (StatusCode::FORBIDDEN, "Permission denied").into_response();
    }

    let members: Vec<DbWorkspaceMember> = aiworkspace_members::table
        .filter(aiworkspace_members::workspace_id.eq(workspace_id))
        .order(aiworkspace_members::joined_at.asc())
        .load(&mut conn)
        .unwrap_or_else(|_| Vec::new());

    if members.is_empty() {
        return Html(render_empty_state(
            "👥",
            "No Members",
            "This workspace has no members",
        ))
        .into_response();
    }

    let mut rows = String::new();
    for member in &members {
        let user_id = member.user_id;
        let role = html_escape(&member.role);
        let joined = member.joined_at.format("%Y-%m-%d").to_string();
        let role_class = match role.as_str() {
            "owner" => "badge-primary",
            "admin" => "badge-warning",
            "editor" => "badge-info",
            _ => "badge-secondary",
        };

        rows.push_str(&format!(
            r##"<tr class="member-row" data-user-id="{user_id}">
<td class="member-user">{user_id}</td>
<td class="member-role"><span class="badge {role_class}">{role}</span></td>
<td class="member-joined">{joined}</td>
<td class="member-actions">
<button type="button" class="btn btn-xs btn-danger" hx-delete="/api/workspaces/{workspace_id}/members/{user_id}" hx-confirm="Remove member?" hx-swap="none" hx-on::after-request="window.workspaceMembers && window.workspaceMembers.reload()" data-i18n="workspace-member-remove">Remove</button>
</td>
</tr>"##
        ));
    }

    Html(format!(
        r##"<div class="workspace-members-header">
<h3 data-i18n="workspace-members">Members</h3>
<button type="button" class="btn btn-primary btn-sm" hx-get="/api/ui/workspaces/{workspace_id}/members/add" hx-target="#workspace-modal" hx-swap="innerHTML" data-i18n="workspace-add-member">Add member</button>
</div>
<table class="table members-table">
<thead>
<tr>
<th data-i18n="workspace-member-user">User</th>
<th data-i18n="workspace-member-role">Role</th>
<th data-i18n="workspace-member-joined">Joined</th>
<th data-i18n="workspace-member-actions">Actions</th>
</tr>
</thead>
<tbody>{rows}</tbody>
</table>"##
    ))
    .into_response()
}

pub async fn page_detail(
    state: WorkspaceScope,
    Path(page_id): Path<Uuid>,
) -> Html<String> {
    let Ok(mut conn) = state.pool.get() else {
        return Html(render_empty_state(
            "⚠️",
            "Database Error",
            "Could not connect to database",
        ));
    };

    let page: DbWorkspacePage = match aiworkspace_pages::table
        .filter(aiworkspace_pages::id.eq(page_id))
        .first(&mut conn)
    {
        Ok(p) => p,
        Err(_) => {
            return Html(render_empty_state("❌", "Not Found", "Page not found"));
        }
    };

    let title = html_escape(&page.title);
    let icon = page
        .icon_value
        .as_deref()
        .map(html_escape)
        .unwrap_or_else(|| "📄".to_string());
    let created = page.created_at.format("%Y-%m-%d %H:%M").to_string();
    let updated = page.updated_at.format("%Y-%m-%d %H:%M").to_string();
    let workspace_id = page.workspace_id;

    let content_preview = if page.content.is_null() || page.content == serde_json::json!([]) {
        r##"<p class="text-muted">This page is empty. Click Edit to add content.</p>"##.to_string()
    } else {
        r##"<div class="page-blocks" id="page-blocks" hx-get="/api/ui/pages/{page_id}/blocks" hx-trigger="load" hx-swap="innerHTML"></div>"##
            .to_string()
            .replace("{page_id}", &page_id.to_string())
    };

    Html(format!(
        r##"<div class="page-detail">
<div class="page-header">
<div class="page-breadcrumb" hx-get="/api/ui/pages/{page_id}/breadcrumb" hx-trigger="load" hx-swap="innerHTML"></div>
<div class="page-title-row">
<span class="page-icon-large">{icon}</span>
<h2 class="page-title">{title}</h2>
</div>
</div>
<div class="page-meta">
<span>Created: {created}</span>
<span>Updated: {updated}</span>
</div>
<div class="page-actions">
<button class="btn btn-primary" hx-get="/api/ui/pages/{page_id}/edit" hx-target="#modal-content" hx-swap="innerHTML">
Edit
</button>
<button class="btn btn-secondary" hx-get="/api/ui/workspaces/{workspace_id}/pages/new?parent_id={page_id}" hx-target="#modal-content" hx-swap="innerHTML">
Add Subpage
</button>
<button class="btn btn-danger" hx-delete="/api/pages/{page_id}" hx-confirm="Delete this page?" hx-swap="none">
Delete
</button>
</div>
<div class="page-content">
{content_preview}
</div>
</div>"##
    ))
}
