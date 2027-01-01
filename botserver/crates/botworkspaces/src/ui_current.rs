use super::*;
use axum::extract::Extension;
use botsecurity_auth::auth_api::AuthenticatedUser;

pub(crate) fn resolve_current_workspace_id(state: &WorkspaceScope) -> Option<Uuid> {
    let Ok(mut conn) = state.pool.get() else {
        return None;
    };
    let branch_id = state.branch_id;
    if let Some(selected) = state.selected_workspace_id {
        if let Ok(id) = aiworkspaces::table
            .filter(aiworkspaces::id.eq(selected))
            .filter(aiworkspaces::branch_id.eq(branch_id))
            .select(aiworkspaces::id)
            .first(&mut conn)
        {
            return Some(id);
        }
    }
    if let Ok(id) = aiworkspaces::table
        .filter(aiworkspaces::branch_id.eq(branch_id))
        .select(aiworkspaces::id)
        .order(aiworkspaces::created_at.asc())
        .first(&mut conn)
    {
        return Some(id);
    }
    if branch_id.is_nil() {
        return None;
    }

    // A branch with no workspace yet gets one on first open, so the shell is
    // usable out of the box instead of silently showing an empty tree (#3354).
    let context: Option<(Uuid, Uuid)> = bots::table
        .filter(bots::branch_id.eq(branch_id))
        .select((bots::org_id, bots::id))
        .first(&mut conn)
        .ok();
    let (org_id, bot_id) = context?;
    let now = Utc::now();
    let workspace = DbWorkspace {
        id: Uuid::new_v4(),
        org_id,
        bot_id,
        name: "Workspace".to_string(),
        description: None,
        icon_type: None,
        icon_value: None,
        cover_image: None,
        settings: serde_json::json!({}),
        created_by: Uuid::nil(),
        created_at: now,
        updated_at: now,
        branch_id,
    };
    match diesel::insert_into(aiworkspaces::table)
        .values(&workspace)
        .execute(&mut conn)
    {
        Ok(_) => {
            if let Err(error) = seed_organization_home(&mut conn, workspace.id, Uuid::nil()) {
                log::warn!(
                    "failed to seed Organization Home for default workspace {}: {error}",
                    workspace.id
                );
            }
            Some(workspace.id)
        }
        Err(e) => {
            log::warn!("failed to create the default workspace for branch {branch_id}: {e}");
            None
        }
    }
}

pub(crate) async fn workspace_current_detail(state: WorkspaceScope) -> Html<String> {
    let Some(id) = resolve_current_workspace_id(&state) else {
        return Html("<p>Workspace unavailable</p>".to_string());
    };
    workspace_detail(state, Path(id)).await
}

pub(crate) async fn workspace_current_pages(
    state: WorkspaceScope,
    Query(query): Query<UiPageListQuery>,
) -> Html<String> {
    let Some(id) = resolve_current_workspace_id(&state) else {
        return Html("<p>Workspace unavailable</p>".to_string());
    };
    ui_workspace_pages(state, Path(id), Query(query)).await
}

pub(crate) async fn workspace_current_members(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let Some(id) = resolve_current_workspace_id(&state) else {
        return (StatusCode::SERVICE_UNAVAILABLE, "Workspace unavailable").into_response();
    };
    ui_workspace_members(state, Extension(user), Path(id)).await
}

pub(crate) async fn workspace_current_settings(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
) -> Html<String> {
    let Some(id) = resolve_current_workspace_id(&state) else {
        return Html("<p>Workspace unavailable</p>".to_string());
    };
    workspace_settings(state, Extension(user), Path(id)).await
}

pub(crate) async fn workspace_current_search(
    state: WorkspaceScope,
    Query(query): Query<UiListQuery>,
) -> Html<String> {
    let Some(id) = resolve_current_workspace_id(&state) else {
        return Html("<p>Workspace unavailable</p>".to_string());
    };
    search_results(state, Path(id), Query(query)).await
}

pub(crate) async fn workspace_current_page_new(
    state: WorkspaceScope,
    Query(query): Query<UiPageListQuery>,
) -> Html<String> {
    let Some(id) = resolve_current_workspace_id(&state) else {
        return Html("<p>Workspace unavailable</p>".to_string());
    };
    new_page_form(state, Path(id), Query(query)).await
}

pub(crate) async fn workspace_current_page_create(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<CreatePageRequest>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let Some(id) = resolve_current_workspace_id(&state) else {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    };
    match create_page(state, Extension(user), Path(id), Json(req)).await {
        Ok(page) => {
            let page = page.0;
            let mut response = axum::response::Html(format!(
                "<div class='page-item' data-id='{}'><div class='page-row'><span class='page-icon'>📄</span><a class='page-title' href='#' data-page-id='{}'>{}</a></div></div>",
                page.id,
                page.id,
                html_escape(&page.title)
            ))
            .into_response();
            if let Ok(value) = axum::http::HeaderValue::from_str(&format!(
                r#"{{"pageCreated":{{"id":"{}"}}}}"#,
                page.id
            )) {
                response.headers_mut().insert("HX-Trigger", value);
            }
            response
        }
        Err(error) => error.into_response(),
    }
}

pub(crate) async fn workspace_commands() -> Html<String> {
    let commands = [
        ("/text", "Text block", "📝", "workspace-command-text"),
        ("/heading1", "Heading 1", "🔠", "workspace-command-heading1"),
        ("/heading2", "Heading 2", "🔡", "workspace-command-heading2"),
        ("/todo", "To-do list", "☑️", "workspace-command-todo"),
        ("/bullet", "Bulleted list", "•", "workspace-command-bullet"),
        ("/numbered", "Numbered list", "1.", "workspace-command-numbered"),
        ("/quote", "Quote", "💬", "workspace-command-quote"),
        ("/code", "Code block", "💻", "workspace-command-code"),
        ("/divider", "Divider", "—", "workspace-command-divider"),
        ("/callout", "Callout", "💡", "workspace-command-callout"),
    ];
    let mut html = String::from("<div class=\"command-list\">");
    for (cmd, label, icon, key) in &commands {
        html.push_str(&format!(
            "<button type=\"button\" class=\"command-item\" data-command=\"{cmd}\"><span class=\"command-icon\">{icon}</span><span class=\"command-label\" data-i18n=\"{key}\">{label}</span><kbd>{cmd}</kbd></button>",
            cmd = html_escape(cmd),
            icon = html_escape(icon),
            label = html_escape(label),
            key = html_escape(key),
        ));
    }
    html.push_str("</div>");
    Html(html)
}

pub(crate) async fn workspace_current_invite(state: WorkspaceScope) -> Html<String> {
    let Some(id) = resolve_current_workspace_id(&state) else {
        return Html("<p>Workspace unavailable</p>".to_string());
    };
    Html(format!(
        r##"<div class="workspace-modal-card invite-modal" data-workspace-id="{id}">
        <div class="invite-modal-header"><h3 data-i18n="workspace-invite-members">Invite members</h3><button type="button" class="modal-close" onclick="closeWorkspaceModal()">&times;</button></div>
        <form hx-ext="json-enc" hx-post="/api/ui/workspaces/current/members" hx-swap="none" hx-on::after-request="if (event.detail.successful) {{ closeWorkspaceModal(); window.workspaceMembers && window.workspaceMembers.reload(); }}">
            <label for="workspace-invite-user" data-i18n="workspace-member-user-id">User ID</label>
            <input id="workspace-invite-user" type="text" name="user_id" placeholder="User UUID" data-i18n-placeholder="workspace-member-user-id-placeholder" required />
            <label for="workspace-invite-role" data-i18n="workspace-member-role">Role</label>
            <select id="workspace-invite-role" name="role" required>
                <option value="viewer" data-i18n="workspace-role-viewer">Viewer</option>
                <option value="commenter" data-i18n="workspace-role-commenter">Commenter</option>
                <option value="editor" data-i18n="workspace-role-editor">Editor</option>
                <option value="admin" data-i18n="workspace-role-admin">Admin</option>
            </select>
            <button type="submit" class="btn-primary btn-sm" data-i18n="workspace-add-member-submit">Add member</button>
        </form>
        </div>"##
    ))
}

/// Loads a page only when it belongs to the caller's current workspace.
///
/// Page ids are global, so every page handler must re-check workspace
/// ownership instead of trusting the id in the URL (#3354).
pub(crate) fn current_workspace_page(
    state: &WorkspaceScope,
    page_id: Uuid,
) -> Option<DbWorkspacePage> {
    let workspace_id = resolve_current_workspace_id(state)?;
    let mut conn = state.pool.get().ok()?;
    aiworkspace_pages::table
        .filter(aiworkspace_pages::id.eq(page_id))
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .first(&mut conn)
        .ok()
}

fn page_json(page: &DbWorkspacePage) -> serde_json::Value {
    let blocks = page.content.as_array().cloned().unwrap_or_default();
    serde_json::json!({
        "id": page.id,
        "title": page.title,
        "icon": page.icon_value,
        "blocks": blocks,
        "favorite": page.properties.get("favorite").and_then(|v| v.as_bool()).unwrap_or(false),
    })
}

/// GET /api/ui/pages/:id/editor — JSON editor payload for the shell.
///
/// Opening a page also records `recent_at` so the Recent section reflects
/// actual navigation instead of shadowing the full page list (#3354).
pub(crate) async fn workspace_page_editor(
    state: WorkspaceScope,
    Path(page_id): Path<Uuid>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let Some(page) = current_workspace_page(&state, page_id) else {
        return (StatusCode::NOT_FOUND, "Page not found").into_response();
    };

    if page.properties.get("trashed") == Some(&serde_json::Value::Bool(true)) {
        return (StatusCode::NOT_FOUND, "Page not found").into_response();
    }
    let properties = serde_json::json!({"recent_at": Utc::now().to_rfc3339()});
    if let Ok(mut conn) = state.pool.get() {
        let _ = diesel::update(
            aiworkspace_pages::table
                .filter(aiworkspace_pages::id.eq(page_id))
                .filter(aiworkspace_pages::workspace_id.eq(page.workspace_id)),
        )
        .set(
            aiworkspace_pages::properties.eq(diesel::dsl::sql::<diesel::sql_types::Jsonb>(
                "properties || ",
            )
            .bind::<diesel::sql_types::Jsonb, _>(properties)),
        )
        .execute(&mut conn);
    }

    Json(page_json(&page)).into_response()
}

#[derive(Deserialize)]
pub struct PageEditorUpdate {
    pub title: Option<String>,
    pub blocks: Option<serde_json::Value>,
    pub favorite: Option<bool>,
    pub trashed: Option<bool>,
}

/// PUT /api/ui/pages/:id/editor — persists title, blocks and the favorite flag.
pub(crate) async fn workspace_page_update(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path(page_id): Path<Uuid>,
    Json(req): Json<PageEditorUpdate>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    let Some(mut page) = current_workspace_page(&state, page_id) else {
        return (StatusCode::NOT_FOUND, "Page not found").into_response();
    };
    let Ok(mut conn) = state.pool.get() else {
        return (StatusCode::SERVICE_UNAVAILABLE, "Database unavailable").into_response();
    };
    let user_id = actor_id(&user);
    if let Err(error) = require_page_permission(
        &mut conn,
        &page,
        user_id,
        PagePermissionType::Edit,
    ) {
        return error.into_response();
    }

    if req.blocks.as_ref().is_some_and(|blocks| !blocks.is_array()) {
        return (StatusCode::BAD_REQUEST, "Expected a block array").into_response();
    }
    let mut properties = serde_json::json!({});
    if let Some(favorite) = req.favorite {
        properties["favorite"] = serde_json::Value::Bool(favorite);
    }
    if let Some(trashed) = req.trashed {
        properties["trashed"] = serde_json::Value::Bool(trashed);
    }
    let content_changed = req.title.is_some() || req.blocks.is_some();
    if let Some(title) = req.title {
        let title = title.trim().to_string();
        if !title.is_empty() {
            page.title = title;
        }
    }
    if let Some(blocks) = req.blocks {
        page.content = blocks;
    }
    let now = Utc::now();
    // Only write submitted fields, so updating a star cannot roll back a
    // simultaneous block save or the most recent visit.
    let title_update = content_changed.then(|| aiworkspace_pages::title.eq(page.title.clone()));
    let content_update = content_changed.then(|| aiworkspace_pages::content.eq(page.content.clone()));
    match diesel::update(
        aiworkspace_pages::table
            .filter(aiworkspace_pages::id.eq(page_id))
            .filter(aiworkspace_pages::workspace_id.eq(page.workspace_id)),
    )
    .set((
        title_update,
        content_update,
        aiworkspace_pages::properties.eq(diesel::dsl::sql::<diesel::sql_types::Jsonb>(
            "properties || ",
        )
        .bind::<diesel::sql_types::Jsonb, _>(properties)),
        aiworkspace_pages::updated_at.eq(now),
        aiworkspace_pages::last_edited_by.eq(Some(user_id)),
    ))
    .execute(&mut conn)
    {
        Ok(0) => (StatusCode::NOT_FOUND, "Page not found").into_response(),
        Ok(_) => {
            if content_changed {
                page.updated_at = now;
                let _ = record_page_version(
                    &mut conn,
                    &page,
                    user_id,
                    Some("Edited in workspace"),
                );
            }
            Json(serde_json::json!({ "ok": true })).into_response()
        }
        Err(e) => {
            log::warn!("failed to save workspace page {page_id}: {e}");
            (StatusCode::INTERNAL_SERVER_ERROR, "Save failed").into_response()
        }
    }
}

/// GET /api/ui/pages/current/blocks — kept for older clients; resolves the
/// first page in the current workspace.
pub(crate) async fn pages_current_blocks(state: WorkspaceScope) -> Html<String> {
    let Some(workspace_id) = resolve_current_workspace_id(&state) else {
        return Html("<p>Workspace unavailable</p>".to_string());
    };
    let Ok(mut conn) = state.pool.get() else {
        return Html("<p class='text-muted'>Unable to load blocks</p>".to_string());
    };

    let page: Option<DbWorkspacePage> = aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .filter(aiworkspace_pages::parent_id.is_null())
        .order(aiworkspace_pages::position.asc())
        .first(&mut conn)
        .ok();

    Html(render_blocks(page.as_ref()))
}

fn rich_text_value(value: Option<&serde_json::Value>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    if let Some(text) = value.as_str() {
        return text.to_string();
    }
    if let Some(segments) = value.get("segments").and_then(|v| v.as_array()) {
        return segments
            .iter()
            .map(|segment| segment.get("text").and_then(|v| v.as_str()).unwrap_or(""))
            .collect();
    }
    value
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn block_kind(block: &serde_json::Value) -> String {
    block
        .get("type")
        .and_then(|v| v.as_str())
        .or_else(|| block.get("block_type").and_then(|v| v.as_str()))
        .or_else(|| {
            block
                .get("content")
                .and_then(|v| v.get("type"))
                .and_then(|v| v.as_str())
        })
        .unwrap_or("text")
        .to_string()
}

fn is_text_kind(kind: &str) -> bool {
    matches!(
        kind,
        "text"
            | "paragraph"
            | "heading1"
            | "heading_1"
            | "heading2"
            | "heading_2"
            | "heading3"
            | "heading_3"
            | "quote"
            | "callout"
            | "code"
            | "toggle"
            | "bulleted_list"
            | "bulletedlist"
            | "numbered_list"
            | "numberedlist"
    )
}

fn media_url(block: &serde_json::Value) -> String {
    let content = block.get("content");
    content
        .and_then(|v| v.get("url").or_else(|| v.get("src")))
        .and_then(|v| v.as_str())
        .or_else(|| block.get("url").and_then(|v| v.as_str()))
        .or_else(|| block.get("src").and_then(|v| v.as_str()))
        .unwrap_or("")
        .to_string()
}

fn block_caption(block: &serde_json::Value) -> String {
    block
        .get("content")
        .and_then(|v| v.get("caption"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn block_text_value(block: &serde_json::Value) -> String {
    let Some(content) = block.get("content") else {
        return String::new();
    };
    if let Some(text) = content.as_str() {
        return text.to_string();
    }
    let kind = content
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("text");
    match kind {
        "text" => rich_text_value(content.get("text")),
        "callout" => rich_text_value(content.get("text")),
        "toggle" => rich_text_value(content.get("title")),
        "code" => content
            .get("code")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        "media" | "embed" => block_caption(block)
            .trim()
            .is_empty()
            .then(|| media_url(block))
            .unwrap_or_else(|| block_caption(block)),
        "checklist" => content
            .get("items")
            .and_then(|v| v.as_array())
            .map(|items| {
                items
                    .iter()
                    .map(|item| rich_text_value(item.get("text")))
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default(),
        "table" => content
            .get("rows")
            .and_then(|v| v.as_array())
            .map(|rows| format!("{} rows", rows.len()))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

pub(crate) fn render_blocks(page: Option<&DbWorkspacePage>) -> String {
    let Some(page) = page else {
        return "<div class='empty-page'><p>Select a page to start editing.</p></div>".to_string();
    };
    let blocks = page.content.as_array().cloned().unwrap_or_default();
    if blocks.is_empty() {
        return "<div class='empty-page'><p>Press <kbd>/</kbd> for commands or start typing...</p></div>"
            .to_string();
    }
    let mut html = String::from("<div class=\"blocks\">");
    for (index, block) in blocks.iter().enumerate() {
        let kind = block_kind(block);
        let escaped_kind = html_escape(&kind);
        let url = media_url(block);
        let caption = block_caption(block);
        if kind == "image" {
            html.push_str(&format!(
                "<div class=\"block block-image\" data-block-index=\"{index}\" data-block-type=\"image\"><img src=\"{src}\" alt=\"{alt}\" loading=\"lazy\" /></div>",
                src = html_escape(&url),
                alt = html_escape(&caption),
            ));
            continue;
        }
        if kind == "video" {
            html.push_str(&format!(
                "<div class=\"block block-video\" data-block-index=\"{index}\" data-block-type=\"video\"><video src=\"{src}\" controls></video></div>",
                src = html_escape(&url),
            ));
            continue;
        }
        if matches!(kind.as_str(), "file" | "embed" | "bookmark") {
            let label = if caption.trim().is_empty() {
                &url
            } else {
                &caption
            };
            html.push_str(&format!(
                "<div class=\"block block-{kind}\" data-block-index=\"{index}\" data-block-type=\"{kind}\"><a href=\"{href}\" target=\"_blank\" rel=\"noopener noreferrer\">{label}</a></div>",
                kind = escaped_kind,
                index = index,
                href = html_escape(&url),
                label = html_escape(label),
            ));
            continue;
        }
        let text = block_text_value(block);
        if is_text_kind(&kind) {
            html.push_str(&format!(
                "<div class=\"block block-{kind}\" data-block-index=\"{index}\" data-block-type=\"{kind}\" contenteditable=\"true\">{text}</div>",
                kind = escaped_kind,
                index = index,
                text = html_escape(&text),
            ));
        } else {
            html.push_str(&format!(
                "<div class=\"block block-{kind}\" data-block-index=\"{index}\" data-block-type=\"{kind}\" data-block-opaque=\"1\">{text}</div>",
                kind = escaped_kind,
                index = index,
                text = html_escape(&text),
            ));
        }
    }
    html.push_str("</div>");
    html
}

pub(crate) async fn workspace_templates(state: WorkspaceScope) -> Html<String> {
    let mut items = String::new();
    for (key, fallback, template, title) in [
        (
            "workspace-template-meeting",
            "Meeting notes",
            "meeting",
            "Meeting notes",
        ),
        (
            "workspace-template-project",
            "Project brief",
            "project",
            "Project brief",
        ),
    ] {
        let vals = serde_json::json!({"template": template, "title": title}).to_string();
        items.push_str(&format!(
            r##"<button type="button" class="btn btn-secondary workspace-template-btn" hx-ext="json-enc" hx-post="/api/ui/workspaces/current/pages" hx-swap="none" hx-vals='{vals}' hx-on::after-request="if (event.detail.successful) closeWorkspaceModal()"><span data-i18n="{key}">{fallback}</span></button>"##,
            vals = html_escape(&vals),
            key = html_escape(key),
            fallback = html_escape(fallback),
        ));
    }
    if let Ok(mut conn) = state.pool.get() {
        match list_branch_templates(&mut conn, state.branch_id) {
            Ok(list) => {
                for template in list {
                    let vals = serde_json::json!({
                        "template_id": template.id,
                        "title": template.name,
                    })
                    .to_string();
                    items.push_str(&format!(
                        r##"<button type="button" class="btn btn-secondary workspace-template-btn" hx-ext="json-enc" hx-post="/api/ui/workspaces/current/pages" hx-swap="none" hx-vals='{vals}' hx-on::after-request="if (event.detail.successful) closeWorkspaceModal()"><span>{name}</span></button>"##,
                        vals = html_escape(&vals),
                        name = html_escape(&template.name),
                    ));
                }
            }
            Err(error) => log::warn!("failed to list workspace templates: {error}"),
        }
    }
    Html(format!(
        r##"<div class="workspace-modal-card">
        <div class="invite-modal-header"><h3 data-i18n="workspace-templates">Templates</h3><button type="button" class="modal-close" onclick="closeWorkspaceModal()">&times;</button></div>
        <div class="workspace-template-list">{items}</div>
    </div>"##
    ))
}

pub(crate) async fn workspace_trash(state: WorkspaceScope) -> Result<Html<String>, StatusCode> {
    let workspace_id =
        resolve_current_workspace_id(&state).ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let mut conn = state
        .pool
        .get()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let pages = aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .filter(diesel::dsl::sql::<diesel::sql_types::Bool>(
            "properties ->> 'trashed' = 'true'",
        ))
        .select((aiworkspace_pages::id, aiworkspace_pages::title))
        .order(aiworkspace_pages::updated_at.desc())
        .load::<(Uuid, String)>(&mut conn)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut html = String::from(
        r#"<div class="workspace-modal-card"><div class="invite-modal-header"><h3 data-i18n="workspace-trash">Trash</h3><button type="button" class="modal-close" onclick="closeWorkspaceModal()">&times;</button></div>"#,
    );
    if pages.is_empty() {
        html.push_str(r#"<p data-i18n="workspace-trash-empty">Trash is empty.</p>"#);
    }
    for (id, title) in pages {
        html.push_str(&format!(
            r#"<div class="page-row"><span>{}</span><button type="button" class="btn btn-secondary btn-sm" data-restore-page="{id}" data-i18n="workspace-restore">Restore</button></div>"#,
            html_escape(&title)
        ));
    }
    html.push_str("</div>");
    Ok(Html(html))
}

pub fn configure_workspaces_ui_routes() -> Router<Arc<WorkspacesState>> {
    Router::new()
        .route("/api/ui/workspaces", get(workspace_list))
        .route("/api/ui/workspaces/cards", get(workspace_cards))
        .route("/api/ui/workspaces/count", get(workspace_count))
        .route("/api/ui/workspaces/new", get(new_workspace_form))
        .route("/api/ui/workspaces/:workspace_id", get(workspace_detail))
        .route(
            "/api/ui/workspaces/:workspace_id/pages",
            get(ui_workspace_pages).post(workspace_ui_create_page),
        )
        .route(
            "/api/ui/workspaces/:workspace_id/pages/new",
            get(new_page_form),
        )
        .route(
            "/api/ui/workspaces/:workspace_id/members",
            get(ui_workspace_members),
        )
        .route(
            "/api/ui/workspaces/:workspace_id/members/add",
            get(add_member_form),
        )
        .route(
            "/api/ui/workspaces/:workspace_id/settings",
            get(workspace_settings),
        )
        .route(
            "/api/ui/workspaces/:workspace_id/search",
            get(search_results),
        )
        .route("/api/ui/pages/:page_id", get(page_detail))
        .route("/api/ui/workspaces/current", get(workspace_current_detail))
        .route(
            "/api/ui/workspaces/current/context",
            get(workspace_current_context),
        )
        .route(
            "/api/ui/workspaces/current/org-home",
            post(workspace_current_org_home_seed),
        )
        .route(
            "/api/ui/workspaces/current/landing",
            put(workspace_current_landing_update),
        )
        .route(
            "/api/ui/workspaces/current/switcher",
            get(workspace_switcher),
        )
        .route(
            "/api/ui/workspaces/current/switch",
            post(workspace_current_switch),
        )
        .route(
            "/api/ui/workspaces/current/create",
            post(workspace_ui_create),
        )
        .route(
            "/api/ui/workspaces/current/pages",
            get(workspace_current_pages).post(workspace_current_page_create),
        )
        .route(
            "/api/ui/workspaces/current/pages/new",
            get(workspace_current_page_new),
        )
        .route(
            "/api/ui/workspaces/current/members",
            get(workspace_current_members).post(workspace_current_member_add),
        )
        .route(
            "/api/ui/workspaces/current/settings",
            get(workspace_current_settings),
        )
        .route(
            "/api/ui/workspaces/current/search",
            get(workspace_current_search),
        )
        .route("/api/ui/workspaces/commands", get(workspace_commands))
        .route(
            "/api/ui/workspaces/current/invite",
            get(workspace_current_invite),
        )
        .route(
            "/api/ui/workspaces/current/templates",
            get(workspace_templates),
        )
        .route("/api/ui/workspaces/current/trash", get(workspace_trash))
        .route(
            "/api/ui/pages/:page_id/editor",
            get(workspace_page_editor).put(workspace_page_update),
        )
        .route("/api/ui/pages/:page_id/move", put(workspace_page_move))
        .route("/api/ui/pages/current/blocks", get(pages_current_blocks))
}

pub(crate) async fn workspace_ui_create_page(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<CreatePageRequest>,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    match create_page(state, Extension(user), Path(workspace_id), Json(req)).await {
        Ok(page) => {
            let page = page.0;
            let mut response = axum::response::Html(format!(
                "<div class='page-item' data-page-id='{}'>{}</div>",
                page.id,
                html_escape(&page.title)
            ))
            .into_response();
            if let Ok(value) = axum::http::HeaderValue::from_str(&format!(
                r#"{{"pageCreated":{{"id":"{}"}}}}"#,
                page.id
            )) {
                response.headers_mut().insert("HX-Trigger", value);
            }
            response
        }
        Err(error) => {
            log::warn!("failed to create workspace page: {error}");
            error.into_response()
        }
    }
}
