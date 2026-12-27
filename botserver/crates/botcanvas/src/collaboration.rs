use super::*;
use crate::auth::CanvasUser;
use crate::tenant_scope::{
    authorization_error, authorize_canvas_action, load_canvas_grants, load_scoped_canvas,
    CanvasAction, CanvasApiError,
};

fn internal(context: &str, error: impl std::fmt::Display) -> CanvasApiError {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("{context}: {error}"))
}

pub(crate) async fn list_collaborators(
    State(state): State<Arc<CanvasState>>,
    Path(canvas_id): Path<Uuid>,
    caller: CanvasUser,
) -> Result<Json<Vec<DbCanvasCollaborator>>, CanvasApiError> {
    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    let mut conn = state.pool.get().map_err(|e| internal("DB error", e))?;
    let canvas = load_scoped_canvas(&mut conn, canvas_id, org_id, bot_id)?;
    authorize_canvas_action(
        Some(&canvas),
        CanvasAction::ListCollaborators,
        caller.user_id,
        &[],
        org_id,
        bot_id,
    )
    .map_err(authorization_error)?;

    let collaborators = canvas_collaborators::table
        .filter(canvas_collaborators::canvas_id.eq(canvas_id))
        .load(&mut conn)
        .map_err(|e| internal("Query error", e))?;

    Ok(Json(collaborators))
}

pub(crate) async fn add_collaborator(
    State(state): State<Arc<CanvasState>>,
    Path(canvas_id): Path<Uuid>,
    caller: CanvasUser,
    Json(req): Json<AddCollaboratorRequest>,
) -> Result<Json<DbCanvasCollaborator>, CanvasApiError> {
    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    let mut conn = state.pool.get().map_err(|e| internal("DB error", e))?;
    let canvas = load_scoped_canvas(&mut conn, canvas_id, org_id, bot_id)?;
    let grants = load_canvas_grants(&mut conn, canvas_id)?;
    authorize_canvas_action(
        Some(&canvas),
        CanvasAction::AddCollaborator,
        caller.user_id,
        &grants,
        org_id,
        bot_id,
    )
    .map_err(authorization_error)?;

    // The caller is the verified principal (authorization above), while the
    // grantee is the explicitly requested user. A nil grantee is refused so a
    // malformed body can never create a dangling grant.
    if req.user_id.is_nil() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Collaborator user id is required".to_string(),
        ));
    }
    let grantee_id = req.user_id;
    let permission = match req
        .permission
        .as_deref()
        .map(str::trim)
        .map(|value| value.to_ascii_lowercase())
    {
        Some(value)
            if matches!(
                value.as_str(),
                "view" | "commenter" | "edit" | "editor" | "owner"
            ) =>
        {
            value
        }
        Some(value) if value.is_empty() => "view".to_string(),
        Some(_) => {
            return Err((
                StatusCode::BAD_REQUEST,
                "Collaborator permission must be view, edit or owner".to_string(),
            ));
        }
        None => "view".to_string(),
    };
    let now = Utc::now();
    let collaborator_id = Uuid::new_v4();

    diesel::insert_into(canvas_collaborators::table)
        .values(DbCanvasCollaborator {
            id: collaborator_id,
            canvas_id,
            user_id: grantee_id,
            permission: permission.clone(),
            added_by: Some(caller.user_id),
            added_at: now,
        })
        .on_conflict((
            canvas_collaborators::canvas_id,
            canvas_collaborators::user_id,
        ))
        .do_update()
        .set((
            canvas_collaborators::permission.eq(&permission),
            canvas_collaborators::added_by.eq(Some(caller.user_id)),
            canvas_collaborators::added_at.eq(now),
        ))
        .execute(&mut conn)
        .map_err(|e| internal("Insert error", e))?;

    let stored = canvas_collaborators::table
        .filter(canvas_collaborators::canvas_id.eq(canvas_id))
        .filter(canvas_collaborators::user_id.eq(grantee_id))
        .first::<DbCanvasCollaborator>(&mut conn)
        .map_err(|e| internal("Query error", e))?;

    Ok(Json(stored))
}

pub(crate) async fn remove_collaborator(
    State(state): State<Arc<CanvasState>>,
    Path((canvas_id, user_id)): Path<(Uuid, Uuid)>,
    caller: CanvasUser,
) -> Result<StatusCode, CanvasApiError> {
    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    let mut conn = state.pool.get().map_err(|e| internal("DB error", e))?;
    let canvas = load_scoped_canvas(&mut conn, canvas_id, org_id, bot_id)?;
    let grants = load_canvas_grants(&mut conn, canvas_id)?;
    authorize_canvas_action(
        Some(&canvas),
        CanvasAction::RemoveCollaborator,
        caller.user_id,
        &grants,
        org_id,
        bot_id,
    )
    .map_err(authorization_error)?;

    let deleted = diesel::delete(
        canvas_collaborators::table
            .filter(canvas_collaborators::canvas_id.eq(canvas_id))
            .filter(canvas_collaborators::user_id.eq(user_id)),
    )
    .execute(&mut conn)
    .map_err(|e| internal("Delete error", e))?;

    if deleted > 0 {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((StatusCode::NOT_FOUND, "Collaborator not found".to_string()))
    }
}

pub(crate) async fn list_comments(
    State(state): State<Arc<CanvasState>>,
    Path(canvas_id): Path<Uuid>,
    caller: CanvasUser,
) -> Result<Json<Vec<DbCanvasComment>>, CanvasApiError> {
    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    let mut conn = state.pool.get().map_err(|e| internal("DB error", e))?;
    let canvas = load_scoped_canvas(&mut conn, canvas_id, org_id, bot_id)?;
    authorize_canvas_action(
        Some(&canvas),
        CanvasAction::ListComments,
        caller.user_id,
        &[],
        org_id,
        bot_id,
    )
    .map_err(authorization_error)?;

    let comments = canvas_comments::table
        .filter(canvas_comments::canvas_id.eq(canvas_id))
        .order(canvas_comments::created_at.asc())
        .load(&mut conn)
        .map_err(|e| internal("Query error", e))?;

    Ok(Json(comments))
}

pub(crate) async fn create_comment(
    State(state): State<Arc<CanvasState>>,
    Path(canvas_id): Path<Uuid>,
    caller: CanvasUser,
    Json(req): Json<CreateCommentRequest>,
) -> Result<Json<DbCanvasComment>, CanvasApiError> {
    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    let mut conn = state.pool.get().map_err(|e| internal("DB error", e))?;
    let canvas = load_scoped_canvas(&mut conn, canvas_id, org_id, bot_id)?;
    let grants = load_canvas_grants(&mut conn, canvas_id)?;
    authorize_canvas_action(
        Some(&canvas),
        CanvasAction::CreateComment,
        caller.user_id,
        &grants,
        org_id,
        bot_id,
    )
    .map_err(authorization_error)?;

    let content = req.content.trim();
    if content.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Comment content is required".to_string(),
        ));
    }
    if let Some(element_id) = req.element_id {
        let element_exists: i64 = canvas_elements::table
            .filter(canvas_elements::id.eq(element_id))
            .filter(canvas_elements::canvas_id.eq(canvas_id))
            .count()
            .get_result(&mut conn)
            .map_err(|e| internal("Query error", e))?;
        if element_exists == 0 {
            return Err((
                StatusCode::BAD_REQUEST,
                "Comment element does not belong to this canvas".to_string(),
            ));
        }
    }
    if let Some(parent_id) = req.parent_comment_id {
        let parent_exists: i64 = canvas_comments::table
            .filter(canvas_comments::id.eq(parent_id))
            .filter(canvas_comments::canvas_id.eq(canvas_id))
            .count()
            .get_result(&mut conn)
            .map_err(|e| internal("Query error", e))?;
        if parent_exists == 0 {
            return Err((
                StatusCode::BAD_REQUEST,
                "Parent comment does not belong to this canvas".to_string(),
            ));
        }
    }

    let now = Utc::now();
    let comment = DbCanvasComment {
        id: Uuid::new_v4(),
        canvas_id,
        element_id: req.element_id,
        parent_comment_id: req.parent_comment_id,
        author_id: caller.user_id,
        content: content.to_string(),
        x_position: req.x_position,
        y_position: req.y_position,
        resolved: false,
        resolved_by: None,
        resolved_at: None,
        created_at: now,
        updated_at: now,
    };

    diesel::insert_into(canvas_comments::table)
        .values(&comment)
        .execute(&mut conn)
        .map_err(|e| internal("Insert error", e))?;

    Ok(Json(comment))
}

pub(crate) async fn resolve_comment(
    State(state): State<Arc<CanvasState>>,
    Path((canvas_id, comment_id)): Path<(Uuid, Uuid)>,
    caller: CanvasUser,
) -> Result<Json<DbCanvasComment>, CanvasApiError> {
    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    let mut conn = state.pool.get().map_err(|e| internal("DB error", e))?;
    let canvas = load_scoped_canvas(&mut conn, canvas_id, org_id, bot_id)?;
    let grants = load_canvas_grants(&mut conn, canvas_id)?;
    authorize_canvas_action(
        Some(&canvas),
        CanvasAction::ResolveComment,
        caller.user_id,
        &grants,
        org_id,
        bot_id,
    )
    .map_err(authorization_error)?;

    let now = Utc::now();
    let updated = diesel::update(
        canvas_comments::table
            .filter(canvas_comments::id.eq(comment_id))
            .filter(canvas_comments::canvas_id.eq(canvas_id)),
    )
    .set((
        canvas_comments::resolved.eq(true),
        canvas_comments::resolved_by.eq(Some(caller.user_id)),
        canvas_comments::resolved_at.eq(Some(now)),
        canvas_comments::updated_at.eq(now),
    ))
    .execute(&mut conn)
    .map_err(|e| internal("Update error", e))?;
    if updated == 0 {
        return Err((StatusCode::NOT_FOUND, "Comment not found".to_string()));
    }

    let comment = canvas_comments::table
        .filter(canvas_comments::id.eq(comment_id))
        .filter(canvas_comments::canvas_id.eq(canvas_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "Comment not found".to_string()))?;

    Ok(Json(comment))
}

pub(crate) async fn get_collaboration_info(
    State(state): State<Arc<CanvasState>>,
    Path(canvas_id): Path<Uuid>,
    caller: CanvasUser,
) -> Result<Json<Vec<CollaborationSession>>, CanvasApiError> {
    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    let mut conn = state.pool.get().map_err(|e| internal("DB error", e))?;
    let canvas = load_scoped_canvas(&mut conn, canvas_id, org_id, bot_id)?;
    authorize_canvas_action(
        Some(&canvas),
        CanvasAction::ListCollaborators,
        caller.user_id,
        &[],
        org_id,
        bot_id,
    )
    .map_err(authorization_error)?;

    Ok(Json(
        crate::websocket::active_sessions(&canvas_id.to_string()).await,
    ))
}
