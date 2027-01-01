use super::*;
use axum::extract::Extension;
use botsecurity_auth::auth_api::{AuthenticatedUser, Role};

pub(crate) async fn list_workspaces(
    state: WorkspaceScope,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<Workspace>>, WorkspacesError> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    let branch_id = state.branch_id;
    let limit = query.limit.unwrap_or(50);
    let offset = query.offset.unwrap_or(0);

    let mut q = aiworkspaces::table
        .filter(aiworkspaces::branch_id.eq(branch_id))
        .into_boxed();

    if let Some(search) = &query.search {
        let pattern = format!("%{search}%");
        q = q.filter(
            aiworkspaces::name
                .ilike(pattern.clone())
                .or(aiworkspaces::description.ilike(pattern)),
        );
    }

    let db_workspaces: Vec<DbWorkspace> = q
        .order(aiworkspaces::updated_at.desc())
        .limit(limit)
        .offset(offset)
        .load(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    let mut result = Vec::with_capacity(db_workspaces.len());
    for ws in db_workspaces {
        let db_members: Vec<DbWorkspaceMember> = aiworkspace_members::table
            .filter(aiworkspace_members::workspace_id.eq(ws.id))
            .load(&mut conn)
            .unwrap_or_else(|_| Vec::new());

        let members: Vec<WorkspaceMember> = db_members
            .into_iter()
            .map(|m| WorkspaceMember {
                user_id: m.user_id,
                role: WorkspaceRole::from_label(&m.role),
                joined_at: m.joined_at,
                invited_by: m.invited_by,
            })
            .collect();

        let root_pages: Vec<Uuid> = aiworkspace_pages::table
            .filter(aiworkspace_pages::workspace_id.eq(ws.id))
            .filter(aiworkspace_pages::parent_id.is_null())
            .select(aiworkspace_pages::id)
            .order(aiworkspace_pages::position.asc())
            .load(&mut conn)
            .unwrap_or_else(|_| Vec::new());

        result.push(db_to_workspace(ws, members, root_pages));
    }

    Ok(Json(result))
}

fn workspace_write_error(error: diesel::result::Error, step: &str) -> WorkspacesError {
    log::warn!("create_workspace {step} failed: {error}");
    if let diesel::result::Error::DatabaseError(kind, _) = &error {
        match kind {
            diesel::result::DatabaseErrorKind::UniqueViolation => {
                return WorkspacesError::InvalidOperation(
                    "Workspace conflicts with an existing workspace".to_string(),
                );
            }
            diesel::result::DatabaseErrorKind::ForeignKeyViolation => {
                return WorkspacesError::InvalidOperation(
                    "Workspace context is not available for this branch".to_string(),
                );
            }
            _ => {}
        }
    }
    WorkspacesError::DbError(error.to_string())
}

pub(crate) async fn create_workspace(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Json(req): Json<CreateWorkspaceRequest>,
) -> Result<Json<Workspace>, WorkspacesError> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(WorkspacesError::InvalidOperation(
            "Workspace name is required".to_string(),
        ));
    }
    if name.chars().count() > 255 {
        return Err(WorkspacesError::InvalidOperation(
            "Workspace name is too long".to_string(),
        ));
    }

    let branch_id = state.branch_id;
    let id = Uuid::new_v4();
    let now = Utc::now();
    let user_id = if user.roles.contains(&Role::Anonymous) {
        Uuid::nil()
    } else {
        user.user_id
    };

    let settings = WorkspaceSettings::default();
    let settings_json = serde_json::to_value(&settings).unwrap_or_else(|_| serde_json::json!({}));

    let (org_id, bot_id) = botschema::bots::table
        .filter(botschema::bots::branch_id.eq(branch_id))
        .select((botschema::bots::org_id, botschema::bots::id))
        .first::<(Uuid, Uuid)>(&mut conn)
        .optional()
        .map_err(|e| workspace_write_error(e, "context lookup"))?
        .unwrap_or((Uuid::nil(), Uuid::nil()));
    let db_workspace = DbWorkspace {
        id,
        org_id,
        bot_id,
        name,
        description: req.description,
        icon_type: None,
        icon_value: None,
        cover_image: None,
        settings: settings_json,
        created_by: user_id,
        created_at: now,
        updated_at: now,
        branch_id,
    };

    let member = DbWorkspaceMember {
        id: Uuid::new_v4(),
        workspace_id: id,
        user_id,
        role: WorkspaceRole::Owner.as_str().to_string(),
        invited_by: None,
        joined_at: now,
    };

    // Workspace, owner membership and Organization Home are one transaction:
    // a failure rolls back the workspace row instead of leaving an orphan.
    let workspace = conn.transaction::<Workspace, WorkspacesError, _>(|conn| {
        diesel::insert_into(aiworkspaces::table)
            .values(&db_workspace)
            .execute(conn)
            .map_err(|e| workspace_write_error(e, "workspace insert"))?;

        diesel::insert_into(aiworkspace_members::table)
            .values(&member)
            .execute(conn)
            .map_err(|e| workspace_write_error(e, "owner member insert"))?;

        seed_organization_home_in_tx(conn, id, user_id).map_err(|error| {
            log::warn!("failed to seed Organization Home for new workspace {id}: {error}");
            error
        })?;

        let root_pages: Vec<Uuid> = aiworkspace_pages::table
            .filter(aiworkspace_pages::workspace_id.eq(id))
            .filter(aiworkspace_pages::parent_id.is_null())
            .select(aiworkspace_pages::id)
            .order(aiworkspace_pages::position.asc())
            .load(conn)
            .map_err(|e| workspace_write_error(e, "root page load"))?;

        let members = vec![WorkspaceMember {
            user_id,
            role: WorkspaceRole::Owner,
            joined_at: now,
            invited_by: None,
        }];
        Ok(db_to_workspace(db_workspace, members, root_pages))
    })?;

    Ok(Json(workspace))
}

pub(crate) async fn get_workspace(
    state: WorkspaceScope,
    Path(workspace_id): Path<Uuid>,
) -> Result<Json<Workspace>, WorkspacesError> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    let db_workspace: DbWorkspace = aiworkspaces::table
        .filter(aiworkspaces::id.eq(workspace_id))
        .first(&mut conn)
        .map_err(|_| WorkspacesError::WorkspaceNotFound)?;

    let db_members: Vec<DbWorkspaceMember> = aiworkspace_members::table
        .filter(aiworkspace_members::workspace_id.eq(workspace_id))
        .load(&mut conn)
        .unwrap_or_else(|_| Vec::new());

    let members: Vec<WorkspaceMember> = db_members
        .into_iter()
        .map(|m| WorkspaceMember {
            user_id: m.user_id,
            role: WorkspaceRole::from_label(&m.role),
            joined_at: m.joined_at,
            invited_by: m.invited_by,
        })
        .collect();

    let root_pages: Vec<Uuid> = aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .filter(aiworkspace_pages::parent_id.is_null())
        .select(aiworkspace_pages::id)
        .order(aiworkspace_pages::position.asc())
        .load(&mut conn)
        .unwrap_or_else(|_| Vec::new());

    let workspace = db_to_workspace(db_workspace, members, root_pages);
    Ok(Json(workspace))
}

pub(crate) async fn update_workspace(
    state: WorkspaceScope,
    Path(workspace_id): Path<Uuid>,
    Json(req): Json<UpdateWorkspaceRequest>,
) -> Result<Json<Workspace>, WorkspacesError> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    let mut db_workspace: DbWorkspace = aiworkspaces::table
        .filter(aiworkspaces::id.eq(workspace_id))
        .first(&mut conn)
        .map_err(|_| WorkspacesError::WorkspaceNotFound)?;

    if let Some(name) = req.name {
        db_workspace.name = name;
    }
    if let Some(desc) = req.description {
        db_workspace.description = Some(desc);
    }
    if let Some(icon) = req.icon {
        db_workspace.icon_type = Some(icon.icon_type.as_str().to_string());
        db_workspace.icon_value = Some(icon.value);
    }
    db_workspace.updated_at = Utc::now();

    diesel::update(aiworkspaces::table.filter(aiworkspaces::id.eq(workspace_id)))
        .set(&db_workspace)
        .execute(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    let db_members: Vec<DbWorkspaceMember> = aiworkspace_members::table
        .filter(aiworkspace_members::workspace_id.eq(workspace_id))
        .load(&mut conn)
        .unwrap_or_else(|_| Vec::new());

    let members: Vec<WorkspaceMember> = db_members
        .into_iter()
        .map(|m| WorkspaceMember {
            user_id: m.user_id,
            role: WorkspaceRole::from_label(&m.role),
            joined_at: m.joined_at,
            invited_by: m.invited_by,
        })
        .collect();

    let root_pages: Vec<Uuid> = aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .filter(aiworkspace_pages::parent_id.is_null())
        .select(aiworkspace_pages::id)
        .order(aiworkspace_pages::position.asc())
        .load(&mut conn)
        .unwrap_or_else(|_| Vec::new());

    let workspace = db_to_workspace(db_workspace, members, root_pages);
    Ok(Json(workspace))
}

pub(crate) async fn delete_workspace(
    state: WorkspaceScope,
    Path(workspace_id): Path<Uuid>,
) -> Result<StatusCode, WorkspacesError> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    if let Err(e) = diesel::delete(
        aiworkspace_comments::table.filter(aiworkspace_comments::workspace_id.eq(workspace_id)),
    )
    .execute(&mut conn)
    {
        log::warn!("failed to delete workspace comments: {e}");
    }

    let page_ids: Vec<Uuid> = aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .select(aiworkspace_pages::id)
        .load(&mut conn)
        .unwrap_or_else(|_| Vec::new());

    if !page_ids.is_empty() {
        if let Err(e) = diesel::delete(
            aiworkspace_page_versions::table
                .filter(aiworkspace_page_versions::page_id.eq_any(&page_ids)),
        )
        .execute(&mut conn)
        {
            log::warn!("failed to delete workspace page versions: {e}");
        }
    }

    if let Err(e) = diesel::delete(
        aiworkspace_pages::table.filter(aiworkspace_pages::workspace_id.eq(workspace_id)),
    )
    .execute(&mut conn)
    {
        log::warn!("failed to delete workspace pages: {e}");
    }

    if let Err(e) = diesel::delete(
        aiworkspace_members::table.filter(aiworkspace_members::workspace_id.eq(workspace_id)),
    )
    .execute(&mut conn)
    {
        log::warn!("failed to delete workspace members: {e}");
    }

    let deleted = diesel::delete(aiworkspaces::table.filter(aiworkspaces::id.eq(workspace_id)))
        .execute(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    if deleted > 0 {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(WorkspacesError::WorkspaceNotFound)
    }
}

pub(crate) async fn list_pages(
    state: WorkspaceScope,
    Path(workspace_id): Path<Uuid>,
) -> Result<Json<Vec<PageTreeNode>>, WorkspacesError> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    let db_pages: Vec<DbWorkspacePage> = aiworkspace_pages::table
        .filter(aiworkspace_pages::workspace_id.eq(workspace_id))
        .order(aiworkspace_pages::position.asc())
        .load(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;

    fn build_tree(pages: &[DbWorkspacePage], parent_id: Option<Uuid>) -> Vec<PageTreeNode> {
        pages
            .iter()
            .filter(|p| p.parent_id == parent_id)
            .map(|p| {
                let icon = match (&p.icon_type, &p.icon_value) {
                    (Some(t), Some(v)) => Some(WorkspaceIcon {
                        icon_type: IconType::from_label(t),
                        value: v.clone(),
                    }),
                    _ => None,
                };
                let children = build_tree(pages, Some(p.id));
                PageTreeNode {
                    id: p.id,
                    title: p.title.clone(),
                    icon,
                    has_children: !children.is_empty(),
                    children,
                }
            })
            .collect()
    }

    let tree = build_tree(&db_pages, None);
    Ok(Json(tree))
}
