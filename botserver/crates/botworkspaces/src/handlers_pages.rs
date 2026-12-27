use super::*;
use axum::extract::Extension;
use botsecurity_auth::auth_api::{AuthenticatedUser, Role};

pub(crate) async fn create_page(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<CreatePageRequest>,
) -> Result<Json<Page>, WorkspacesError> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    let user_id = actor_id(&user);

    let workspace: DbWorkspace = aiworkspaces::table
        .filter(aiworkspaces::id.eq(workspace_id))
        .filter(aiworkspaces::branch_id.eq(state.branch_id))
        .first(&mut conn)
        .map_err(|_| WorkspacesError::WorkspaceNotFound)?;
    require_workspace_permission(
        &mut conn,
        &workspace,
        user_id,
        PagePermissionType::Edit,
    )?;

    if let Some(parent_id) = req.parent_id {
        aiworkspace_pages::table
            .filter(aiworkspace_pages::id.eq(parent_id))
            .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
            .select(aiworkspace_pages::id)
            .first::<Uuid>(&mut conn)
            .map_err(|_| WorkspacesError::PageNotFound)?;
    }

    let now = Utc::now();
    let title = req.title.trim().to_string();
    let title = if title.is_empty() {
        "Untitled".to_string()
    } else {
        title
    };
    let id = Uuid::new_v4();

    let mut template_id = None;
    let content = if let Some(requested_template) = req.template_id {
        if let Some(template) =
            load_branch_template(&mut conn, state.branch_id, requested_template)?
        {
            touch_template_usage(&mut conn, state.branch_id, template.id)?;
            template_id = Some(template.id);
            template.content
        } else {
            let template_page: DbWorkspacePage = aiworkspace_pages::table
                .filter(aiworkspace_pages::id.eq(requested_template))
                .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
                .filter(aiworkspace_pages::is_template.eq(true))
                .first(&mut conn)
                .map_err(|_| WorkspacesError::InvalidOperation("Template not found".to_string()))?;
            template_id = Some(template_page.id);
            template_page.content
        }
    } else if let Some(starter) = req.template {
        starter.blocks()
    } else {
        serde_json::json!([])
    };

    let max_position: Option<i32> = aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .filter(aiworkspace_pages::parent_id.is_not_distinct_from(req.parent_id))
        .select(diesel::dsl::max(aiworkspace_pages::position))
        .first(&mut conn)
        .ok()
        .flatten();

    let db_page = DbWorkspacePage {
        id,
        workspace_id,
        parent_id: req.parent_id,
        title,
        icon_type: None,
        icon_value: None,
        cover_image: None,
        content,
        properties: serde_json::json!({}),
        is_template: false,
        template_id,
        is_public: false,
        public_edit: false,
        position: max_position.unwrap_or(0) + 1,
        created_by: user_id,
        last_edited_by: Some(user_id),
        created_at: now,
        updated_at: now,
    };

    diesel::insert_into(aiworkspace_pages::table)
        .values(&db_page)
        .execute(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    let _ = record_page_version(&mut conn, &db_page, user_id, Some("Created page"));

    let page = db_to_page(db_page, vec![]);
    Ok(Json(page))
}

pub(crate) async fn get_page(
    state: WorkspaceScope,
    Path(page_id): Path<Uuid>,
) -> Result<Json<Page>, WorkspacesError> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    let db_page: DbWorkspacePage = aiworkspace_pages::table
        .filter(aiworkspace_pages::id.eq(page_id))
        .first(&mut conn)
        .map_err(|_| WorkspacesError::PageNotFound)?;

    let children: Vec<Uuid> = aiworkspace_pages::table
        .filter(aiworkspace_pages::parent_id.eq(page_id))
        .filter(aiworkspace_pages::workspace_id.eq(db_page.workspace_id))
        .select(aiworkspace_pages::id)
        .order(aiworkspace_pages::position.asc())
        .load(&mut conn)
        .unwrap_or_else(|_| Vec::new());

    let page = db_to_page(db_page, children);
    Ok(Json(page))
}

pub(crate) async fn update_page(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path(page_id): Path<Uuid>,
    Json(req): Json<UpdatePageRequest>,
) -> Result<Json<Page>, WorkspacesError> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    let user_id = actor_id(&user);

    let mut db_page: DbWorkspacePage = aiworkspace_pages::table
        .filter(aiworkspace_pages::id.eq(page_id))
        .first(&mut conn)
        .map_err(|_| WorkspacesError::PageNotFound)?;
    require_page_permission(&mut conn, &db_page, user_id, PagePermissionType::Edit)?;

    if let Some(title) = req.title {
        db_page.title = title;
    }
    if let Some(icon) = req.icon {
        db_page.icon_type = Some(icon.icon_type.as_str().to_string());
        db_page.icon_value = Some(icon.value);
    }
    if let Some(blocks) = req.blocks {
        db_page.content = serde_json::to_value(&blocks).unwrap_or_else(|_| serde_json::json!([]));
    }
    db_page.updated_at = Utc::now();
    db_page.last_edited_by = Some(user_id);

    diesel::update(aiworkspace_pages::table.filter(aiworkspace_pages::id.eq(page_id)))
        .set(&db_page)
        .execute(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    let _ = record_page_version(&mut conn, &db_page, user_id, Some("Updated page"));

    let children: Vec<Uuid> = aiworkspace_pages::table
        .filter(aiworkspace_pages::parent_id.eq(page_id))
        .filter(aiworkspace_pages::workspace_id.eq(db_page.workspace_id))
        .select(aiworkspace_pages::id)
        .order(aiworkspace_pages::position.asc())
        .load(&mut conn)
        .unwrap_or_else(|_| Vec::new());

    let page = db_to_page(db_page, children);
    Ok(Json(page))
}

pub(crate) async fn delete_page(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path(page_id): Path<Uuid>,
    headers: axum::http::HeaderMap,
) -> Result<axum::response::Response, WorkspacesError> {
    use axum::response::IntoResponse;

    if user.roles.contains(&Role::Anonymous) {
        return Err(WorkspacesError::PermissionDenied);
    }

    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    let workspace_id = conn
        .transaction::<Uuid, WorkspacesError, _>(|conn| {
            let page: DbWorkspacePage = aiworkspace_pages::table
                .filter(aiworkspace_pages::id.eq(page_id))
                .for_update()
                .first(conn).optional().map_err(|e| WorkspacesError::DbError(e.to_string()))?
                .ok_or(WorkspacesError::PageNotFound)?;
            let workspace: DbWorkspace = aiworkspaces::table
                .filter(aiworkspaces::id.eq(page.workspace_id))
                .first(conn).optional().map_err(|e| WorkspacesError::DbError(e.to_string()))?
                .ok_or(WorkspacesError::WorkspaceNotFound)?;

            if workspace.branch_id != state.branch_id {
                return Err(WorkspacesError::PermissionDenied);
            }
            if let Some(claimed_branch) = scope::branch_from_jwt(&headers, conn) {
                if workspace.branch_id != claimed_branch {
                    return Err(WorkspacesError::PermissionDenied);
                }
            }

            let member_role: Option<String> = aiworkspace_members::table
                .filter(aiworkspace_members::workspace_id.eq(workspace.id))
                .filter(aiworkspace_members::user_id.eq(user.user_id))
                .select(aiworkspace_members::role)
                .first::<String>(conn).optional().map_err(|e| WorkspacesError::DbError(e.to_string()))?;
            let role = match member_role {
                Some(label) => WorkspaceRole::from_label(&label),
                None if workspace.created_by == user.user_id => WorkspaceRole::Owner,
                None => return Err(WorkspacesError::PermissionDenied),
            };
            let permission_page = db_to_page(page.clone(), Vec::new());
            if !check_page_permission(&permission_page, user.user_id, role, PagePermissionType::Delete) {
                return Err(WorkspacesError::PermissionDenied);
            }

            let cross_workspace_children: i64 = aiworkspace_pages::table
                .filter(aiworkspace_pages::parent_id.eq(page_id))
                .filter(aiworkspace_pages::workspace_id.ne(workspace.id))
                .count().get_result(conn).map_err(|e| WorkspacesError::DbError(e.to_string()))?;
            if cross_workspace_children > 0 {
                return Err(WorkspacesError::InvalidOperation("Page deletion crosses workspace boundary".to_string()));
            }
            let child_ids: Vec<Uuid> = aiworkspace_pages::table
                .filter(aiworkspace_pages::workspace_id.eq(workspace.id))
                .filter(aiworkspace_pages::parent_id.eq(page_id))
                .select(aiworkspace_pages::id)
                .load(conn).map_err(|e| WorkspacesError::DbError(e.to_string()))?;
            if !child_ids.is_empty() {
                let grandchild_count: i64 = aiworkspace_pages::table
                    .filter(aiworkspace_pages::parent_id.eq_any(&child_ids))
                    .count().get_result(conn).map_err(|e| WorkspacesError::DbError(e.to_string()))?;
                if grandchild_count > 0 {
                    return Err(WorkspacesError::InvalidOperation("Cannot delete a page with nested subpages".to_string()));
                }
            }

            let mut affected_page_ids = child_ids.clone();
            affected_page_ids.push(page_id);
            diesel::delete(
                aiworkspace_comments::table
                    .filter(aiworkspace_comments::workspace_id.eq(workspace.id))
                    .filter(aiworkspace_comments::page_id.eq_any(&affected_page_ids)),
            ).execute(conn).map_err(|e| WorkspacesError::DbError(e.to_string()))?;
            diesel::delete(
                aiworkspace_page_versions::table
                    .filter(aiworkspace_page_versions::page_id.eq_any(&affected_page_ids)),
            ).execute(conn).map_err(|e| WorkspacesError::DbError(e.to_string()))?;
            if !child_ids.is_empty() {
                diesel::delete(
                    aiworkspace_pages::table
                        .filter(aiworkspace_pages::workspace_id.eq(workspace.id))
                        .filter(aiworkspace_pages::id.eq_any(&child_ids)),
                ).execute(conn).map_err(|e| WorkspacesError::DbError(e.to_string()))?;
            }
            let deleted = diesel::delete(
                aiworkspace_pages::table
                    .filter(aiworkspace_pages::workspace_id.eq(workspace.id))
                    .filter(aiworkspace_pages::id.eq(page_id)),
            ).execute(conn).map_err(|e| WorkspacesError::DbError(e.to_string()))?;
            if deleted != 1 {
                return Err(WorkspacesError::PageNotFound);
            }
            Ok(workspace.id)
        })?;

    let mut response = StatusCode::NO_CONTENT.into_response();
    let trigger = serde_json::json!({
        "pageDeleted": { "id": page_id, "workspaceId": workspace_id }
    });
    if let Ok(value) = axum::http::HeaderValue::from_str(&trigger.to_string()) {
        response.headers_mut().insert("HX-Trigger", value);
    }
    Ok(response)
}

pub(crate) async fn add_member(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<AddMemberRequest>,
) -> Result<StatusCode, WorkspacesError> {
    if req.role == WorkspaceRole::Owner {
        return Err(WorkspacesError::InvalidOperation(
            "Cannot assign owner role".to_string(),
        ));
    }
    let actor = actor_id(&user);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    let workspace: DbWorkspace = aiworkspaces::table
        .filter(aiworkspaces::id.eq(workspace_id))
        .filter(aiworkspaces::branch_id.eq(state.branch_id))
        .first(&mut conn)
        .map_err(|_| WorkspacesError::WorkspaceNotFound)?;
    require_workspace_permission(&mut conn, &workspace, actor, PagePermissionType::Share)?;

    let existing: Option<DbWorkspaceMember> = aiworkspace_members::table
        .filter(aiworkspace_members::workspace_id.eq(workspace_id))
        .filter(aiworkspace_members::user_id.eq(req.user_id))
        .first(&mut conn)
        .optional()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    if existing.is_some() {
        return Err(WorkspacesError::MemberAlreadyExists);
    }

    let now = Utc::now();
    let member = DbWorkspaceMember {
        id: Uuid::new_v4(),
        workspace_id,
        user_id: req.user_id,
        role: req.role.as_str().to_string(),
        invited_by: Some(actor),
        joined_at: now,
    };

    diesel::insert_into(aiworkspace_members::table)
        .values(&member)
        .execute(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    Ok(StatusCode::CREATED)
}

pub(crate) async fn remove_member(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path((workspace_id, user_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, WorkspacesError> {
    let actor = actor_id(&user);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    let workspace: DbWorkspace = aiworkspaces::table
        .filter(aiworkspaces::id.eq(workspace_id))
        .filter(aiworkspaces::branch_id.eq(state.branch_id))
        .first(&mut conn)
        .map_err(|_| WorkspacesError::WorkspaceNotFound)?;
    require_workspace_permission(&mut conn, &workspace, actor, PagePermissionType::Share)?;

    let owner_count: i64 = aiworkspace_members::table
        .filter(aiworkspace_members::workspace_id.eq(workspace_id))
        .filter(aiworkspace_members::role.eq("owner"))
        .count()
        .get_result(&mut conn)
        .unwrap_or(0);

    let member: Option<DbWorkspaceMember> = aiworkspace_members::table
        .filter(aiworkspace_members::workspace_id.eq(workspace_id))
        .filter(aiworkspace_members::user_id.eq(user_id))
        .first(&mut conn)
        .optional()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    if let Some(m) = member {
        if m.role == "owner" && owner_count <= 1 {
            return Err(WorkspacesError::CannotRemoveLastOwner);
        }
    } else {
        return Err(WorkspacesError::MemberNotFound);
    }

    diesel::delete(
        aiworkspace_members::table
            .filter(aiworkspace_members::workspace_id.eq(workspace_id))
            .filter(aiworkspace_members::user_id.eq(user_id)),
    )
    .execute(&mut conn)
    .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn search_pages(
    state: WorkspaceScope,
    Path(workspace_id): Path<Uuid>,
    Query(params): Query<SearchQuery>,
) -> Result<Json<Vec<PageSearchResult>>, WorkspacesError> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    let query = params.q.unwrap_or_default().trim().to_string();
    if query.is_empty() {
        return Ok(Json(vec![]));
    }

    let db_pages: Vec<DbWorkspacePage> = aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .filter(aiworkspace_pages::is_template.eq(false))
        .order(aiworkspace_pages::updated_at.desc())
        .load(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    let results: Vec<PageSearchResult> = db_pages
        .into_iter()
        .filter(|p| {
            p.properties.get("trashed") != Some(&serde_json::Value::Bool(true))
                && matches_query(&p.title, &p.content, &query)
        })
        .take(20)
        .map(|p| {
            let icon = match (&p.icon_type, &p.icon_value) {
                (Some(t), Some(v)) => Some(WorkspaceIcon {
                    icon_type: IconType::from_label(t),
                    value: v.clone(),
                }),
                _ => None,
            };
            let snippet = snippet_for(&p.title, &p.content, &query);
            PageSearchResult {
                page_id: p.id,
                title: p.title,
                icon,
                snippet,
                updated_at: p.updated_at,
            }
        })
        .collect();

    Ok(Json(results))
}

pub(crate) async fn get_slash_commands_handler(
    _state: WorkspaceScope,
) -> Json<Vec<SlashCommand>> {
    Json(vec![
        SlashCommand {
            id: "paragraph".to_string(),
            name: "Text".to_string(),
            description: "Plain text paragraph".to_string(),
            icon: "type".to_string(),
            category: SlashCommandCategory::General,
            keywords: vec!["text".to_string(), "paragraph".to_string()],
        },
        SlashCommand {
            id: "heading1".to_string(),
            name: "Heading 1".to_string(),
            description: "Large section heading".to_string(),
            icon: "heading-1".to_string(),
            category: SlashCommandCategory::General,
            keywords: vec!["h1".to_string(), "heading".to_string()],
        },
        SlashCommand {
            id: "heading2".to_string(),
            name: "Heading 2".to_string(),
            description: "Medium section heading".to_string(),
            icon: "heading-2".to_string(),
            category: SlashCommandCategory::General,
            keywords: vec!["h2".to_string(), "heading".to_string()],
        },
        SlashCommand {
            id: "bulleted_list".to_string(),
            name: "Bulleted list".to_string(),
            description: "Create a bulleted list".to_string(),
            icon: "list".to_string(),
            category: SlashCommandCategory::General,
            keywords: vec!["bullet".to_string(), "list".to_string()],
        },
        SlashCommand {
            id: "numbered_list".to_string(),
            name: "Numbered list".to_string(),
            description: "Create a numbered list".to_string(),
            icon: "list-ordered".to_string(),
            category: SlashCommandCategory::General,
            keywords: vec!["number".to_string(), "list".to_string()],
        },
        SlashCommand {
            id: "checklist".to_string(),
            name: "Checklist".to_string(),
            description: "Create a checklist".to_string(),
            icon: "check-square".to_string(),
            category: SlashCommandCategory::General,
            keywords: vec!["todo".to_string(), "checkbox".to_string()],
        },
        SlashCommand {
            id: "code".to_string(),
            name: "Code".to_string(),
            description: "Create a code block".to_string(),
            icon: "code".to_string(),
            category: SlashCommandCategory::General,
            keywords: vec!["code".to_string(), "snippet".to_string()],
        },
        SlashCommand {
            id: "image".to_string(),
            name: "Image".to_string(),
            description: "Upload or embed an image".to_string(),
            icon: "image".to_string(),
            category: SlashCommandCategory::Media,
            keywords: vec!["image".to_string(), "picture".to_string()],
        },
    ])
}

