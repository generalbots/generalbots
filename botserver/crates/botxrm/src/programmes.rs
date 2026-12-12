//! #3328 — programmes, their dynamic field definitions and applications.
//! A programme has a form schema; an application stores the answers and links
//! to the account/contact that applied.

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use diesel::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::{xrm_applications, xrm_programme_fields, xrm_programmes};
use crate::CrateState;

fn db_err<E: std::fmt::Display>(e: E) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, format!("DB error: {e}"))
}

fn branch(state: &CrateState, headers: &HeaderMap, conn: &mut diesel::PgConnection) -> Uuid {
    crate::scope::branch_from_jwt(headers, conn).unwrap_or_else(|| state.get_bot_context())
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_programmes)]
pub struct XrmProgramme {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub slug: String,
    pub name: String,
    pub funder: Option<String>,
    pub url: Option<String>,
    pub lane: Option<String>,
    pub form_vendor: Option<String>,
    pub criteria: Option<String>,
    pub status: String,
    pub metadata: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct ListQuery {
    pub status: Option<String>,
    pub search: Option<String>,
    pub programme_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct ProgrammeRequest {
    pub slug: Option<String>,
    pub name: String,
    pub funder: Option<String>,
    pub url: Option<String>,
    pub lane: Option<String>,
    pub form_vendor: Option<String>,
    pub criteria: Option<String>,
    pub status: Option<String>,
    pub metadata: Option<serde_json::Value>,
}

pub async fn list_programmes(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<XrmProgramme>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let mut q = xrm_programmes::table
        .filter(xrm_programmes::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(status) = query.status.filter(|s| !s.is_empty()) {
        q = q.filter(xrm_programmes::status.eq(status));
    }
    if let Some(search) = query.search.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        q = q.filter(xrm_programmes::name.ilike(format!("%{search}%")));
    }
    let rows = q
        .order(xrm_programmes::name.asc())
        .load(&mut conn)
        .map_err(db_err)?;
    Ok(Json(rows))
}

pub async fn create_programme(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<ProgrammeRequest>,
) -> Result<Json<XrmProgramme>, (StatusCode, String)> {
    let name = req.name.trim();
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "name is required".to_string()));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let slug = req.slug.filter(|s| !s.trim().is_empty()).unwrap_or_else(|| {
        name.to_lowercase()
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '-' })
            .collect()
    });
    let row = XrmProgramme {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        slug,
        name: name.to_string(),
        funder: req.funder,
        url: req.url,
        lane: req.lane,
        form_vendor: req.form_vendor,
        criteria: req.criteria,
        status: req.status.unwrap_or_else(|| "open".to_string()),
        metadata: req.metadata.unwrap_or_else(|| serde_json::json!({})),
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(xrm_programmes::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

pub async fn get_programme(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<XrmProgramme>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let row = xrm_programmes::table
        .filter(xrm_programmes::id.eq(id))
        .filter(xrm_programmes::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "programme not found".to_string()))?;
    Ok(Json(row))
}

pub async fn update_programme(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ProgrammeRequest>,
) -> Result<Json<XrmProgramme>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::update(
        xrm_programmes::table
            .filter(xrm_programmes::id.eq(id))
            .filter(xrm_programmes::branch_id.eq(branch_id)),
    )
    .set((
        req.slug.map(|v| xrm_programmes::slug.eq(v)),
        xrm_programmes::name.eq(req.name.trim().to_string()),
        req.funder.map(|v| xrm_programmes::funder.eq(v)),
        req.url.map(|v| xrm_programmes::url.eq(v)),
        req.lane.map(|v| xrm_programmes::lane.eq(v)),
        req.form_vendor.map(|v| xrm_programmes::form_vendor.eq(v)),
        req.criteria.map(|v| xrm_programmes::criteria.eq(v)),
        req.status.map(|v| xrm_programmes::status.eq(v)),
        req.metadata.map(|v| xrm_programmes::metadata.eq(v)),
        xrm_programmes::updated_at.eq(chrono::Utc::now()),
    ))
    .execute(&mut conn)
    .map_err(db_err)?;
    get_programme(State(state), headers, Path(id)).await
}

pub async fn delete_programme(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    diesel::delete(
        xrm_programmes::table
            .filter(xrm_programmes::id.eq(id))
            .filter(xrm_programmes::branch_id.eq(branch_id)),
    )
    .execute(&mut conn)
    .map_err(db_err)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_programme_fields)]
pub struct XrmProgrammeField {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub programme_id: Uuid,
    pub key: String,
    pub label: String,
    pub field_type: String,
    pub required: bool,
    pub options: serde_json::Value,
    pub sort_order: i32,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct FieldRequest {
    pub key: String,
    pub label: Option<String>,
    pub field_type: Option<String>,
    pub required: Option<bool>,
    pub options: Option<serde_json::Value>,
    pub sort_order: Option<i32>,
}

pub async fn list_programme_fields(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(programme_id): Path<Uuid>,
) -> Result<Json<Vec<XrmProgrammeField>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let rows = xrm_programme_fields::table
        .filter(xrm_programme_fields::programme_id.eq(programme_id))
        .filter(xrm_programme_fields::branch_id.eq(branch_id))
        .order(xrm_programme_fields::sort_order.asc())
        .load(&mut conn)
        .map_err(db_err)?;
    Ok(Json(rows))
}

pub async fn create_programme_field(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(programme_id): Path<Uuid>,
    Json(req): Json<FieldRequest>,
) -> Result<Json<XrmProgrammeField>, (StatusCode, String)> {
    let key = req.key.trim();
    if key.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "key is required".to_string()));
    }
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let row = XrmProgrammeField {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        programme_id,
        key: key.to_string(),
        label: req.label.unwrap_or_else(|| key.to_string()),
        field_type: req.field_type.unwrap_or_else(|| "text".to_string()),
        required: req.required.unwrap_or(false),
        options: req.options.unwrap_or_else(|| serde_json::json!([])),
        sort_order: req.sort_order.unwrap_or(0),
        created_at: chrono::Utc::now(),
    };
    diesel::insert_into(xrm_programme_fields::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable)]
#[diesel(table_name = xrm_applications)]
pub struct XrmApplication {
    pub id: Uuid,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub programme_id: Uuid,
    pub account_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub status: String,
    pub answers: serde_json::Value,
    pub deadline: Option<chrono::NaiveDate>,
    pub submitted_at: Option<chrono::DateTime<chrono::Utc>>,
    pub score: Option<i32>,
    pub metadata: serde_json::Value,
    pub created_at: chrono::DateTime<chrono::Utc>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Deserialize)]
pub struct ApplicationRequest {
    pub programme_id: Uuid,
    pub account_id: Option<Uuid>,
    pub contact_id: Option<Uuid>,
    pub status: Option<String>,
    pub answers: Option<serde_json::Value>,
    pub deadline: Option<chrono::NaiveDate>,
    pub score: Option<i32>,
}

pub async fn list_applications(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Query(query): Query<ListQuery>,
) -> Result<Json<Vec<XrmApplication>>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let mut q = xrm_applications::table
        .filter(xrm_applications::branch_id.eq(branch_id))
        .into_boxed();
    if let Some(status) = query.status.filter(|s| !s.is_empty()) {
        q = q.filter(xrm_applications::status.eq(status));
    }
    if let Some(programme_id) = query.programme_id {
        q = q.filter(xrm_applications::programme_id.eq(programme_id));
    }
    let rows = q
        .order(xrm_applications::created_at.desc())
        .load(&mut conn)
        .map_err(db_err)?;
    Ok(Json(rows))
}

pub async fn create_application(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Json(req): Json<ApplicationRequest>,
) -> Result<Json<XrmApplication>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let row = XrmApplication {
        id: Uuid::new_v4(),
        org_id: branch_id,
        branch_id,
        programme_id: req.programme_id,
        account_id: req.account_id,
        contact_id: req.contact_id,
        status: req.status.unwrap_or_else(|| "draft".to_string()),
        answers: req.answers.unwrap_or_else(|| serde_json::json!({})),
        deadline: req.deadline,
        submitted_at: None,
        score: req.score,
        metadata: serde_json::json!({}),
        created_at: now,
        updated_at: now,
    };
    diesel::insert_into(xrm_applications::table)
        .values(&row)
        .execute(&mut conn)
        .map_err(db_err)?;
    Ok(Json(row))
}

pub async fn update_application(
    State(state): State<Arc<CrateState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<ApplicationRequest>,
) -> Result<Json<XrmApplication>, (StatusCode, String)> {
    let mut conn = state.db_pool.get().map_err(db_err)?;
    let branch_id = branch(&state, &headers, &mut conn);
    let now = chrono::Utc::now();
    let status = req.status.clone();
    diesel::update(
        xrm_applications::table
            .filter(xrm_applications::id.eq(id))
            .filter(xrm_applications::branch_id.eq(branch_id)),
    )
    .set((
        xrm_applications::account_id.eq(req.account_id),
        xrm_applications::contact_id.eq(req.contact_id),
        status.clone().map(|v| xrm_applications::status.eq(v)),
        req.answers.map(|v| xrm_applications::answers.eq(v)),
        req.deadline.map(|v| xrm_applications::deadline.eq(v)),
        req.score.map(|v| xrm_applications::score.eq(v)),
        xrm_applications::submitted_at.eq(match status.as_deref() {
            Some("submitted") => Some(now),
            _ => None,
        }),
        xrm_applications::updated_at.eq(now),
    ))
    .execute(&mut conn)
    .map_err(db_err)?;
    let row = xrm_applications::table
        .filter(xrm_applications::id.eq(id))
        .filter(xrm_applications::branch_id.eq(branch_id))
        .first(&mut conn)
        .map_err(|_| (StatusCode::NOT_FOUND, "application not found".to_string()))?;
    Ok(Json(row))
}
