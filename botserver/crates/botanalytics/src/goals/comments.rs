//! OKR comments (#3221).
//!
//! A comment hangs off an objective **or** a key result (the table's
//! `okr_comments_target_check` allows exactly one) and may answer another
//! comment through `parent_comment_id`. Reads are org/branch scoped; a delete
//! is accepted only from the comment's author, so a colleague who can read the
//! thread still cannot remove someone else's message.
//!
//! Every create/delete writes its own `okr_activity_log` row in the same
//! transaction, so the feed and the thread never disagree.

use super::activity::{ActivityContext, ActivityDraft, OkrActivityType};
use super::activity_read::{page_bounds, target_visible, ActivityTarget};
use super::*;
use crate::schema::{okr_comments, users};
use chrono::{DateTime, Utc};
use diesel::pg::Pg;
use std::collections::HashMap;

#[derive(Debug, Clone, Queryable, Selectable, Insertable)]
#[diesel(table_name = okr_comments)]
pub struct CommentRecord {
    pub id: Uuid,
    pub org_id: Uuid,
    pub bot_id: Uuid,
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub user_id: Uuid,
    pub content: String,
    pub parent_comment_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub branch_id: Uuid,
}

/// Which entity a comment is attached to. Exactly one side is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommentTarget {
    Objective(Uuid),
    KeyResult(Uuid),
}

impl CommentTarget {
    pub(crate) fn objective_id(self) -> Option<Uuid> {
        match self {
            Self::Objective(id) => Some(id),
            Self::KeyResult(_) => None,
        }
    }

    pub(crate) fn key_result_id(self) -> Option<Uuid> {
        match self {
            Self::Objective(_) => None,
            Self::KeyResult(id) => Some(id),
        }
    }
}

/// The API shape. `user_name` is resolved from `users`, never stored.
#[derive(Debug, Clone, Serialize)]
pub struct OkrComment {
    pub id: Uuid,
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub parent_comment_id: Option<Uuid>,
    pub user_id: Uuid,
    pub user_name: Option<String>,
    pub content: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct CommentListQuery {
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateCommentRequest {
    pub objective_id: Option<Uuid>,
    pub key_result_id: Option<Uuid>,
    pub content: String,
    pub parent_comment_id: Option<Uuid>,
}

/// Longest accepted comment body. Matches the message cap used by the chat
/// surface; anything longer is almost certainly an accidental paste.
pub(crate) const MAX_COMMENT_LENGTH: usize = 5_000;

/// Resolve the target of a new comment. Both-or-neither is a 400, not a 500
/// from the table check constraint.
pub(crate) fn resolve_target(
    objective_id: Option<Uuid>,
    key_result_id: Option<Uuid>,
) -> Result<CommentTarget, GoalsError> {
    match (objective_id, key_result_id) {
        (Some(objective_id), None) => Ok(CommentTarget::Objective(objective_id)),
        (None, Some(key_result_id)) => Ok(CommentTarget::KeyResult(key_result_id)),
        (Some(_), Some(_)) => Err(GoalsError::Validation(
            "a comment targets an objective or a key result, not both".to_string(),
        )),
        (None, None) => Err(GoalsError::Validation(
            "objective_id or key_result_id is required".to_string(),
        )),
    }
}

/// A reply inherits its parent's target: answering a key-result comment from an
/// objective thread would split the conversation across two feeds. `None` means
/// the stored parent violates the table's target check, which the caller turns
/// into a validation error instead of guessing a target.
pub(crate) fn reply_target(parent: &CommentRecord) -> Option<CommentTarget> {
    match (parent.objective_id, parent.key_result_id) {
        (Some(objective_id), _) => Some(CommentTarget::Objective(objective_id)),
        (_, Some(key_result_id)) => Some(CommentTarget::KeyResult(key_result_id)),
        (None, None) => None,
    }
}

/// Delete is author-only. Kept as a pure function so the rule is testable
/// without a database and cannot drift between handlers.
pub(crate) fn authorize_delete(author_id: Uuid, actor_id: Uuid) -> Result<(), GoalsError> {
    if author_id == actor_id {
        Ok(())
    } else {
        Err(GoalsError::Forbidden(
            "only the comment author may delete it".to_string(),
        ))
    }
}

fn validate_content(content: &str) -> Result<String, GoalsError> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(GoalsError::Validation(
            "comment content is required".to_string(),
        ));
    }
    if trimmed.chars().count() > MAX_COMMENT_LENGTH {
        return Err(GoalsError::Validation(format!(
            "comment content exceeds {MAX_COMMENT_LENGTH} characters"
        )));
    }
    Ok(trimmed.to_string())
}

/// Org/branch-scoped base query, newest first with a stable id tiebreaker.
pub(crate) fn scoped_comment_query(
    org_id: Uuid,
    branch_id: Uuid,
) -> okr_comments::BoxedQuery<'static, Pg> {
    okr_comments::table
        .filter(okr_comments::org_id.eq(org_id))
        .filter(okr_comments::branch_id.eq(branch_id))
        .into_boxed()
        .order(okr_comments::created_at.desc())
        .then_order_by(okr_comments::id.desc())
}

fn to_comments(
    conn: &mut PgConnection,
    records: Vec<CommentRecord>,
) -> Result<Vec<OkrComment>, GoalsError> {
    let mut ids: Vec<Uuid> = records.iter().map(|record| record.user_id).collect();
    ids.sort_unstable();
    ids.dedup();
    let names: HashMap<Uuid, String> = if ids.is_empty() {
        HashMap::new()
    } else {
        users::table
            .filter(users::id.eq_any(ids))
            .select((users::id, users::username))
            .load::<(Uuid, String)>(conn)
            .map(|rows| rows.into_iter().collect())
            .map_err(|error| GoalsError::Database(error.to_string()))?
    };
    Ok(records
        .into_iter()
        .map(|record| OkrComment {
            id: record.id,
            objective_id: record.objective_id,
            key_result_id: record.key_result_id,
            parent_comment_id: record.parent_comment_id,
            user_id: record.user_id,
            user_name: names.get(&record.user_id).cloned(),
            content: record.content,
            created_at: record.created_at,
            updated_at: record.updated_at,
        })
        .collect())
}

/// `GET /api/goals/comments?objective_id=|key_result_id=&limit=&offset=`
pub async fn list_comments(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Query(query): Query<CommentListQuery>,
) -> Result<Json<Vec<OkrComment>>, GoalsError> {
    let target = resolve_target(query.objective_id, query.key_result_id)?;
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let (limit, offset) = page_bounds(query.limit, query.offset);
    let viewer_id = user.user_id;
    let is_admin = user.is_admin();
    let visibility_target = match target {
        CommentTarget::Objective(id) => ActivityTarget::Objective(id),
        CommentTarget::KeyResult(id) => ActivityTarget::KeyResult(id),
    };

    let comments = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        // A private objective's thread is as private as the objective (#3037).
        if !target_visible(
            &mut conn,
            visibility_target,
            org_id,
            branch_id,
            viewer_id,
            is_admin,
        )? {
            return Err(GoalsError::NotFound("Goal not found".to_string()));
        }
        let mut db_query = scoped_comment_query(org_id, branch_id);
        match target {
            CommentTarget::Objective(objective_id) => {
                db_query = db_query.filter(okr_comments::objective_id.eq(objective_id));
            }
            CommentTarget::KeyResult(key_result_id) => {
                db_query = db_query.filter(okr_comments::key_result_id.eq(key_result_id));
            }
        }
        let records = db_query
            .limit(limit)
            .offset(offset)
            .load::<CommentRecord>(&mut conn)
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        to_comments(&mut conn, records)
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    Ok(Json(comments))
}

/// `POST /api/goals/comments`
pub async fn create_comment(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Json(req): Json<CreateCommentRequest>,
) -> Result<Json<OkrComment>, GoalsError> {
    let content = validate_content(&req.content)?;
    let requested = match (req.objective_id, req.key_result_id) {
        (None, None) => None,
        (objective_id, key_result_id) => Some(resolve_target(objective_id, key_result_id)?),
    };
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let user_id = user.user_id;
    let is_admin = user.is_admin();
    let now = Utc::now();
    let parent_comment_id = req.parent_comment_id;

    let comment = tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        conn.transaction::<OkrComment, GoalsError, _>(|conn| {
            let target = match parent_comment_id {
                Some(parent_id) => {
                    let parent = scoped_comment_query(org_id, branch_id)
                        .filter(okr_comments::id.eq(parent_id))
                        .first::<CommentRecord>(conn)
                        .optional()
                        .map_err(|error| GoalsError::Database(error.to_string()))?
                        .ok_or_else(|| {
                            GoalsError::NotFound("Parent comment not found".to_string())
                        })?;
                    let target = reply_target(&parent).ok_or_else(|| {
                        GoalsError::Validation(
                            "parent comment has no objective or key result".to_string(),
                        )
                    })?;
                    if let Some(requested) = requested {
                        if requested != target {
                            return Err(GoalsError::Validation(
                                "a reply must stay on its parent's target".to_string(),
                            ));
                        }
                    }
                    target
                }
                None => requested.ok_or_else(|| {
                    GoalsError::Validation("objective_id or key_result_id is required".to_string())
                })?,
            };

            let visibility_target = match target {
                CommentTarget::Objective(id) => ActivityTarget::Objective(id),
                CommentTarget::KeyResult(id) => ActivityTarget::KeyResult(id),
            };
            if !target_visible(
                conn,
                visibility_target,
                org_id,
                branch_id,
                user_id,
                is_admin,
            )? {
                return Err(GoalsError::NotFound("Goal not found".to_string()));
            }

            let record = CommentRecord {
                id: Uuid::new_v4(),
                org_id,
                bot_id,
                objective_id: target.objective_id(),
                key_result_id: target.key_result_id(),
                user_id,
                content,
                parent_comment_id,
                created_at: now,
                updated_at: now,
                branch_id,
            };
            diesel::insert_into(okr_comments::table)
                .values(&record)
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;

            let mut draft = ActivityDraft::new(
                ActivityContext::new(org_id, bot_id, branch_id, user_id),
                OkrActivityType::CommentAdded,
            )
            .metadata(serde_json::json!({ "comment_id": record.id }));
            if let Some(objective_id) = record.objective_id {
                draft = draft.objective(objective_id);
            }
            if let Some(key_result_id) = record.key_result_id {
                draft = draft.key_result(key_result_id);
            }
            super::activity::insert_activity(conn, draft)?;

            Ok(OkrComment {
                id: record.id,
                objective_id: record.objective_id,
                key_result_id: record.key_result_id,
                parent_comment_id: record.parent_comment_id,
                user_id: record.user_id,
                user_name: Some(user.username.clone()),
                content: record.content,
                created_at: record.created_at,
                updated_at: record.updated_at,
            })
        })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    info!("Created comment: {} ({})", comment.id, comment.user_id);
    Ok(Json(comment))
}

/// `DELETE /api/goals/comments/:id` — author only, branch scoped.
pub async fn delete_comment(
    State(state): State<(Arc<DbPool>, GetBotContextFn)>,
    user: AuthenticatedUser,
    Path(comment_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, GoalsError> {
    let (pool, get_bot_context) = state;
    let (org_id, branch_id) = get_bot_context();
    let bot_id = bot_for_branch(&pool, branch_id);
    let actor_id = user.user_id;

    tokio::task::spawn_blocking(move || {
        let mut conn = pool
            .get()
            .map_err(|error| GoalsError::Database(error.to_string()))?;
        conn.transaction::<(), GoalsError, _>(|conn| {
            let record = scoped_comment_query(org_id, branch_id)
                .filter(okr_comments::id.eq(comment_id))
                .first::<CommentRecord>(conn)
                .optional()
                .map_err(|error| GoalsError::Database(error.to_string()))?
                .ok_or_else(|| GoalsError::NotFound("Comment not found".to_string()))?;

            authorize_delete(record.user_id, actor_id)?;

            diesel::delete(okr_comments::table.filter(okr_comments::id.eq(comment_id)))
                .execute(conn)
                .map_err(|error| GoalsError::Database(error.to_string()))?;

            let mut draft = ActivityDraft::new(
                ActivityContext::new(org_id, bot_id, branch_id, actor_id),
                OkrActivityType::CommentDeleted,
            )
            .old_value(serde_json::json!({ "content": record.content }))
            .metadata(serde_json::json!({
                "comment_id": record.id,
                "parent_comment_id": record.parent_comment_id,
            }));
            if let Some(objective_id) = record.objective_id {
                draft = draft.objective(objective_id);
            }
            if let Some(key_result_id) = record.key_result_id {
                draft = draft.key_result(key_result_id);
            }
            super::activity::insert_activity(conn, draft)?;
            Ok(())
        })
    })
    .await
    .map_err(|error| GoalsError::Database(error.to_string()))??;

    info!("Deleted comment: {comment_id}");
    Ok(Json(serde_json::json!({ "success": true })))
}

#[cfg(test)]
#[path = "comments_tests.rs"]
mod comments_tests;
