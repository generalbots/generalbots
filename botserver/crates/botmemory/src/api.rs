//! Memory HTTP surface (routes per the shared API contract):
//! - `GET    /api/memory/items?kind=&q=&scope=&offset=` — filtered listing
//! - `GET    /api/memory/items/{id}`                   — one visible item (review)
//! - `POST   /api/memory/items`                        — create (dedupe aware)
//! - `PUT    /api/memory/items/{id}`                   — partial update / pin
//! - `DELETE /api/memory/items/{id}`                   — delete owned row
//! - `POST   /api/memory/import`                       — bulk import / dry-run
//! - `GET    /api/memory/export`                       — export live memories
//!
//! Authorization is owner-only: reads and writes require a **verified** JWT and
//! target rows owned by the caller. Branch-shared rows (`scope = 'branch'`)
//! additionally appear in listings when their branch matches the verified
//! branch claim; writes never cross ownership.
//!
//! #2123 — the bearer token used to be base64-decoded on its own, so a forged
//! payload (`alg: none`, or any key) chose its own `sub`, `org_id` and
//! `branch_id`. [`botsecurity_core::verified_jwt::verify_saas_jwt`] checks the
//! HS256 signature in constant time, the algorithm and the `exp`/`nbf` window
//! before a single claim is read; anything it refuses is a 401.

use std::collections::HashMap;
use std::sync::Arc;

use axum::{
    extract::{Extension, Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Json, Router,
};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use botsecurity_core::scope::{branch_from_claim, branch_from_jwt, credential_token};
use botsecurity_core::tenant::org_from_request;
use botsecurity_core::verified_jwt::verify_saas_jwt;
use diesel::{PgConnection, RunQueryDsl};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::models::{ImportBody, MemoryBody, UpdateMemoryBody};
use crate::store::{self, DedupeOutcome};
use crate::MemoryService;

/// The caller identity carried by a token whose signature and expiry verified.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Caller {
    user_id: Uuid,
    org_id: Option<Uuid>,
    branch_id: Option<Uuid>,
}

/// Maps a verified `sub` to the owner id used by memory rows. Cloud-login
/// JWTs carry either a UUID or a Zitadel user id; the latter is mapped to the
/// same UUIDv5 the auth provider uses (`Uuid::new_v5(NAMESPACE_DNS,
/// "zitadel:{sub}")`), so an admin with a Zitadel subject sees their own rows
/// instead of a 401. This never invents a tenant scope: `org_id`/`branch_id`
/// still come only from the verified claims.
fn stable_user_uuid(sub: &str) -> Uuid {
    let trimmed = sub.trim();
    match Uuid::parse_str(trimmed) {
        Ok(id) => id,
        Err(_) => Uuid::new_v5(
            &Uuid::NAMESPACE_DNS,
            format!("zitadel:{trimmed}").as_bytes(),
        ),
    }
}

/// Resolves the caller from a verified bearer header or the HttpOnly
/// `gb-access-token` cookie, or `None`.
///
/// Fails closed: an unverifiable token (wrong key, `alg: none`, expired,
/// missing `exp`, malformed) yields `None`, never the unverified payload.
fn caller_from_headers(headers: &HeaderMap) -> Option<Caller> {
    let verified = verify_saas_jwt(&credential_token(headers)?).ok()?;
    let user_id = stable_user_uuid(&verified.sub);
    if verified.sub.trim().is_empty() || user_id.is_nil() {
        return None;
    }
    Some(Caller {
        user_id,
        org_id: verified.org_id,
        branch_id: verified.branch_id,
    })
}

/// Prefer the identity the auth middleware already verified (bearer, query or
/// the HttpOnly `gb-access-token` cookie). Fall back to the verified header /
/// cookie path so native and cookie-only clients resolve the same tenant
/// claims. Branch claims come only from verified tokens; opaque suite sessions
/// are completed from the user's workspace binding after a DB connection is
/// acquired.
fn require_caller(
    headers: &HeaderMap,
    user: &AuthenticatedUser,
) -> Result<Caller, (StatusCode, String)> {
    if user.is_authenticated() && user.user_id != Uuid::nil() {
        // The middleware's authenticated identity does not carry a branch
        // field. Recover it only from a verified bearer token that resolves to
        // the same user and organization; otherwise branch-shared rows must
        // stay invisible to this request.
        let branch_id = caller_from_headers(headers)
            .filter(|caller| {
                caller.user_id == user.user_id && caller.org_id == user.organization_id
            })
            .and_then(|caller| caller.branch_id);
        return Ok(Caller {
            user_id: user.user_id,
            org_id: user.organization_id.or_else(|| org_from_request(headers)),
            branch_id: branch_from_claim(headers),
        });
    }
    caller_from_headers(headers).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            "Authentication required".to_string(),
        )
    })
}

/// Completes branch/org scope for callers the middleware authenticated from an
/// opaque session cookie: the branch comes from the user's verified workspace
/// binding (or the signed claim when present), never from request parameters.
fn complete_caller(caller: &mut Caller, headers: &HeaderMap, conn: &mut PgConnection) {
    if caller.branch_id.is_none() {
        caller.branch_id = branch_from_jwt(headers, conn);
    }
    if caller.org_id.is_none() {
        caller.org_id =
            org_from_request(headers).or_else(|| org_for_branch(conn, caller.branch_id));
    }
}

fn org_for_branch(conn: &mut PgConnection, branch_id: Option<Uuid>) -> Option<Uuid> {
    let branch_id = branch_id?;
    #[derive(diesel::QueryableByName)]
    struct OrgRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        org_id: Uuid,
    }
    diesel::sql_query("SELECT org_id FROM branches WHERE id = $1")
        .bind::<diesel::sql_types::Uuid, _>(branch_id)
        .get_result::<OrgRow>(conn)
        .ok()
        .map(|row| row.org_id)
}

fn resolve_caller(
    headers: &HeaderMap,
    user: &AuthenticatedUser,
    conn: &mut PgConnection,
) -> Result<Caller, (StatusCode, String)> {
    let mut caller = require_caller(headers, user)?;
    complete_caller(&mut caller, headers, conn);
    Ok(caller)
}

fn internal(context: &str, err: impl std::fmt::Display) -> (StatusCode, String) {
    tracing::error!("memory {context} failed: {err}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Memory service error".to_string(),
    )
}

pub fn configure_routes() -> Router<Arc<MemoryService>> {
    Router::new()
        .route("/api/memory/items", get(list_items).post(create_item))
        .route(
            "/api/memory/items/:id",
            get(get_item).put(update_item).delete(delete_item),
        )
        .route("/api/memory/import", post(import_items))
        .route("/api/memory/export", get(export_items))
}

/// `GET /api/memory/items?kind=&q=&scope=&offset=`
async fn list_items(
    State(service): State<Arc<MemoryService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let filter = store::ListFilter {
        kind: params.get("kind").map(String::as_str),
        q: params.get("q").map(String::as_str),
        scope: params.get("scope").map(String::as_str),
    };
    let offset = params
        .get("offset")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0);

    let items = {
        let mut conn = service.pool.get().map_err(|e| internal("db pool", e))?;
        let caller = resolve_caller(&headers, &user, &mut conn)?;
        store::list(&mut conn, caller.user_id, caller.branch_id, filter, offset)
            .map_err(|e| internal("list", e))?
    };

    Ok(Json(
        json!({ "items": items, "limit": store::LIST_LIMIT, "offset": offset }),
    ))
}

/// `GET /api/memory/items/{id}`
///
/// Returns one live memory the caller may see: an owned row, or a
/// branch-shared row whose branch matches the verified claim. The review panel
/// calls this before attaching the item to a Chat message, so a row removed in
/// another window is never handed over as a stale reference.
async fn get_item(
    State(service): State<Arc<MemoryService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(memory_id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let memory = {
        let mut conn = service.pool.get().map_err(|e| internal("db pool", e))?;
        let caller = resolve_caller(&headers, &user, &mut conn)?;
        store::get_visible(&mut conn, memory_id, caller.user_id, caller.branch_id)
            .map_err(|e| internal("get", e))?
    };

    match memory {
        Some(memory) => Ok(Json(json!({ "memory": memory }))),
        None => Err((StatusCode::NOT_FOUND, "Memory not found".to_string())),
    }
}

/// `POST /api/memory/items`
async fn create_item(
    State(service): State<Arc<MemoryService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(body): Json<MemoryBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let scope = crate::models::ensure_scope(&body.scope).map_err(bad_request)?;
    let kind = crate::models::ensure_kind(&body.kind).map_err(bad_request)?;
    let content = crate::models::ensure_content(&body.content).map_err(bad_request)?;

    let outcome = {
        let mut conn = service.pool.get().map_err(|e| internal("db pool", e))?;
        let caller = resolve_caller(&headers, &user, &mut conn)?;
        store::insert(
            &mut conn,
            store::NewMemory {
                org_id: caller.org_id,
                branch_id: caller.branch_id,
                owner_user_id: caller.user_id,
                scope: &scope,
                kind: &kind,
                content: &content,
                source: "manual",
                confidence: 0.9,
                pinned: body.pinned,
            },
        )
        .map_err(|e| internal("create", e))?
    };

    let memory = match outcome {
        DedupeOutcome::Created(row) => labeled_memory("created", row),
        DedupeOutcome::Superseded { memory, .. } => labeled_memory("superseded", memory),
        DedupeOutcome::Skipped(row) => labeled_memory("skipped_existing", row),
    };
    Ok(Json(memory))
}

/// `PUT /api/memory/items/{id}`
async fn update_item(
    State(service): State<Arc<MemoryService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(memory_id): Path<Uuid>,
    Json(body): Json<UpdateMemoryBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let patch = store::MemoryPatch {
        scope: match body.scope.as_deref() {
            Some(raw) => Some(crate::models::ensure_scope(raw).map_err(bad_request)?),
            None => None,
        },
        kind: match body.kind.as_deref() {
            Some(raw) => Some(crate::models::ensure_kind(raw).map_err(bad_request)?),
            None => None,
        },
        content: match body.content.as_deref() {
            Some(raw) => Some(crate::models::ensure_content(raw).map_err(bad_request)?),
            None => None,
        },
        pinned: body.pinned,
    };

    let updated = {
        let mut conn = service.pool.get().map_err(|e| internal("db pool", e))?;
        let caller = resolve_caller(&headers, &user, &mut conn)?;
        store::update(&mut conn, memory_id, caller.user_id, &patch)
            .map_err(|e| internal("update", e))?
    };

    match updated {
        Some(memory) => Ok(Json(json!({ "memory": memory }))),
        None => Err((StatusCode::NOT_FOUND, "Memory not found".to_string())),
    }
}

/// `DELETE /api/memory/items/{id}`
async fn delete_item(
    State(service): State<Arc<MemoryService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Path(memory_id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let deleted = {
        let mut conn = service.pool.get().map_err(|e| internal("db pool", e))?;
        let caller = resolve_caller(&headers, &user, &mut conn)?;
        store::delete(&mut conn, memory_id, caller.user_id).map_err(|e| internal("delete", e))?
    };
    if !deleted {
        return Err((StatusCode::NOT_FOUND, "Memory not found".to_string()));
    }
    Ok(Json(json!({ "status": "deleted", "id": memory_id })))
}

/// `POST /api/memory/import`
async fn import_items(
    State(service): State<Arc<MemoryService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(body): Json<ImportBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
    if body.items.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "items must not be empty".to_string(),
        ));
    }

    let report = {
        let mut conn = service.pool.get().map_err(|e| internal("db pool", e))?;
        let caller = resolve_caller(&headers, &user, &mut conn)?;
        crate::import::import(
            &mut conn,
            caller.user_id,
            caller.org_id,
            caller.branch_id,
            &body.items,
            body.dry_run,
        )
        .map_err(|e| internal("import", e))?
    };

    Ok(Json(json!({ "report": report, "dry_run": body.dry_run })))
}

/// `GET /api/memory/export`
async fn export_items(
    State(service): State<Arc<MemoryService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, String)> {
    let items = {
        let mut conn = service.pool.get().map_err(|e| internal("db pool", e))?;
        let caller = resolve_caller(&headers, &user, &mut conn)?;
        store::export_all(&mut conn, caller.user_id).map_err(|e| internal("export", e))?
    };

    Ok(Json(json!({ "items": items, "count": items.len() })))
}

fn labeled_memory(status: &str, memory: crate::models::UserMemory) -> Value {
    json!({ "status": status, "memory": memory })
}

fn bad_request(message: String) -> (StatusCode, String) {
    (StatusCode::BAD_REQUEST, message)
}

#[cfg(test)]
#[path = "api_tests.rs"]
mod api_tests;
