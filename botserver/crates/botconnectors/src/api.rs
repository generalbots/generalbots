use crate::models::{ConnectBody, ItemRow};
use crate::{acl, audit, registry, schema, sync};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    routing::{delete, get, post},
    Json, Router,
};
use botcore::shared::state::AppState;
use botsecurity_core::verified_jwt::{bearer_token, verify_saas_jwt, VerifiedJwt};
use diesel::prelude::*;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

const DEFAULT_SEARCH_LIMIT: i64 = 25;
const MAX_SEARCH_LIMIT: i64 = 100;

/// Authenticated admin principal, or an HTTP error (#2748).
///
/// No claim is read until [`verify_saas_jwt`] has checked the HS256 signature
/// (constant-time HMAC), `exp`/`nbf` and the subject. A token whose payload was
/// written by the caller — `alg:none`, tampered, foreign-key or expired — never
/// reaches `roles`, `sub` or `org_id`, so it cannot grant admin or name another
/// user's tenant. Roles are taken from the signed claims only; when the token
/// carries no role the caller is a plain user, never an admin.
fn verified_admin(headers: &HeaderMap) -> Result<VerifiedJwt, (StatusCode, String)> {
    let token = bearer_token(headers).ok_or_else(|| {
        (
            StatusCode::UNAUTHORIZED,
            "Bearer token required".to_string(),
        )
    })?;
    let claims = verify_saas_jwt(token).map_err(|reason| {
        tracing::warn!(target: "botconnectors", reason = %reason, "connector admin token rejected");
        (StatusCode::UNAUTHORIZED, "Valid JWT required".to_string())
    })?;
    if !claims
        .roles
        .iter()
        .any(|role| role.eq_ignore_ascii_case("admin"))
    {
        return Err((
            StatusCode::FORBIDDEN,
            "Administrator access required".to_string(),
        ));
    }
    Ok(claims)
}

/// Caller identity from the verified principal. Suite subjects are the stable
/// UUID derived at login, matching the `user_id` used by the ACL table.
fn verified_user_id(claims: &VerifiedJwt) -> Result<Uuid, (StatusCode, String)> {
    Uuid::parse_str(&claims.sub).map_err(|_| {
        (
            StatusCode::UNAUTHORIZED,
            "Invalid token subject".to_string(),
        )
    })
}

fn sha256_hex(input: &str) -> String {
    let digest = Sha256::digest(input.as_bytes());
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn db_conn(
    state: &Arc<AppState>,
) -> Result<
    diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<PgConnection>>,
    (StatusCode, String),
> {
    state
        .conn
        .get()
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, format!("DB pool: {e}")))
}

/// Workspace (organization) that owns a connector connection (#3580).
///
/// Every read and mutation is bound to the admin's verified `org_id`. A
/// connector id is not a capability: holding one from another workspace must
/// not list it, sync it, or disconnect it. The claim is taken from the signed
/// token only — never from the request path or body.
fn admin_org(admin: &VerifiedJwt) -> Result<Uuid, (StatusCode, String)> {
    admin.org_id.ok_or_else(|| {
        (
            StatusCode::BAD_REQUEST,
            "Organization claim required".to_string(),
        )
    })
}

/// Workspace plus owner: a grant belongs to both, so an id that names a
/// connection in someone else's workspace (or another admin's grant in the
/// same workspace) matches no row.
fn admin_scope(admin: &VerifiedJwt) -> Result<(Uuid, Uuid), (StatusCode, String)> {
    Ok((admin_org(admin)?, verified_user_id(admin)?))
}

/// Vault path of a grant. Both the workspace and the owner are in the path, so
/// two users can never collide on the same connection id — and a reauthorized
/// connection, which gets a fresh id, can never inherit the old secret path.
pub(crate) fn vault_ref_for(org: Uuid, owner: Uuid, connection_id: Uuid) -> String {
    format!("secret/gbo/connectors/{org}/{owner}/{connection_id}")
}

async fn list_connections(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, (StatusCode, String)> {
    let admin = verified_admin(&headers)?;
    let (org, owner) = admin_scope(&admin)?;
    let mut conn = db_conn(&state)?;
    use schema::connector_connections::dsl::*;

    let rows: Vec<crate::models::ConnectionRow> = connector_connections
        .filter(org_id.eq(org).and(user_id.eq(Some(owner))))
        .order(created_at.desc())
        .limit(200)
        .load(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Query connections: {e}"),
            )
        })?;

    let connections: Vec<Value> = rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "id": row.id, "org_id": row.org_id, "kind": row.kind,
                "display_name": row.display_name, "status": row.status,
                "last_sync_at": row.last_sync_at,
                "has_credentials": !row.vault_token_ref.is_empty(),
                "created_at": row.created_at, "updated_at": row.updated_at,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "connections": connections })))
}

async fn create_connection(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<ConnectBody>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let admin = verified_admin(&headers)?;
    if registry::connector_for_kind(body.kind.trim()).is_none() {
        return Err((
            StatusCode::BAD_REQUEST,
            format!(
                "Unsupported connector kind; available: {:?}",
                registry::registered_kinds()
            ),
        ));
    }
    // Tenant scope comes from the verified token, never from the request body.
    let (org, owner) = admin_scope(&admin)?;
    if body.credentials.as_object().is_none() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Credentials must be a JSON object".to_string(),
        ));
    }

    let connection_id = Uuid::new_v4();
    let vault_ref = vault_ref_for(org, owner, connection_id);
    registry::store_credentials(&vault_ref, &body.credentials)
        .await
        .map_err(|e| {
            tracing::error!("botconnectors: credential store failed on create: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to persist credentials".to_string(),
            )
        })?;

    let mut conn = db_conn(&state)?;
    use schema::connector_connections::dsl::*;
    diesel::insert_into(connector_connections)
        .values((
            id.eq(connection_id),
            org_id.eq(org),
            user_id.eq(Some(owner)),
            kind.eq(body.kind.trim()),
            display_name.eq(body
                .display_name
                .as_deref()
                .filter(|d| !d.trim().is_empty())),
            vault_token_ref.eq(&vault_ref),
            status.eq("connected"),
            cursors.eq(serde_json::json!({})),
        ))
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Create connection: {e}"),
            )
        })?;

    tracing::info!(target: "botconnectors", connection_id = %connection_id, kind = %body.kind, org_id = %org, "connector connection created");
    Ok(Json(serde_json::json!({
        "status": "created", "id": connection_id, "kind": body.kind.trim(),
    })))
}

/// Purge only rows whose connection is in the caller's workspace and belongs
/// to the caller. The `EXISTS` guard keeps the deletion harmless when the id
/// is foreign.
pub(crate) const PURGE_ITEMS_SCOPED_SQL: &str = "DELETE FROM indexed_items \
     WHERE connection_id = $1 AND EXISTS (SELECT 1 FROM connector_connections c \
     WHERE c.id = $1 AND c.org_id = $2 AND c.user_id = $3)";

/// Disconnect only the caller's row; an affected count of zero is a 404.
pub(crate) const DISCONNECT_SCOPED_SQL: &str = "UPDATE connector_connections \
     SET status = 'disconnected', updated_at = NOW() \
     WHERE id = $1 AND org_id = $2 AND user_id = $3";

/// Resolve the grant to delete only inside the caller's workspace.
pub(crate) const LOAD_VAULT_REF_SCOPED_SQL: &str = "SELECT vault_token_ref \
     FROM connector_connections WHERE id = $1 AND org_id = $2 AND user_id = $3";

/// Drop the now-revoked reference after the secret is deleted, so the row can
/// never be used to resolve a stale token again.
pub(crate) const CLEAR_VAULT_REF_SCOPED_SQL: &str = "UPDATE connector_connections \
     SET vault_token_ref = '' WHERE id = $1 AND org_id = $2 AND user_id = $3";

async fn sync_connection_route(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(connection_id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let admin = verified_admin(&headers)?;
    let (org, owner) = admin_scope(&admin)?;

    // #3580 — `sync_connection` binds `org_id` and `user_id` in its load, so a
    // foreign id is a 404 and never reaches credential resolution or the
    // upstream provider.
    let outcome = sync::sync_connection(&state, connection_id, org, owner).await?;
    Ok(Json(serde_json::to_value(outcome).map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Outcome encode failed".to_string(),
        )
    })?))
}

async fn delete_connection(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(connection_id): Path<Uuid>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let admin = verified_admin(&headers)?;
    let (org, owner) = admin_scope(&admin)?;
    let mut conn = db_conn(&state)?;

    let purged = diesel::sql_query(PURGE_ITEMS_SCOPED_SQL)
        .bind::<diesel::sql_types::Uuid, _>(connection_id)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .bind::<diesel::sql_types::Uuid, _>(owner)
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Purge items: {e}"),
            )
        })?;

    let updated = diesel::sql_query(DISCONNECT_SCOPED_SQL)
        .bind::<diesel::sql_types::Uuid, _>(connection_id)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .bind::<diesel::sql_types::Uuid, _>(owner)
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Disconnect: {e}"),
            )
        })?;

    if updated == 0 {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Connector connection {connection_id} not found"),
        ));
    }

    let grant = load_vault_ref(&mut conn, connection_id, org, owner);
    let had_grant = grant.as_deref().is_some_and(|row| !row.trim().is_empty());
    if let Some(row) = grant.as_deref().filter(|row| !row.trim().is_empty()) {
        registry::delete_credentials(row).await;
    }
    // #3580 — clear the reference even when there was no grant, so a stale
    // path can never be resolved after the connection was disconnected.
    diesel::sql_query(CLEAR_VAULT_REF_SCOPED_SQL)
        .bind::<diesel::sql_types::Uuid, _>(connection_id)
        .bind::<diesel::sql_types::Uuid, _>(org)
        .bind::<diesel::sql_types::Uuid, _>(owner)
        .execute(&mut conn)
        .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Clear grant reference: {e}"),
            )
        })?;

    Ok(Json(serde_json::json!({
        "status": "disconnected", "id": connection_id, "items_purged": purged as i64,
        "tokens_cleared": had_grant,
    })))
}

fn load_vault_ref(
    conn: &mut PgConnection,
    connection_id: Uuid,
    org_id: Uuid,
    user_id: Uuid,
) -> Option<String> {
    #[derive(diesel::QueryableByName)]
    struct RefRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        vault_token_ref: String,
    }
    diesel::sql_query(LOAD_VAULT_REF_SCOPED_SQL)
        .bind::<diesel::sql_types::Uuid, _>(connection_id)
        .bind::<diesel::sql_types::Uuid, _>(org_id)
        .bind::<diesel::sql_types::Uuid, _>(user_id)
        .get_result::<RefRow>(conn)
        .optional()
        .ok()
        .flatten()
        .map(|r| r.vault_token_ref)
}

async fn search_connectors(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<Value>, (StatusCode, String)> {
    let admin = verified_admin(&headers)?;
    let user_id = verified_user_id(&admin)?;
    let org = admin_org(&admin)?;

    let q = params
        .get("q")
        .map(|s| s.trim().to_string())
        .unwrap_or_else(String::new);
    if q.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Query parameter 'q' is required".to_string(),
        ));
    }
    let limit = params
        .get("limit")
        .and_then(|l| l.parse::<i64>().ok())
        .map(|l| l.clamp(1, MAX_SEARCH_LIMIT))
        .unwrap_or(DEFAULT_SEARCH_LIMIT);
    let sources: Option<Vec<String>> = match params.get("sources").map(|s| s.trim()) {
        Some(raw) if !raw.is_empty() => Some(
            raw.split(',')
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty())
                .collect(),
        ),
        _ => None,
    };

    let mut conn = db_conn(&state)?;
    let items: Vec<ItemRow> =
        acl::search_visible(&mut conn, user_id, org, &q, sources.clone(), limit).map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Search failed: {e}"),
            )
        })?;

    let sources_hit: Vec<String> = sources.unwrap_or_else(|| {
        registry::registered_kinds()
            .into_iter()
            .map(|k| k.to_string())
            .collect()
    });
    audit::audit_query(
        &mut conn,
        Some(user_id),
        &sha256_hex(&q),
        &sources_hit,
        items.len(),
    );

    Ok(Json(serde_json::json!({
        "query": { "q_hash": sha256_hex(&q), "sources": sources_hit, "limit": limit },
        "count": items.len(),
        "items": items,
    })))
}

pub fn configure() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/connectors",
            get(list_connections).post(create_connection),
        )
        .route("/api/connectors/:id/sync", post(sync_connection_route))
        .route("/api/connectors/:id", delete(delete_connection))
        .route("/api/connectors/search", get(search_connectors))
}

#[cfg(test)]
#[path = "api_tests.rs"]
mod tests;
