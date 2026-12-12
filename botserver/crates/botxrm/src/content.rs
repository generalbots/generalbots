//! #3328 — XRM ideas and content are first-class records with owner/status/
//! tags/links. Both are branch-scoped; list filters stay additive.

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::{xrm_content, xrm_ideas};
use crate::CrateState;

fn db_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
}

fn branch(state: &CrateState, headers: &HeaderMap, conn: &mut diesel::PgConnection) -> Uuid {
    crate::scope::branch_from_jwt(headers, conn).unwrap_or_else(|| state.get_bot_context())
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_ideas)]
pub struct XrmIdea {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub legacy_id: Option<String>,
    pub owner_id: Option<Uuid>,
    pub title: String,
    pub body: Option<String>,
    pub stage: String,
    pub score: i32,
    pub account_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub source: Option<String>,
    pub status: String,
    pub tags: Option<Vec<Option<String>>>,
    pub metadata: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct ListContentQuery {
    pub status: Option<String>,
    pub search: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Deserialize)]
pub struct CreateIdeaRequest {
    pub title: String,
    pub body: Option<String>,
    pub stage: Option<String>,
    pub score: Option<i32>,
    pub account_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub source: Option<String>,
    pub status: Option<String>,
    pub tags: Option<Vec<String>>,
    pub metadata: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateIdeaRequest {
    pub title: Option<String>,
    pub body: Option<String>,
    pub stage: Option<String>,
    pub score: Option<i32>,
    pub account_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub source: Option<String>,
    pub status: Option<String>,
    pub owner_id: Option<Uuid>,
    pub tags: Option<Vec<String>>,
    pub metadata: Option<serde_json::Value>,
}

pub async fn list_ideas(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<ListContentQuery>,
) -> Result<Json<Vec<XrmIdea>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let mut q = xrm_ideas::table
        .filter(xrm_ideas::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(status) = query.status.as_deref().filter(|s| !s.is_empty()) {
        q = q.filter(xrm_ideas::status.eq(status.to_string()));
    }
    if let Some(search) = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let pattern = format!("%{search}%");
        q = q.filter(xrm_ideas::title.ilike(pattern));
    }
    let rows = q
        .order(xrm_ideas::created_at.desc())
        .limit(query.limit.unwrap_or(100))
        .offset(query.offset.unwrap_or(0))
        .load(&mut conn)
        .map_err(db_err)?;
    Ok(Json(rows))
}

pub async fn create_idea(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CreateIdeaRequest>,
) -> Result<Json<XrmIdea>, (StatusCode, String)> {
    let title = req.title.trim();
    if title.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "title is required".to_string()));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let row = XrmIdea {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        legacy_id: None,
        owner_id: None,
        title: title.to_string(),
        body: req.body,
        stage: req.stage.unwrap_or_else(|| "new".to_string()),
        score: req.score.unwrap_or(0),
        account_id: req.account_id,
        contact_id: req.contact_id,
        source: req.source,
        status: req.status.unwrap_or_else(|| "active".to_string()),
        tags: req.tags.map(|v| v.into_iter().map(Some).collect()),
        metadata: req.metadata.unwrap_or_else(|| serde_json::json!({})),
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(xrm_ideas::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

pub async fn get_idea(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<XrmIdea>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let row = xrm_ideas::table
        .filter(xrm_ideas::id.eq(id))
        .filter(xrm_ideas::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "idea not found".to_string()))?;
    Ok(Json(row))
}

pub async fn update_idea(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateIdeaRequest>,
) -> Result<Json<XrmIdea>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::update(
        xrm_ideas::table
            .filter(xrm_ideas::id.eq(id))
            .filter(xrm_ideas::branch_id.eq(branch_id)),
    )
    .set((
        req.title.map(|v| xrm_ideas::title.eq(v)),
        req.body.map(|v| xrm_ideas::body.eq(v)),
        req.stage.map(|v| xrm_ideas::stage.eq(v)),
        req.score.map(|v| xrm_ideas::score.eq(v)),
        req.account_id.map(|v| xrm_ideas::account_id.eq(v)),
        req.contact_id.map(|v| xrm_ideas::contact_id.eq(v)),
        req.source.map(|v| xrm_ideas::source.eq(v)),
        req.status.map(|v| xrm_ideas::status.eq(v)),
        req.owner_id.map(|v| xrm_ideas::owner_id.eq(v)),
        req.tags
            .map(|v| xrm_ideas::tags.eq(v.into_iter().map(Some).collect::<Vec<Option<String>>>())),
        req.metadata.map(|v| xrm_ideas::metadata.eq(v)),
        xrm_ideas::updated_at.eq(chrono::Utc::now()),
    ))
    .execute(&mut conn)
    .map_err(db_err)?;
    get_idea(State(state), headers, Path(id)).await
}

pub async fn delete_idea(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::delete(
        xrm_ideas::table
            .filter(xrm_ideas::id.eq(id))
            .filter(xrm_ideas::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(db_err)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_content)]
pub struct XrmContent {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub legacy_id: Option<String>,
    pub owner_id: Option<Uuid>,
    pub title: String,
    pub kind: String,
    pub body: Option<String>,
    pub url: Option<String>,
    pub published_at: Option<chrono::DateTime<chrono::Utc>>,
    pub account_id: Option<Uuid>,
    pub status: String,
    pub tags: Option<Vec<Option<String>>>,
    pub metadata: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CreateContentRequest {
    pub title: String,
    pub kind: Option<String>,
    pub body: Option<String>,
    pub url: Option<String>,
    pub published_at: Option<chrono::DateTime<chrono::Utc>>,
    pub account_id: Option<Uuid>,
    pub status: Option<String>,
    pub tags: Option<Vec<String>>,
    pub metadata: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateContentRequest {
    pub title: Option<String>,
    pub kind: Option<String>,
    pub body: Option<String>,
    pub url: Option<String>,
    pub published_at: Option<chrono::DateTime<chrono::Utc>>,
    pub account_id: Option<Uuid>,
    pub status: Option<String>,
    pub tags: Option<Vec<String>>,
    pub metadata: Option<serde_json::Value>,
}

pub async fn list_content(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<ListContentQuery>,
) -> Result<Json<Vec<XrmContent>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let mut q = xrm_content::table
        .filter(xrm_content::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(kind) = query.status.as_deref().filter(|s| !s.is_empty()) {
        q = q.filter(xrm_content::kind.eq(kind.to_string()));
    }
    if let Some(search) = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        q = q.filter(xrm_content::title.ilike(format!("%{search}%")));
    }
    let rows = q
        .order(xrm_content::created_at.desc())
        .limit(query.limit.unwrap_or(100))
        .offset(query.offset.unwrap_or(0))
        .load(&mut conn)
        .map_err(db_err)?;
    Ok(Json(rows))
}

pub async fn create_content(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CreateContentRequest>,
) -> Result<Json<XrmContent>, (StatusCode, String)> {
    let title = req.title.trim();
    if title.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "title is required".to_string()));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let row = XrmContent {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        legacy_id: None,
        owner_id: None,
        title: title.to_string(),
        kind: req.kind.unwrap_or_else(|| "article".to_string()),
        body: req.body,
        url: req.url,
        published_at: req.published_at,
        account_id: req.account_id,
        status: req.status.unwrap_or_else(|| "draft".to_string()),
        tags: req.tags.map(|v| v.into_iter().map(Some).collect()),
        metadata: req.metadata.unwrap_or_else(|| serde_json::json!({})),
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(xrm_content::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

pub async fn get_content(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<XrmContent>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let row = xrm_content::table
        .filter(xrm_content::id.eq(id))
        .filter(xrm_content::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "content not found".to_string()))?;
    Ok(Json(row))
}

pub async fn update_content(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateContentRequest>,
) -> Result<Json<XrmContent>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::update(
        xrm_content::table
            .filter(xrm_content::id.eq(id))
            .filter(xrm_content::branch_id.eq(branch_id)),
    )
    .set((
        req.title.map(|v| xrm_content::title.eq(v)),
        req.kind.map(|v| xrm_content::kind.eq(v)),
        req.body.map(|v| xrm_content::body.eq(v)),
        req.url.map(|v| xrm_content::url.eq(v)),
        req.published_at.map(|v| xrm_content::published_at.eq(v)),
        req.account_id.map(|v| xrm_content::account_id.eq(v)),
        req.status.map(|v| xrm_content::status.eq(v)),
        req.tags.map(|v| {
            xrm_content::tags.eq(v.into_iter().map(Some).collect::<Vec<Option<String>>>())
        }),
        req.metadata.map(|v| xrm_content::metadata.eq(v)),
        xrm_content::updated_at.eq(chrono::Utc::now()),
    ))
    .execute(&mut conn)
    .map_err(db_err)?;
    get_content(State(state), headers, Path(id)).await
}

pub async fn delete_content(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::delete(
        xrm_content::table
            .filter(xrm_content::id.eq(id))
            .filter(xrm_content::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(db_err)?;
    Ok(StatusCode::NO_CONTENT)
}
