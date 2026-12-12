//! #3328 — XRM Intel: competitors, keywords and tools with per-branch CRUD.
//! All reads and writes are scoped by the caller's branch.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::{xrm_competitors, xrm_keywords, xrm_tools};
use crate::CrateState;

fn db_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
}

fn branch(state: &CrateState, headers: &HeaderMap, conn: &mut diesel::PgConnection) -> Uuid {
    crate::scope::branch_from_jwt(headers, conn).unwrap_or_else(|| state.get_bot_context())
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_competitors)]
pub struct XrmCompetitor {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub name: String,
    pub url: Option<String>,
    pub description: Option<String>,
    pub strengths: Option<String>,
    pub weaknesses: Option<String>,
    pub metadata: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct CompetitorRequest {
    pub name: String,
    pub url: Option<String>,
    pub description: Option<String>,
    pub strengths: Option<String>,
    pub weaknesses: Option<String>,
    pub metadata: Option<serde_json::Value>,
}

pub async fn list_competitors(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<XrmCompetitor>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    Ok(Json(
        xrm_competitors::table
            .filter(xrm_competitors::branch_id.eq(branch_id))
            .order(xrm_competitors::name.asc())
            .load(&mut conn)
            .map_err(db_err)?,
    ))
}

pub async fn create_competitor(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CompetitorRequest>,
) -> Result<Json<XrmCompetitor>, (StatusCode, String)> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "name is required".to_string()));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let row = XrmCompetitor {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        name: name.to_string(),
        url: req.url,
        description: req.description,
        strengths: req.strengths,
        weaknesses: req.weaknesses,
        metadata: req.metadata.unwrap_or_else(|| serde_json::json!({})),
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(xrm_competitors::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

pub async fn update_competitor(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<CompetitorRequest>,
) -> Result<Json<XrmCompetitor>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::update(
        xrm_competitors::table
            .filter(xrm_competitors::id.eq(id))
            .filter(xrm_competitors::branch_id.eq(branch_id)),
    )
    .set((
        xrm_competitors::name.eq(req.name.trim().to_string()),
        xrm_competitors::url.eq(req.url),
        xrm_competitors::description.eq(req.description),
        xrm_competitors::strengths.eq(req.strengths),
        xrm_competitors::weaknesses.eq(req.weaknesses),
        xrm_competitors::metadata.eq(req.metadata.unwrap_or_else(|| serde_json::json!({}))),
        xrm_competitors::updated_at.eq(chrono::Utc::now()),
    ))
    .execute(&mut conn)
    .map_err(db_err)?;
    let row = xrm_competitors::table
        .filter(xrm_competitors::id.eq(id))
        .filter(xrm_competitors::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "competitor not found".to_string()))?;
    Ok(Json(row))
}

pub async fn delete_competitor(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::delete(
        xrm_competitors::table
            .filter(xrm_competitors::id.eq(id))
            .filter(xrm_competitors::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(db_err)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_keywords)]
pub struct XrmKeyword {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub term: String,
    pub intent: Option<String>,
    pub volume: Option<i32>,
    pub difficulty: Option<i32>,
    pub notes: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct KeywordRequest {
    pub term: String,
    pub intent: Option<String>,
    pub volume: Option<i32>,
    pub difficulty: Option<i32>,
    pub notes: Option<String>,
}

pub async fn list_keywords(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<XrmKeyword>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    Ok(Json(
        xrm_keywords::table
            .filter(xrm_keywords::branch_id.eq(branch_id))
            .order(xrm_keywords::term.asc())
            .load(&mut conn)
            .map_err(db_err)?,
    ))
}

pub async fn create_keyword(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<KeywordRequest>,
) -> Result<Json<XrmKeyword>, (StatusCode, String)> {
    let term = req.term.trim();
    if term.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "term is required".to_string()));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let row = XrmKeyword {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        term: term.to_string(),
        intent: req.intent,
        volume: req.volume,
        difficulty: req.difficulty,
        notes: req.notes,
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(xrm_keywords::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

pub async fn update_keyword(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<KeywordRequest>,
) -> Result<Json<XrmKeyword>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::update(
        xrm_keywords::table
            .filter(xrm_keywords::id.eq(id))
            .filter(xrm_keywords::branch_id.eq(branch_id)),
    )
    .set((
        xrm_keywords::term.eq(req.term.trim().to_string()),
        xrm_keywords::intent.eq(req.intent),
        xrm_keywords::volume.eq(req.volume),
        xrm_keywords::difficulty.eq(req.difficulty),
        xrm_keywords::notes.eq(req.notes),
        xrm_keywords::updated_at.eq(chrono::Utc::now()),
    ))
    .execute(&mut conn)
    .map_err(db_err)?;
    let row = xrm_keywords::table
        .filter(xrm_keywords::id.eq(id))
        .filter(xrm_keywords::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "keyword not found".to_string()))?;
    Ok(Json(row))
}

pub async fn delete_keyword(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::delete(
        xrm_keywords::table
            .filter(xrm_keywords::id.eq(id))
            .filter(xrm_keywords::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(db_err)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_tools)]
pub struct XrmTool {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub name: String,
    pub url: Option<String>,
    pub category: Option<String>,
    pub notes: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct ToolRequest {
    pub name: String,
    pub url: Option<String>,
    pub category: Option<String>,
    pub notes: Option<String>,
}

pub async fn list_tools(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<XrmTool>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    Ok(Json(
        xrm_tools::table
            .filter(xrm_tools::branch_id.eq(branch_id))
            .order(xrm_tools::name.asc())
            .load(&mut conn)
            .map_err(db_err)?,
    ))
}

pub async fn create_tool(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<ToolRequest>,
) -> Result<Json<XrmTool>, (StatusCode, String)> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "name is required".to_string()));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let row = XrmTool {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        name: name.to_string(),
        url: req.url,
        category: req.category,
        notes: req.notes,
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(xrm_tools::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

pub async fn update_tool(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ToolRequest>,
) -> Result<Json<XrmTool>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::update(
        xrm_tools::table
            .filter(xrm_tools::id.eq(id))
            .filter(xrm_tools::branch_id.eq(branch_id)),
    )
    .set((
        xrm_tools::name.eq(req.name.trim().to_string()),
        xrm_tools::url.eq(req.url),
        xrm_tools::category.eq(req.category),
        xrm_tools::notes.eq(req.notes),
        xrm_tools::updated_at.eq(chrono::Utc::now()),
    ))
    .execute(&mut conn)
    .map_err(db_err)?;
    let row = xrm_tools::table
        .filter(xrm_tools::id.eq(id))
        .filter(xrm_tools::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "tool not found".to_string()))?;
    Ok(Json(row))
}

pub async fn delete_tool(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::delete(
        xrm_tools::table
            .filter(xrm_tools::id.eq(id))
            .filter(xrm_tools::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(db_err)?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_intel_handlers_scope_every_query_by_branch() {
        let source = include_str!("intel.rs");
        for table in ["xrm_competitors", "xrm_keywords", "xrm_tools"] {
            let filter = format!("{table}::branch_id.eq(branch_id)");
            assert!(
                source.matches(&filter).count() >= 4,
                "{table} must be branch-scoped on list/create/update/delete"
            );
        }
    }
}
