use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Json,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::{OptionalExtension, PgConnection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::schema::{marketing_list_contacts, marketing_lists};
use crate::lists_support::{clean_list_type, clean_name, dynamic_segment_value};
use crate::segment::{
    self, detect_stored_drift, materialize_stored, member_count, preview_stored,
    stored_from_list, PreviewListRequest, SegmentError, SegmentStoreError,
    WirePreviewRequest, FIELD_CATALOG,
};
use crate::state::AppState;

/// Sanitised HTTP error body: every internal failure passes
/// `log_and_sanitize_str`; validation failures carry typed `SegmentError` JSON.
type ApiError = (StatusCode, String);

#[derive(Debug, Clone, Serialize, Deserialize, Queryable, Insertable, AsChangeset)]
#[diesel(table_name = marketing_lists)]
pub struct MarketingList {
    pub id: Uuid,
    pub org_id: Option<Uuid>,
    pub bot_id: Option<Uuid>,
    pub name: String,
    pub list_type: String,
    pub query_text: Option<String>,
    pub contact_count: Option<i32>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
    pub branch_id: Uuid,
    pub description: Option<String>,
    pub member_count: Option<i32>,
    pub is_dynamic: Option<bool>,
    pub criteria: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct CreateListRequest {
    pub name: String,
    pub list_type: String,
    pub query_text: Option<String>,
    /// Structured segment (#2537): accepts the legacy flat model and the
    /// recursive wire model produced by the shipped segment builder.
    pub segment: Option<Value>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateListRequest {
    pub name: Option<String>,
    pub list_type: Option<String>,
    pub query_text: Option<String>,
    pub segment: Option<Value>,
}

fn internal_error(error: &dyn std::fmt::Display, context: &str) -> ApiError {
    let sanitized =
        botsecurity_core::error_sanitizer::log_and_sanitize_str(&error.to_string(), context, None);
    (StatusCode::INTERNAL_SERVER_ERROR, sanitized.error)
}

fn validation_error(error: &SegmentError) -> ApiError {
    (
        StatusCode::BAD_REQUEST,
        serde_json::to_string(error).unwrap_or_else(|_| error.to_string()),
    )
}

fn bad_request(message: &str) -> ApiError {
    (StatusCode::BAD_REQUEST, message.to_string())
}

fn segment_error(error: &SegmentStoreError) -> ApiError {
    match error {
        SegmentStoreError::Validation(validation) => validation_error(validation),
        SegmentStoreError::Database(database) => internal_error(database, "segment_database"),
        SegmentStoreError::Serialization(serialization) => {
            internal_error(serialization, "segment_serialization")
        }
    }
}

/// Resolves the caller's verified branch for a by-id request (#2887).
///
/// The server-minted JWT claim wins; the only fallback is the server-side
/// default scope. A client-supplied org/branch is never consulted.
fn caller_branch(state: &AppState, headers: &HeaderMap, conn: &mut PgConnection) -> Uuid {
    let (_, default_branch_id, _) = state.get_scope();
    crate::scope::branch_from_jwt(headers, conn).unwrap_or(default_branch_id)
}

/// Pure form of the #2887 scoping rule: a row is visible to a caller only
/// when the row's `branch_id` matches the caller's verified branch. Every
/// by-id Diesel query carries the equivalent `.filter(branch_id.eq(branch))`;
/// this predicate also re-checks the loaded row as defence in depth and makes
/// the two-tenant behaviour unit-testable without a database.
fn in_branch_scope(row_branch_id: Uuid, caller_branch_id: Uuid) -> bool {
    row_branch_id == caller_branch_id
}

/// Loads a list by id only when it belongs to `branch_id`. A foreign or
/// unknown id yields `None`, which the handlers turn into `404`.
fn load_scoped_list(
    conn: &mut PgConnection,
    id: Uuid,
    branch_id: Uuid,
) -> Result<Option<MarketingList>, diesel::result::Error> {
    let row = marketing_lists::table
        .filter(marketing_lists::id.eq(id))
        .filter(marketing_lists::branch_id.eq(branch_id))
        .first::<MarketingList>(conn)
        .optional()?;
    Ok(row.filter(|list| in_branch_scope(list.branch_id, branch_id)))
}

pub async fn list_lists(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Vec<MarketingList>>, ApiError> {
    let mut conn = state.conn.get().map_err(|e| internal_error(&e, "list_lists_pool"))?;
    let branch_id = caller_branch(&state, &headers, &mut conn);
    if let Err(error) = crate::campaign::fixture::ensure_sample_fixture_for_branch(&mut conn, branch_id) {
        log::warn!("Campaign sample fixture was not seeded: {error}");
    }

    let lists: Vec<MarketingList> = marketing_lists::table
        .filter(marketing_lists::branch_id.eq(branch_id))
        .order(marketing_lists::created_at.desc())
        .load(&mut conn)
        .map_err(|e| internal_error(&e, "list_lists_query"))?;

    Ok(Json(lists))
}

pub async fn get_list(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<MarketingList>, ApiError> {
    let mut conn = state.conn.get().map_err(|e| internal_error(&e, "get_list_pool"))?;
    let branch_id = caller_branch(&state, &headers, &mut conn);

    let list = load_scoped_list(&mut conn, id, branch_id)
        .map_err(|e| internal_error(&e, "get_list_query"))?
        .ok_or((StatusCode::NOT_FOUND, "List not found".to_string()))?;

    Ok(Json(list))
}

pub async fn create_list(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<CreateListRequest>,
) -> Result<Json<MarketingList>, ApiError> {
    let mut conn = state.conn.get().map_err(|e| internal_error(&e, "create_list_pool"))?;
    // #3074 — a list belongs to the caller's branch; the global default bot
    // scope made lists invisible to their creator's own refresh endpoint.
    let branch_id = caller_branch(&state, &headers, &mut conn);
    let name = clean_name(&req.name).map_err(|error| bad_request(&error))?;
    let list_type = clean_list_type(&req.list_type).map_err(|error| bad_request(&error))?;
    let is_dynamic = list_type == "dynamic";
    if !is_dynamic && req.segment.is_some() {
        return Err(bad_request("Static lists cannot have a segment rule."));
    }
    let criteria = if is_dynamic {
        let value = dynamic_segment_value(req.segment.as_ref(), req.query_text.as_deref())
            .map_err(|e| validation_error(&e))?;
        Some(value)
    } else {
        None
    };

    let query_text = if is_dynamic { req.query_text } else { None };
    let id = Uuid::new_v4();
    let now = Utc::now();
    let list = MarketingList {
        id,
        branch_id,
        name,
        list_type,
        query_text,
        criteria,
        is_dynamic: Some(is_dynamic),
        member_count: Some(0),
        description: None,
        contact_count: Some(0),
        created_at: Some(now),
        updated_at: Some(now),
        org_id: None,
        bot_id: None,
    };

    diesel::insert_into(marketing_lists::table)
        .values(&list)
        .execute(&mut conn)
        .map_err(|e| internal_error(&e, "create_list_insert"))?;

    Ok(Json(list))
}

pub async fn update_list(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    Json(req): Json<UpdateListRequest>,
) -> Result<Json<MarketingList>, ApiError> {
    let mut conn = state.conn.get().map_err(|e| internal_error(&e, "update_list_pool"))?;
    let branch_id = caller_branch(&state, &headers, &mut conn);
    // Reject a foreign id before touching any row (#2887).
    let existing = load_scoped_list(&mut conn, id, branch_id)
        .map_err(|e| internal_error(&e, "update_list_scope"))?
        .ok_or((StatusCode::NOT_FOUND, "List not found".to_string()))?;
    let now = Utc::now();

    let name = match req.name.as_deref() {
        Some(raw) => Some(clean_name(raw).map_err(|error| bad_request(&error))?),
        None => None,
    };
    let requested_type = match req.list_type.as_deref() {
        Some(raw) => Some(clean_list_type(raw).map_err(|error| bad_request(&error))?),
        None => None,
    };
    let is_dynamic = requested_type
        .as_deref()
        .map(|value| value == "dynamic")
        .unwrap_or_else(|| existing.list_type == "dynamic" || existing.is_dynamic == Some(true));
    if !is_dynamic && req.segment.is_some() {
        return Err(bad_request("Static lists cannot have a segment rule."));
    }
    let criteria = if is_dynamic && (req.segment.is_some() || req.query_text.is_some()) {
        let value = dynamic_segment_value(
            req.segment.as_ref(),
            req.query_text.as_deref().or(existing.query_text.as_deref()),
        )
        .map_err(|e| validation_error(&e))?;
        Some(value)
    } else if is_dynamic && requested_type.is_some() {
        let value = dynamic_segment_value(None, existing.query_text.as_deref())
            .map_err(|e| validation_error(&e))?;
        Some(value)
    } else {
        None
    };

    let scoped = || {
        marketing_lists::table
            .filter(marketing_lists::id.eq(id))
            .filter(marketing_lists::branch_id.eq(branch_id))
    };
    if let Some(name) = name {
        diesel::update(scoped())
            .set(marketing_lists::name.eq(name))
            .execute(&mut conn)
            .map_err(|e| internal_error(&e, "update_list_name"))?;
    }
    if let Some(list_type) = requested_type {
        diesel::update(scoped())
            .set(marketing_lists::list_type.eq(list_type))
            .execute(&mut conn)
            .map_err(|e| internal_error(&e, "update_list_type"))?;
    }
    if req.list_type.is_some() || req.segment.is_some() || req.query_text.is_some() {
        diesel::update(scoped())
            .set((
                marketing_lists::is_dynamic.eq(Some(is_dynamic)),
                marketing_lists::criteria.eq(criteria),
            ))
            .execute(&mut conn)
            .map_err(|e| internal_error(&e, "update_list_criteria"))?;
    }
    if is_dynamic {
        if let Some(query_text) = req.query_text {
            diesel::update(scoped())
                .set(marketing_lists::query_text.eq(Some(query_text)))
                .execute(&mut conn)
                .map_err(|e| internal_error(&e, "update_list_query_text"))?;
        }
    } else if req.query_text.is_some() || req.list_type.is_some() {
        diesel::update(scoped())
            .set(marketing_lists::query_text.eq(None::<String>))
            .execute(&mut conn)
            .map_err(|e| internal_error(&e, "update_list_clear_query"))?;
    }
    diesel::update(scoped())
        .set(marketing_lists::updated_at.eq(Some(now)))
        .execute(&mut conn)
        .map_err(|e| internal_error(&e, "update_list_timestamp"))?;

    get_list(State(state), headers, Path(id)).await
}

pub async fn delete_list(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let mut conn = state.conn.get().map_err(|e| internal_error(&e, "delete_list_pool"))?;
    let branch_id = caller_branch(&state, &headers, &mut conn);

    let deleted = conn
        .transaction::<usize, diesel::result::Error, _>(|conn| {
            let scoped = marketing_lists::table
                .filter(marketing_lists::id.eq(id))
                .filter(marketing_lists::branch_id.eq(branch_id))
                .select(marketing_lists::id)
                .first::<Uuid>(conn)
                .optional()?;
            if scoped.is_none() {
                return Ok(0);
            }
            diesel::delete(
                marketing_list_contacts::table
                    .filter(marketing_list_contacts::list_id.eq(id)),
            )
            .execute(conn)?;
            diesel::delete(
                marketing_lists::table
                    .filter(marketing_lists::id.eq(id))
                    .filter(marketing_lists::branch_id.eq(branch_id)),
            )
            .execute(conn)
        })
        .map_err(|e| internal_error(&e, "delete_list_delete"))?;
    if deleted == 0 {
        return Err((StatusCode::NOT_FOUND, "List not found".to_string()));
    }

    Ok(Json(json!({ "status": "deleted" })))
}

/// `POST /api/xrm/lists/:id/refresh` — replaces membership with the current
/// eligible set and records the refresh snapshot in `criteria.meta`.
pub async fn refresh_marketing_list(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
) -> Result<Json<Value>, ApiError> {
    let mut conn = state.conn.get().map_err(|e| internal_error(&e, "refresh_pool"))?;
    let branch_id = caller_branch(&state, &headers, &mut conn);

    let list = load_scoped_list(&mut conn, id, branch_id)
        .map_err(|e| internal_error(&e, "refresh_query"))?
        .ok_or((StatusCode::NOT_FOUND, "List not found".to_string()))?;
    if list.list_type != "dynamic" && list.is_dynamic != Some(true) {
        return Err(bad_request("Static lists do not have a segment rule to refresh."));
    }
    let resolved = stored_from_list(&list).map_err(|e| segment_error(&e))?;
    let current_members =
        member_count(&mut conn, id).map_err(|e| internal_error(&e, "refresh_member_count"))?;
    let drift = detect_stored_drift(&list, &resolved, current_members);
    let result = materialize_stored(&mut conn, branch_id, &list, &resolved)
        .map_err(|e| segment_error(&e))?;

    Ok(Json(json!({
        "status": "refreshed",
        "list_id": id,
        "matched_count": result.matched_count,
        "suppressed_count": result.suppressed_count,
        "member_count": result.member_count,
        "query_hash": result.query_hash,
        "last_refreshed_at": result.last_refreshed_at,
        "drift": drift,
    })))
}

/// `POST /api/xrm/lists/:id/preview` — side-effect-free counts, ten samples,
/// and the optional #4099 frequency split for the proposed send time.
pub async fn preview_list(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(id): Path<Uuid>,
    body: Option<Json<PreviewListRequest>>,
) -> Result<Json<Value>, ApiError> {
    let mut conn = state.conn.get().map_err(|e| internal_error(&e, "preview_pool"))?;
    let branch_id = caller_branch(&state, &headers, &mut conn);

    let list = load_scoped_list(&mut conn, id, branch_id)
        .map_err(|e| internal_error(&e, "preview_query"))?
        .ok_or((StatusCode::NOT_FOUND, "List not found".to_string()))?;
    let (segment, frequency, scheduled_at) = match body {
        Some(Json(request)) => (request.segment, request.frequency, request.scheduled_at),
        None => (None, None, None),
    };
    if segment.is_none() && list.list_type != "dynamic" && list.is_dynamic != Some(true) {
        let payload = crate::segment::static_list_preview(&mut conn, &list)
            .map_err(|e| internal_error(&e, "preview_static_list"))?;
        return Ok(Json(payload));
    }
    let stored = match segment {
        Some(value) => match segment::parse_stored_value(&value) {
            Ok(stored) => stored,
            Err(error) => return Err(validation_error(&error)),
        },
        None => {
            if list.list_type != "dynamic" && list.is_dynamic != Some(true) {
                return Err(bad_request("Static lists do not have a segment rule to preview."));
            }
            stored_from_list(&list).map_err(|e| segment_error(&e))?
        }
    };
    let preview = preview_stored(
        &mut conn,
        branch_id,
        &stored,
        frequency.as_ref(),
        scheduled_at,
    )
    .map_err(|e| segment_error(&e))?;
    let stored_members =
        member_count(&mut conn, id).map_err(|e| internal_error(&e, "preview_member_count"))?;
    let drift = detect_stored_drift(&list, &stored, stored_members);
    let segment_json = stored
        .to_json()
        .map_err(|e| internal_error(&e, "preview_segment_json"))?;

    Ok(Json(json!({
        "list_id": id,
        "segment": segment_json,
        "preview": preview,
        "drift": drift,
    })))
}

/// `GET /api/xrm/lists/segment/fields` — the field catalog the editor uses to
/// build valid conditions (kept in sync with the evaluator by construction).
pub async fn segment_fields() -> Json<Value> {
    Json(json!({ "fields": FIELD_CATALOG }))
}

/// `POST /api/xrm/segments/preview` — validates a recursive UI segment and
/// returns `{ matched, suppressed, matches }` (first ten) without writing any
/// membership row. Falls back to no data when the database pool is exhausted.
pub async fn segment_preview(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<WirePreviewRequest>,
) -> Result<Json<Value>, ApiError> {
    let mut conn = state.conn.get().map_err(|e| internal_error(&e, "segment_preview_pool"))?;
    // #3072 — scope the preview to the caller's verified branch, not the
    // global default bot scope. Otherwise a tenant's segment editor always
    // previews zero contacts because it queries the wrong branch.
    let branch_id = caller_branch(&state, &headers, &mut conn);
    let preview = segment::preview_wire_segment(&mut conn, branch_id, &request.segment)
        .map_err(|e| segment_error(&e))?;
    Ok(Json(json!({
        "matched": preview.matched,
        "suppressed": preview.suppressed,
        "matches": preview.matches,
    })))
}

#[cfg(test)]
mod tests;
