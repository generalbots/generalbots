//! #3328 — comments, links, tags and the append-only event feed shared by the
//! XRM content entities. Every endpoint is branch-scoped.

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::{xrm_comments, xrm_events, xrm_links, xrm_tag_links, xrm_tags};
use crate::CrateState;

fn db_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
}

fn branch(state: &CrateState, headers: &HeaderMap, conn: &mut diesel::PgConnection) -> Uuid {
    crate::scope::branch_from_jwt(headers, conn).unwrap_or_else(|| state.get_bot_context())
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_comments)]
pub struct XrmComment {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub legacy_id: Option<String>,
    pub target_type: String,
    pub target_id: Uuid,
    pub author_id: Option<Uuid>,
    pub body: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct TargetQuery {
    pub target_type: Option<String>,
    pub target_id: Option<Uuid>,
    pub limit: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateCommentRequest {
    pub target_type: String,
    pub target_id: Uuid,
    pub body: String,
    pub author_id: Option<Uuid>,
}

pub async fn list_comments(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<TargetQuery>,
) -> Result<Json<Vec<XrmComment>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let mut q = xrm_comments::table
        .filter(xrm_comments::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(target_type) = query.target_type {
        q = q.filter(xrm_comments::target_type.eq(target_type));
    }
    if let Some(target_id) = query.target_id {
        q = q.filter(xrm_comments::target_id.eq(target_id));
    }
    let rows = q
        .order(xrm_comments::created_at.asc())
        .limit(query.limit.unwrap_or(200))
        .load(&mut conn)
        .map_err(db_err)?;
    Ok(Json(rows))
}

pub async fn create_comment(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CreateCommentRequest>,
) -> Result<Json<XrmComment>, (StatusCode, String)> {
    if req.body.trim().is_empty() {
        return Err((StatusCode::BAD_REQUEST, "body is required".to_string()));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let row = XrmComment {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        legacy_id: None,
        target_type: req.target_type,
        target_id: req.target_id,
        author_id: req.author_id,
        body: req.body,
        created_at: chrono::Utc::now(),
    };
    diesel::insert_into(xrm_comments::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

pub async fn delete_comment(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::delete(
        xrm_comments::table
            .filter(xrm_comments::id.eq(id))
            .filter(xrm_comments::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(db_err)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_links)]
pub struct XrmLink {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub from_type: String,
    pub from_id: Uuid,
    pub to_type: String,
    pub to_id: Uuid,
    pub relation: String,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct LinkQuery {
    pub from_type: Option<String>,
    pub from_id: Option<Uuid>,
    pub to_type: Option<String>,
    pub to_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct CreateLinkRequest {
    pub from_type: String,
    pub from_id: Uuid,
    pub to_type: String,
    pub to_id: Uuid,
    pub relation: Option<String>,
}

pub async fn list_links(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<LinkQuery>,
) -> Result<Json<Vec<XrmLink>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let mut q = xrm_links::table
        .filter(xrm_links::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(value) = query.from_type {
        q = q.filter(xrm_links::from_type.eq(value));
    }
    if let Some(value) = query.from_id {
        q = q.filter(xrm_links::from_id.eq(value));
    }
    if let Some(value) = query.to_type {
        q = q.filter(xrm_links::to_type.eq(value));
    }
    if let Some(value) = query.to_id {
        q = q.filter(xrm_links::to_id.eq(value));
    }
    Ok(Json(q.load(&mut conn).map_err(db_err)?))
}

pub async fn create_link(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CreateLinkRequest>,
) -> Result<Json<XrmLink>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let row = XrmLink {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        from_type: req.from_type,
        from_id: req.from_id,
        to_type: req.to_type,
        to_id: req.to_id,
        relation: req.relation.unwrap_or_else(|| "related".to_string()),
        created_at: chrono::Utc::now(),
    };
    diesel::insert_into(xrm_links::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_tags)]
pub struct XrmTag {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub slug: String,
    pub label: String,
    pub color: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTagRequest {
    pub slug: Option<String>,
    pub label: String,
    pub color: Option<String>,
}

pub async fn list_tags(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<XrmTag>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let rows = xrm_tags::table
        .filter(xrm_tags::branch_id.eq(branch_id))
        .order(xrm_tags::label.asc())
        .load(&mut conn)
        .map_err(db_err)?;
    Ok(Json(rows))
}

pub async fn create_tag(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CreateTagRequest>,
) -> Result<Json<XrmTag>, (StatusCode, String)> {
    let label = req.label.trim();
    if label.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "label is required".to_string()));
    }
    let slug = req
        .slug
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            label
                .to_lowercase()
                .chars()
                .map(|c| if c.is_alphanumeric() { c } else { '-' })
                .collect()
        });
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let row = XrmTag {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        slug,
        label: label.to_string(),
        color: req.color,
        created_at: chrono::Utc::now(),
    };
    diesel::insert_into(xrm_tags::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_tag_links)]
pub struct XrmTagLink {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub tag_id: Uuid,
    pub target_type: String,
    pub target_id: Uuid,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateTagLinkRequest {
    pub tag_id: Uuid,
    pub target_type: String,
    pub target_id: Uuid,
}

pub async fn list_tag_links(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<TargetQuery>,
) -> Result<Json<Vec<XrmTagLink>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let mut q = xrm_tag_links::table
        .filter(xrm_tag_links::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(target_type) = query.target_type {
        q = q.filter(xrm_tag_links::target_type.eq(target_type));
    }
    if let Some(target_id) = query.target_id {
        q = q.filter(xrm_tag_links::target_id.eq(target_id));
    }
    Ok(Json(q.load(&mut conn).map_err(db_err)?))
}

pub async fn create_tag_link(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CreateTagLinkRequest>,
) -> Result<Json<XrmTagLink>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let tag_exists: i64 = xrm_tags::table
        .filter(xrm_tags::id.eq(req.tag_id))
        .filter(xrm_tags::branch_id.eq(branch_id))
        .count()
        .get_result(&mut conn)
        .map_err(db_err)?;
    if tag_exists == 0 {
        return Err((StatusCode::UNPROCESSABLE_ENTITY, "tag not found".to_string()));
    }
    let row = XrmTagLink {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        tag_id: req.tag_id,
        target_type: req.target_type,
        target_id: req.target_id,
        created_at: chrono::Utc::now(),
    };
    diesel::insert_into(xrm_tag_links::table)
        .values(&row)
        .on_conflict_do_nothing()
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_events)]
pub struct XrmEvent {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub legacy_id: Option<String>,
    pub target_type: String,
    pub target_id: Uuid,
    pub kind: String,
    pub body: Option<String>,
    pub occurred_at: chrono::DateTime<chrono::Utc>,
    pub actor_id: Option<Uuid>,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateEventRequest {
    pub target_type: String,
    pub target_id: Uuid,
    pub kind: Option<String>,
    pub body: Option<String>,
    pub occurred_at: Option<chrono::DateTime<chrono::Utc>>,
    pub actor_id: Option<Uuid>,
}

pub async fn list_events(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<TargetQuery>,
) -> Result<Json<Vec<XrmEvent>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let mut q = xrm_events::table
        .filter(xrm_events::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(target_type) = query.target_type {
        q = q.filter(xrm_events::target_type.eq(target_type));
    }
    if let Some(target_id) = query.target_id {
        q = q.filter(xrm_events::target_id.eq(target_id));
    }
    let rows = q
        .order(xrm_events::occurred_at.desc())
        .limit(query.limit.unwrap_or(200))
        .load(&mut conn)
        .map_err(db_err)?;
    Ok(Json(rows))
}

pub async fn create_event(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CreateEventRequest>,
) -> Result<Json<XrmEvent>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let row = XrmEvent {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        legacy_id: None,
        target_type: req.target_type,
        target_id: req.target_id,
        kind: req.kind.unwrap_or_else(|| "note".to_string()),
        body: req.body,
        occurred_at: req.occurred_at.unwrap_or(now),
        actor_id: req.actor_id,
        created_at: now,
    };
    diesel::insert_into(xrm_events::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}
