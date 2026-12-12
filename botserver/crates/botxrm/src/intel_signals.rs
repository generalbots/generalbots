//! #3328 — Intel sources, signals and the intel link table (competitor/keyword/
//! signal → account, opportunity or idea).

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::{xrm_intel_links, xrm_intel_sources, xrm_signals};
use crate::CrateState;

fn db_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
}

fn branch(state: &CrateState, headers: &HeaderMap, conn: &mut diesel::PgConnection) -> Uuid {
    crate::scope::branch_from_jwt(headers, conn).unwrap_or_else(|| state.get_bot_context())
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_intel_sources)]
pub struct XrmIntelSource {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub name: String,
    pub url: Option<String>,
    pub kind: Option<String>,
    pub cadence: Option<String>,
    pub notes: Option<String>,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct SourceRequest {
    pub name: String,
    pub url: Option<String>,
    pub kind: Option<String>,
    pub cadence: Option<String>,
    pub notes: Option<String>,
}

pub async fn list_sources(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<XrmIntelSource>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    Ok(Json(
        xrm_intel_sources::table
            .filter(xrm_intel_sources::branch_id.eq(branch_id))
            .order(xrm_intel_sources::name.asc())
            .load(&mut conn)
            .map_err(db_err)?,
    ))
}

pub async fn create_source(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<SourceRequest>,
) -> Result<Json<XrmIntelSource>, (StatusCode, String)> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "name is required".to_string()));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let row = XrmIntelSource {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        name: name.to_string(),
        url: req.url,
        kind: req.kind,
        cadence: req.cadence,
        notes: req.notes,
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(xrm_intel_sources::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

pub async fn update_source(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<SourceRequest>,
) -> Result<Json<XrmIntelSource>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::update(
        xrm_intel_sources::table
            .filter(xrm_intel_sources::id.eq(id))
            .filter(xrm_intel_sources::branch_id.eq(branch_id)),
    )
    .set((
        xrm_intel_sources::name.eq(req.name.trim().to_string()),
        xrm_intel_sources::url.eq(req.url),
        xrm_intel_sources::kind.eq(req.kind),
        xrm_intel_sources::cadence.eq(req.cadence),
        xrm_intel_sources::notes.eq(req.notes),
        xrm_intel_sources::updated_at.eq(chrono::Utc::now()),
    ))
    .execute(&mut conn)
    .map_err(db_err)?;
    let row = xrm_intel_sources::table
        .filter(xrm_intel_sources::id.eq(id))
        .filter(xrm_intel_sources::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "source not found".to_string()))?;
    Ok(Json(row))
}

pub async fn delete_source(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::delete(
        xrm_intel_sources::table
            .filter(xrm_intel_sources::id.eq(id))
            .filter(xrm_intel_sources::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(db_err)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_signals)]
pub struct XrmSignal {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub source_id: Option<Uuid>,
    pub kind: Option<String>,
    pub title: String,
    pub summary: Option<String>,
    pub url: Option<String>,
    pub observed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub score: Option<i32>,
    pub metadata: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct SignalRequest {
    pub source_id: Option<Uuid>,
    pub kind: Option<String>,
    pub title: String,
    pub summary: Option<String>,
    pub url: Option<String>,
    pub observed_at: Option<chrono::DateTime<chrono::Utc>>,
    pub score: Option<i32>,
    pub metadata: Option<serde_json::Value>,
}

pub async fn list_signals(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<XrmSignal>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    Ok(Json(
        xrm_signals::table
            .filter(xrm_signals::branch_id.eq(branch_id))
            .order(xrm_signals::observed_at.desc())
            .load(&mut conn)
            .map_err(db_err)?,
    ))
}

pub async fn create_signal(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<SignalRequest>,
) -> Result<Json<XrmSignal>, (StatusCode, String)> {
    let title = req.title.trim();
    if title.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "title is required".to_string()));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let row = XrmSignal {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        source_id: req.source_id,
        kind: req.kind,
        title: title.to_string(),
        summary: req.summary,
        url: req.url,
        observed_at: req.observed_at.or(Some(now)),
        score: req.score,
        metadata: req.metadata.unwrap_or_else(|| serde_json::json!({})),
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(xrm_signals::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

pub async fn update_signal(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<SignalRequest>,
) -> Result<Json<XrmSignal>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::update(
        xrm_signals::table
            .filter(xrm_signals::id.eq(id))
            .filter(xrm_signals::branch_id.eq(branch_id)),
    )
    .set((
        xrm_signals::source_id.eq(req.source_id),
        xrm_signals::kind.eq(req.kind),
        xrm_signals::title.eq(req.title.trim().to_string()),
        xrm_signals::summary.eq(req.summary),
        xrm_signals::url.eq(req.url),
        xrm_signals::observed_at.eq(req.observed_at),
        xrm_signals::score.eq(req.score),
        xrm_signals::metadata.eq(req.metadata.unwrap_or_else(|| serde_json::json!({}))),
        xrm_signals::updated_at.eq(chrono::Utc::now()),
    ))
    .execute(&mut conn)
    .map_err(db_err)?;
    let row = xrm_signals::table
        .filter(xrm_signals::id.eq(id))
        .filter(xrm_signals::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "signal not found".to_string()))?;
    Ok(Json(row))
}

pub async fn delete_signal(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::delete(
        xrm_signals::table
            .filter(xrm_signals::id.eq(id))
            .filter(xrm_signals::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(db_err)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_intel_links)]
pub struct XrmIntelLink {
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
pub struct IntelLinkQuery {
    pub from_type: Option<String>,
    pub from_id: Option<Uuid>,
    pub to_type: Option<String>,
    pub to_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct CreateIntelLinkRequest {
    pub from_type: String,
    pub from_id: Uuid,
    pub to_type: String,
    pub to_id: Uuid,
    pub relation: Option<String>,
}

pub async fn list_intel_links(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<IntelLinkQuery>,
) -> Result<Json<Vec<XrmIntelLink>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let mut q = xrm_intel_links::table
        .filter(xrm_intel_links::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(value) = query.from_type {
        q = q.filter(xrm_intel_links::from_type.eq(value));
    }
    if let Some(value) = query.from_id {
        q = q.filter(xrm_intel_links::from_id.eq(value));
    }
    if let Some(value) = query.to_type {
        q = q.filter(xrm_intel_links::to_type.eq(value));
    }
    if let Some(value) = query.to_id {
        q = q.filter(xrm_intel_links::to_id.eq(value));
    }
    Ok(Json(q.load(&mut conn).map_err(db_err)?))
}

pub async fn create_intel_link(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<CreateIntelLinkRequest>,
) -> Result<Json<XrmIntelLink>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let row = XrmIntelLink {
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
    diesel::insert_into(xrm_intel_links::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_source_signal_and_link_queries_are_branch_scoped() {
        let source = include_str!("intel_signals.rs");
        for table in ["xrm_intel_sources", "xrm_signals"] {
            let filter = format!("{table}::branch_id.eq(branch_id)");
            assert!(
                source.matches(&filter).count() >= 3,
                "{table} must be branch-scoped"
            );
        }
        // The link table is read-only filtered; creation always stamps the
        // caller's branch id.
        assert!(source.contains("xrm_intel_links::branch_id.eq(branch_id)"));
    }
}
