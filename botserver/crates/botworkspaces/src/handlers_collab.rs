//! Page comments and version history for the Workspace app (#4790).

use super::*;
use axum::extract::Extension;
use botsecurity_auth::auth_api::AuthenticatedUser;
use diesel::prelude::*;

#[derive(Debug, Deserialize)]
pub struct ResolveCommentRequest {
    #[serde(default = "default_true")]
    pub resolved: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VersionView {
    pub id: Uuid,
    pub page_id: Uuid,
    pub version_number: i32,
    pub title: String,
    pub blocks: serde_json::Value,
    pub change_summary: Option<String>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

fn db_to_comment(row: DbWorkspaceComment) -> Comment {
    Comment {
        id: row.id,
        page_id: row.page_id,
        block_id: row.block_id,
        parent_comment_id: row.parent_comment_id,
        author_id: row.author_id,
        content: row.content,
        resolved: row.resolved,
        resolved_by: row.resolved_by,
        resolved_at: row.resolved_at,
        created_at: row.created_at,
        updated_at: row.updated_at,
    }
}

fn load_page(
    conn: &mut PgConnection,
    page_id: Uuid,
) -> Result<DbWorkspacePage, WorkspacesError> {
    aiworkspace_pages::table
        .filter(aiworkspace_pages::id.eq(page_id))
        .first(conn)
        .map_err(|_| WorkspacesError::PageNotFound)
}

pub(crate) async fn list_comments(
    state: WorkspaceScope,
    Path(page_id): Path<Uuid>,
) -> Result<Json<Vec<Comment>>, WorkspacesError> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    let page = load_page(&mut conn, page_id)?;
    let rows: Vec<DbWorkspaceComment> = aiworkspace_comments::table
        .filter(aiworkspace_comments::page_id.eq(page.id))
        .filter(aiworkspace_comments::workspace_id.eq(page.workspace_id))
        .order(aiworkspace_comments::created_at.asc())
        .load(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    Ok(Json(rows.into_iter().map(db_to_comment).collect()))
}

pub(crate) async fn create_comment(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path(page_id): Path<Uuid>,
    Json(req): Json<CreateCommentRequest>,
) -> Result<Json<Comment>, WorkspacesError> {
    let content = req.content.trim().to_string();
    if content.is_empty() {
        return Err(WorkspacesError::InvalidOperation(
            "Comment content is required".to_string(),
        ));
    }
    let user_id = actor_id(&user);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    let page = load_page(&mut conn, page_id)?;
    if page.properties.get("trashed") == Some(&serde_json::Value::Bool(true)) {
        return Err(WorkspacesError::PageNotFound);
    }
    require_page_permission(&mut conn, &page, user_id, PagePermissionType::Comment)?;

    if let Some(parent_id) = req.parent_comment_id {
        aiworkspace_comments::table
            .filter(aiworkspace_comments::id.eq(parent_id))
            .filter(aiworkspace_comments::page_id.eq(page.id))
            .select(aiworkspace_comments::id)
            .first::<Uuid>(&mut conn)
            .map_err(|_| WorkspacesError::CommentNotFound)?;
    }

    let now = Utc::now();
    let row = DbWorkspaceComment {
        id: Uuid::new_v4(),
        workspace_id: page.workspace_id,
        page_id: page.id,
        block_id: req.block_id,
        parent_comment_id: req.parent_comment_id,
        author_id: user_id,
        content,
        resolved: false,
        resolved_by: None,
        resolved_at: None,
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(aiworkspace_comments::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    Ok(Json(db_to_comment(row)))
}

pub(crate) async fn resolve_comment(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path((page_id, comment_id)): Path<(Uuid, Uuid)>,
    Json(req): Json<ResolveCommentRequest>,
) -> Result<Json<Comment>, WorkspacesError> {
    let user_id = actor_id(&user);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    let page = load_page(&mut conn, page_id)?;
    require_page_permission(&mut conn, &page, user_id, PagePermissionType::Comment)?;
    let mut row: DbWorkspaceComment = aiworkspace_comments::table
        .filter(aiworkspace_comments::id.eq(comment_id))
        .filter(aiworkspace_comments::page_id.eq(page.id))
        .first(&mut conn)
        .map_err(|_| WorkspacesError::CommentNotFound)?;
    let now = Utc::now();
    row.resolved = req.resolved;
    row.resolved_by = req.resolved.then_some(user_id);
    row.resolved_at = req.resolved.then_some(now);
    row.updated_at = now;
    diesel::update(aiworkspace_comments::table.filter(aiworkspace_comments::id.eq(comment_id)))
        .set(&row)
        .execute(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    Ok(Json(db_to_comment(row)))
}

pub(crate) async fn delete_comment(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path((page_id, comment_id)): Path<(Uuid, Uuid)>,
) -> Result<StatusCode, WorkspacesError> {
    let user_id = actor_id(&user);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    let page = load_page(&mut conn, page_id)?;
    require_page_permission(&mut conn, &page, user_id, PagePermissionType::Comment)?;
    let deleted = diesel::delete(
        aiworkspace_comments::table
            .filter(aiworkspace_comments::id.eq(comment_id))
            .filter(aiworkspace_comments::page_id.eq(page.id)),
    )
    .execute(&mut conn)
    .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    if deleted == 0 {
        return Err(WorkspacesError::CommentNotFound);
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Stores a snapshot when the page body or title actually changed.
pub(crate) fn record_page_version(
    conn: &mut PgConnection,
    page: &DbWorkspacePage,
    created_by: Uuid,
    change_summary: Option<&str>,
) -> Result<(), WorkspacesError> {
    let latest: Option<DbPageVersion> = aiworkspace_page_versions::table
        .filter(aiworkspace_page_versions::page_id.eq(page.id))
        .order(aiworkspace_page_versions::version_number.desc())
        .first(conn)
        .optional()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    if let Some(latest) = &latest {
        if latest.title == page.title && latest.content == page.content {
            return Ok(());
        }
    }
    let next_number = latest.map(|row| row.version_number + 1).unwrap_or(1);
    let version = DbPageVersion {
        id: Uuid::new_v4(),
        page_id: page.id,
        version_number: next_number,
        title: page.title.clone(),
        content: page.content.clone(),
        change_summary: change_summary.map(|value| value.to_string()),
        created_by,
        created_at: Utc::now(),
    };
    diesel::insert_into(aiworkspace_page_versions::table)
        .values(&version)
        .execute(conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    Ok(())
}

pub(crate) async fn list_page_versions(
    state: WorkspaceScope,
    Path(page_id): Path<Uuid>,
) -> Result<Json<Vec<VersionView>>, WorkspacesError> {
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    let page = load_page(&mut conn, page_id)?;
    let rows: Vec<DbPageVersion> = aiworkspace_page_versions::table
        .filter(aiworkspace_page_versions::page_id.eq(page.id))
        .order(aiworkspace_page_versions::version_number.desc())
        .load(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    Ok(Json(
        rows.into_iter()
            .map(|row| VersionView {
                id: row.id,
                page_id: row.page_id,
                version_number: row.version_number,
                title: row.title,
                blocks: row.content,
                change_summary: row.change_summary,
                created_by: row.created_by,
                created_at: row.created_at,
            })
            .collect(),
    ))
}

pub(crate) async fn restore_page_version(
    state: WorkspaceScope,
    Extension(user): Extension<AuthenticatedUser>,
    Path((page_id, version_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<serde_json::Value>, WorkspacesError> {
    let user_id = actor_id(&user);
    let mut conn = state
        .pool
        .get()
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    let mut page = load_page(&mut conn, page_id)?;
    require_page_permission(&mut conn, &page, user_id, PagePermissionType::Edit)?;
    let version: DbPageVersion = aiworkspace_page_versions::table
        .filter(aiworkspace_page_versions::id.eq(version_id))
        .filter(aiworkspace_page_versions::page_id.eq(page.id))
        .first(&mut conn)
        .map_err(|_| WorkspacesError::VersionNotFound)?;
    page.title = version.title;
    page.content = version.content;
    page.updated_at = Utc::now();
    page.last_edited_by = Some(user_id);
    diesel::update(aiworkspace_pages::table.filter(aiworkspace_pages::id.eq(page.id)))
        .set((
            aiworkspace_pages::title.eq(page.title.clone()),
            aiworkspace_pages::content.eq(page.content.clone()),
            aiworkspace_pages::updated_at.eq(page.updated_at),
            aiworkspace_pages::last_edited_by.eq(Some(user_id)),
        ))
        .execute(&mut conn)
        .map_err(|e| WorkspacesError::DbError(e.to_string()))?;
    record_page_version(
        &mut conn,
        &page,
        user_id,
        Some(&format!("Restored version {}", version.version_number)),
    )?;
    Ok(Json(serde_json::json!({ "ok": true, "restored": version.version_number })))
}
