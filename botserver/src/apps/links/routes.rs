//! `GET /api/links`, the HTMX panel and the explicit-link write endpoints.
//!
//! One resolver, one panel: every suite app mounts `GET /api/ui/links` and
//! reads the same typed rows from `GET /api/links`. An invalid or unknown
//! subject is answered, never thrown: the JSON route returns a typed error,
//! the panel renders the labelled empty state.

use super::grammar::{parse_subject, EntityRef};
use super::html::{render_panel, render_placeholder};
use super::model::{Caller, RelatedPanel};
use super::resolve::{goal_endpoints_visible, resolve};
use axum::extract::{Extension, Query, State};
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use botcore::shared::state::AppState;
use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};
use diesel::RunQueryDsl;
use serde::Deserialize;
use serde_json::json;
use std::sync::Arc;
use uuid::Uuid;

const MAX_TITLE_LEN: usize = 500;

/// `subject=gb://contact/<id>` or `subject=contact:<id>`.
#[derive(Debug, Deserialize)]
pub struct LinksQuery {
    pub subject: Option<String>,
}

/// `DELETE /api/links?source=…&target=…`
#[derive(Debug, Deserialize)]
pub struct LinkDeleteQuery {
    pub source: Option<String>,
    pub target: Option<String>,
}

/// Body of `POST /api/links`.
#[derive(Debug, Deserialize)]
pub struct LinkBody {
    pub source: Option<String>,
    pub target: Option<String>,
    pub source_title: Option<String>,
    pub target_title: Option<String>,
}

type Principal = Option<Extension<crate::security::auth_api::types::AuthenticatedUser>>;

/// Builds the caller from the verified principal. An anonymous desktop caller
/// is pinned to the nil tenant, exactly like unified search.
fn caller_of(user: Principal) -> Caller {
    let Some(Extension(user)) = user else {
        return Caller::anonymous();
    };
    let is_admin = user
        .roles
        .iter()
        .any(|role| matches!(role, crate::security::auth_api::types::Role::Admin));
    Caller::for_tenant(Some(user.user_id), user.organization_id, is_admin)
}

/// Resolves one parsed reference off the async runtime.
async fn resolve_async(
    state: &Arc<AppState>,
    caller: Caller,
    reference: EntityRef,
) -> RelatedPanel {
    let pool = state.conn.clone();
    let fallback = reference.clone();
    tokio::task::spawn_blocking(move || match pool.get() {
        Ok(mut conn) => resolve(&mut conn, &caller, &reference),
        Err(error) => {
            log::warn!("links: DB pool error: {error}");
            RelatedPanel::unavailable(&reference)
        }
    })
    .await
    .unwrap_or_else(|error| {
        log::warn!("links: resolver task failed: {error}");
        RelatedPanel::unavailable(&fallback)
    })
}

/// Parses the `subject` query value, or answers the typed error.
fn parse_query(raw: Option<&str>) -> Result<EntityRef, Response> {
    let Some(raw) = raw else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "missing_subject" })),
        )
            .into_response());
    };
    parse_subject(raw).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_link" })),
        )
            .into_response()
    })
}

/// `GET /api/links?subject=…` — typed, permission-filtered rows.
pub async fn handle_links(
    State(state): State<Arc<AppState>>,
    Query(query): Query<LinksQuery>,
    user: Principal,
) -> Response {
    let reference = match parse_query(query.subject.as_deref()) {
        Ok(reference) => reference,
        Err(response) => return response,
    };
    let panel = resolve_async(&state, caller_of(user), reference).await;
    Json(panel).into_response()
}

/// `GET /api/ui/links?subject=…` — the shared panel fragment.
pub async fn handle_links_panel(
    State(state): State<Arc<AppState>>,
    Query(query): Query<LinksQuery>,
    user: Principal,
) -> Html<String> {
    let Some(raw) = query.subject.as_deref() else {
        return Html(render_placeholder());
    };
    let Ok(reference) = parse_subject(raw) else {
        return Html(render_placeholder());
    };
    let panel = resolve_async(&state, caller_of(user), reference).await;
    Html(render_panel(&panel))
}

fn clamped_title(value: Option<&str>, fallback: &str) -> String {
    let text = value.unwrap_or_default().trim();
    if text.is_empty() {
        fallback.to_string()
    } else {
        text.chars().take(MAX_TITLE_LEN).collect()
    }
}

fn bad_request(code: &'static str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": code }))).into_response()
}

fn unavailable(code: &'static str) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(json!({ "error": code })),
    )
        .into_response()
}

/// `POST /api/links` — records an explicit edge in the caller's tenant.
pub async fn handle_link_create(
    State(state): State<Arc<AppState>>,
    user: Principal,
    Json(body): Json<LinkBody>,
) -> Response {
    let (Some(source), Some(target)) = (body.source.as_deref(), body.target.as_deref()) else {
        return bad_request("missing_endpoint");
    };
    let (Ok(source), Ok(target)) = (parse_subject(source), parse_subject(target)) else {
        return bad_request("invalid_link");
    };
    if source.link() == target.link() {
        return bad_request("self_link");
    }
    let caller = caller_of(user);
    let org = caller.org_id.unwrap_or_else(Uuid::nil);
    let source_title = clamped_title(body.source_title.as_deref(), source.kind().as_str());
    let target_title = clamped_title(body.target_title.as_deref(), target.kind().as_str());
    let source_link = source.link();
    let target_link = target.link();
    let pool = state.conn.clone();
    let created = tokio::task::spawn_blocking(move || {
        let Ok(mut conn) = pool.get() else {
            return Some(false);
        };
        if !goal_endpoints_visible(&mut conn, &caller, &source, &target) {
            return None;
        }
        let stored = diesel::sql_query(
            "INSERT INTO entity_links \
             (org_id, source_kind, source_id, source_title, target_kind, target_id, target_title, created_by) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
             ON CONFLICT (org_id, source_kind, source_id, target_kind, target_id) DO NOTHING",
        )
        .bind::<SqlUuid, _>(org)
        .bind::<Text, _>(source.kind().as_str())
        .bind::<Text, _>(source.id())
        .bind::<Text, _>(source_title)
        .bind::<Text, _>(target.kind().as_str())
        .bind::<Text, _>(target.id())
        .bind::<Text, _>(target_title)
        .bind::<Nullable<SqlUuid>, _>(caller.user_id)
        .execute(&mut conn)
        .is_ok();
        Some(stored)
    })
    .await
    .unwrap_or(Some(false));
    let Some(created) = created else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "endpoint_not_found" }))).into_response();
    };
    if created {
        (
            StatusCode::OK,
            Json(json!({ "ok": true, "source": source_link, "target": target_link })),
        )
            .into_response()
    } else {
        unavailable("link_store_unavailable")
    }
}

/// `DELETE /api/links?source=…&target=…` — removes the edge in either
/// direction inside the caller's tenant.
pub async fn handle_link_delete(
    State(state): State<Arc<AppState>>,
    Query(query): Query<LinkDeleteQuery>,
    user: Principal,
) -> Response {
    let (Some(source), Some(target)) = (query.source.as_deref(), query.target.as_deref()) else {
        return bad_request("missing_endpoint");
    };
    let (Ok(source), Ok(target)) = (parse_subject(source), parse_subject(target)) else {
        return bad_request("invalid_link");
    };
    let caller = caller_of(user);
    let org = caller.org_id.unwrap_or_else(Uuid::nil);
    let source_link = source.link();
    let target_link = target.link();
    let pool = state.conn.clone();
    let removed = tokio::task::spawn_blocking(move || {
        let Ok(mut conn) = pool.get() else {
            return Some(false);
        };
        if !goal_endpoints_visible(&mut conn, &caller, &source, &target) {
            return None;
        }
        let stored = diesel::sql_query(
            "DELETE FROM entity_links WHERE org_id = $1 AND \
             ((source_kind = $2 AND source_id = $3 AND target_kind = $4 AND target_id = $5) \
              OR (source_kind = $4 AND source_id = $5 AND target_kind = $2 AND target_id = $3))",
        )
        .bind::<SqlUuid, _>(org)
        .bind::<Text, _>(source.kind().as_str())
        .bind::<Text, _>(source.id())
        .bind::<Text, _>(target.kind().as_str())
        .bind::<Text, _>(target.id())
        .execute(&mut conn)
        .is_ok();
        Some(stored)
    })
    .await
    .unwrap_or(Some(false));
    let Some(removed) = removed else {
        return (StatusCode::NOT_FOUND, Json(json!({ "error": "endpoint_not_found" }))).into_response();
    };
    if removed {
        (
            StatusCode::OK,
            Json(json!({ "ok": true, "source": source_link, "target": target_link })),
        )
            .into_response()
    } else {
        unavailable("link_store_unavailable")
    }
}

/// Registers the link routes.
pub fn configure_links_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/links",
            get(handle_links)
                .post(handle_link_create)
                .delete(handle_link_delete),
        )
        .route("/api/ui/links", get(handle_links_panel))
}

#[cfg(test)]
#[path = "routes_tests.rs"]
mod routes_tests;
