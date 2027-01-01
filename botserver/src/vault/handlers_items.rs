//! Vault item metadata handlers (#3321): list, detail, create, update, share
//! and delete. Secret writes and reads live in `handlers_secrets.rs`.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Extension;
use axum::Json;
use diesel::prelude::*;
use diesel::sql_types::{Array, Bool, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use botcore::shared::state::AppState;
use botcoresecrets::SecretsManager;
use botintegrations::credential_store::{delete_unreferenced_item, ItemDeletion};
use botsecurity::auth::AuthenticatedUser;

use super::acl::{access_for, load_item};
use super::models::{
    audit, caller_org, db_error, error, normalize_metadata, normalize_optional, normalize_tags,
    request_ip, valid_category, valid_status, vault_path_for, ApiError, AuditEvent,
    CreateItemRequest, ListQuery, UpdateItemRequest, VaultItem,
};

const ITEM_SELECT: &str = "SELECT v.id, v.org_id, v.branch_id, v.owner_user_id, \
    COALESCE(u.username, '') AS owner_username, v.name, v.category, v.environment, \
    v.username, v.url, v.notes, v.status, v.expires_at, v.last_rotated_at, \
    v.credential_version, v.tags, v.metadata, v.vault_path, v.secret_present, \
    v.created_at, v.updated_at \
    FROM vault_items v LEFT JOIN users u ON u.id = v.owner_user_id";

fn page(value: Option<i64>, default: i64, max: i64) -> i64 {
    value.unwrap_or(default).clamp(0, max)
}

fn reference_count(
    conn: &mut PgConnection,
    org: Uuid,
    item_id: Uuid,
) -> Result<i64, ApiError> {
    #[derive(QueryableByName)]
    struct CountRow {
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        count: i64,
    }
    let item_text = item_id.to_string();
    let vault_ref = format!("vault_item:{item_id}");
    let row: CountRow = diesel::sql_query(
        "SELECT COUNT(*)::bigint AS count FROM integration_connections \
         WHERE org_id = $1 \
           AND (configuration->>'vault_item_id' = $2 \
                OR configuration->>'vault_ref' = $3)",
    )
    .bind::<SqlUuid, _>(org)
    .bind::<Text, _>(&item_text)
    .bind::<Text, _>(&vault_ref)
    .get_result(conn)
    .map_err(db_error)?;
    Ok(row.count)
}

pub async fn list_items(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Query(query): Query<ListQuery>,
) -> Result<Json<Value>, ApiError> {
    if query
        .category
        .as_deref()
        .is_some_and(|c| !valid_category(c))
    {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    if query.status.as_deref().is_some_and(|s| !valid_status(s)) {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    let limit = page(query.limit, 50, 200).max(1);
    let offset = page(query.offset, 0, 100_000);
    let search = normalize_optional(query.q);
    let category = normalize_optional(query.category);
    let status = normalize_optional(query.status);
    let environment = normalize_optional(query.environment);
    let admin = user.is_admin();
    let org = caller_org(&user);
    let user_id = user.user_id;

    let mut conn = state.conn.get().map_err(db_error)?;
    let sql = format!(
        "{ITEM_SELECT} \
         WHERE v.org_id = $1 \
           AND ($2 IS NULL OR v.name ILIKE '%' || $2 || '%' \
                OR COALESCE(v.username, '') ILIKE '%' || $2 || '%') \
           AND ($3 IS NULL OR v.category = $3) \
           AND ($4 IS NULL OR v.status = $4) \
           AND ($5 IS NULL OR v.environment = $5) \
           AND ($6 OR v.owner_user_id = $7 \
                OR EXISTS (SELECT 1 FROM vault_item_shares s \
                           WHERE s.item_id = v.id AND s.user_id = $7)) \
         ORDER BY v.updated_at DESC, v.id ASC LIMIT $8 OFFSET $9"
    );
    let rows: Vec<VaultItem> = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org)
        .bind::<Nullable<Text>, _>(search)
        .bind::<Nullable<Text>, _>(category)
        .bind::<Nullable<Text>, _>(status)
        .bind::<Nullable<Text>, _>(environment)
        .bind::<Bool, _>(admin)
        .bind::<SqlUuid, _>(user_id)
        .bind::<diesel::sql_types::BigInt, _>(limit)
        .bind::<diesel::sql_types::BigInt, _>(offset)
        .load(&mut conn)
        .map_err(db_error)?;

    let mut items = Vec::with_capacity(rows.len());
    for row in rows {
        // Only shared rows need an extra share-role lookup.
        let access = if admin || row.owner_user_id == user_id {
            super::acl::evaluate(&row, &user, None)
        } else {
            access_for(&mut conn, &row, &user)?
        };
        if access.can_view {
            let mut response = row.to_response(access.can_reveal, access.can_manage);
            response.reference_count = reference_count(&mut conn, org, row.id)?;
            items.push(response);
        }
    }
    Ok(Json(
        json!({ "items": items, "limit": limit, "offset": offset, "can_import": admin }),
    ))
}

pub async fn get_item(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(item_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let org = caller_org(&user);
    let mut conn = state.conn.get().map_err(db_error)?;
    let item = load_item(&mut conn, org, item_id)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;
    let access = access_for(&mut conn, &item, &user)?;
    if !access.can_view {
        audit(
            &mut conn,
            AuditEvent {
                item_id: Some(item.id),
                org_id: org,
                user: Some(&user),
                action: "list_denied",
                allowed: false,
                reason: Some("view"),
                ip: request_ip(&headers).as_deref(),
                metadata: json!({}),
            },
        );
        return Err(error(StatusCode::NOT_FOUND, "not_found"));
    }
    let mut response = item.to_response(access.can_reveal, access.can_manage);
    response.reference_count = reference_count(&mut conn, org, item.id)?;
    Ok(Json(json!(response)))
}

pub async fn create_item(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(req): Json<CreateItemRequest>,
) -> Result<Json<Value>, ApiError> {
    let name = req.name.trim().to_string();
    if name.is_empty() || name.len() > 200 {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    let category = req.category.unwrap_or_else(|| "app".to_string());
    if !valid_category(&category) {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    let environment =
        normalize_optional(Some(req.environment.unwrap_or_else(|| "prod".to_string())))
            .unwrap_or_else(|| "prod".to_string());
    if environment.len() > 20 {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    let item_id = Uuid::new_v4();
    let vault_path = vault_path_for(item_id);
    let org = caller_org(&user);
    let tags = normalize_tags(req.tags);
    let metadata = normalize_metadata(req.metadata);
    let secret_fields = req.secret.as_ref().and_then(|secret| secret.to_fields());
    let has_secret = secret_fields.is_some();

    // Metadata-only creates must work without Vault. Only a create that
    // actually carries a secret opens the secrets manager and fails closed.
    let manager = if has_secret {
        Some(SecretsManager::from_env().map_err(|e| {
            log::warn!("vault: secrets manager unavailable: {e}");
            error(StatusCode::SERVICE_UNAVAILABLE, "vault_unavailable")
        })?)
    } else {
        None
    };
    if let Some(manager) = manager.as_ref() {
        if !manager.is_enabled() {
            return Err(error(StatusCode::SERVICE_UNAVAILABLE, "vault_unavailable"));
        }
    }
    if let (Some(manager), Some(fields)) = (manager.as_ref(), secret_fields) {
        manager.put_secret(&vault_path, fields).await.map_err(|e| {
            log::warn!("vault: could not write secret for {}: {e}", item_id);
            error(StatusCode::SERVICE_UNAVAILABLE, "vault_unavailable")
        })?;
    }

    let mut conn = state.conn.get().map_err(db_error)?;
    let insert_result = diesel::sql_query(
        "INSERT INTO vault_items \
         (id, org_id, branch_id, owner_user_id, name, category, environment, username, \
          url, notes, status, expires_at, credential_version, tags, metadata, vault_path, \
          secret_present) \
         VALUES ($1, $2, NULL, $3, $4, $5, $6, $7, $8, $9, 'active', $10, 1, $11, $12, $13, $14)",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<SqlUuid, _>(org)
    .bind::<SqlUuid, _>(user.user_id)
    .bind::<Text, _>(&name)
    .bind::<Text, _>(&category)
    .bind::<Text, _>(&environment)
    .bind::<Nullable<Text>, _>(normalize_optional(req.username))
    .bind::<Nullable<Text>, _>(normalize_optional(req.url))
    .bind::<Nullable<Text>, _>(normalize_optional(req.notes))
    .bind::<Nullable<Timestamptz>, _>(req.expires_at)
    .bind::<Nullable<Array<Nullable<Text>>>, _>(if tags.is_empty() { None } else { Some(tags) })
    .bind::<Jsonb, _>(metadata)
    .bind::<Text, _>(&vault_path)
    .bind::<Bool, _>(has_secret)
    .execute(&mut conn);

    if let Err(e) = insert_result {
        if let Some(manager) = manager.as_ref() {
            if let Err(cleanup) = manager.delete_secret(&vault_path).await {
                log::warn!("vault: could not roll back Vault object {vault_path}: {cleanup}");
            }
        }
        return Err(db_error(e));
    }

    audit(
        &mut conn,
        AuditEvent {
            item_id: Some(item_id),
            org_id: org,
            user: Some(&user),
            action: "create",
            allowed: true,
            reason: None,
            ip: request_ip(&headers).as_deref(),
            metadata: json!({ "secret_present": has_secret, "category": category }),
        },
    );

    let item = load_item(&mut conn, org, item_id)?
        .ok_or_else(|| error(StatusCode::INTERNAL_SERVER_ERROR, "database_unavailable"))?;
    let access = access_for(&mut conn, &item, &user)?;
    let mut response = item.to_response(access.can_reveal, access.can_manage);
    response.reference_count = reference_count(&mut conn, org, item.id)?;
    Ok(Json(json!(response)))
}

pub async fn update_item(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(item_id): Path<Uuid>,
    headers: HeaderMap,
    Json(req): Json<UpdateItemRequest>,
) -> Result<Json<Value>, ApiError> {
    let org = caller_org(&user);
    let mut conn = state.conn.get().map_err(db_error)?;
    let item = load_item(&mut conn, org, item_id)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;
    let access = access_for(&mut conn, &item, &user)?;
    if !access.can_manage {
        return Err(error(StatusCode::FORBIDDEN, "forbidden"));
    }
    if req
        .name
        .as_deref()
        .is_some_and(|name| name.trim().is_empty() || name.len() > 200)
    {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    if req.category.as_deref().is_some_and(|c| !valid_category(c)) {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    if req.status.as_deref().is_some_and(|s| !valid_status(s)) {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    let tags = req.tags.map(|values| normalize_tags(Some(values)));
    let metadata = req.metadata.map(|value| normalize_metadata(Some(value)));

    diesel::sql_query(
        "UPDATE vault_items SET \
           name = COALESCE($2, name), \
           category = COALESCE($3, category), \
           environment = COALESCE($4, environment), \
           username = NULLIF(COALESCE($5, username), ''), \
           url = NULLIF(COALESCE($6, url), ''), \
           notes = NULLIF(COALESCE($7, notes), ''), \
           status = COALESCE($8, status), \
           expires_at = CASE WHEN $13 THEN NULL ELSE COALESCE($9, expires_at) END, \
           tags = COALESCE($10, tags), \
           metadata = COALESCE($11, metadata), \
           updated_at = now() \
         WHERE id = $1 AND org_id = $12",
    )
    .bind::<SqlUuid, _>(item_id)
    .bind::<Nullable<Text>, _>(req.name.map(|v| v.trim().to_string()))
    .bind::<Nullable<Text>, _>(req.category)
    .bind::<Nullable<Text>, _>(normalize_optional(req.environment))
    .bind::<Nullable<Text>, _>(req.username.map(|value| value.trim().to_string()))
    .bind::<Nullable<Text>, _>(req.url.map(|value| value.trim().to_string()))
    .bind::<Nullable<Text>, _>(req.notes.map(|value| value.trim().to_string()))
    .bind::<Nullable<Text>, _>(req.status)
    .bind::<Nullable<Timestamptz>, _>(req.expires_at)
    .bind::<Nullable<Array<Nullable<Text>>>, _>(tags)
    .bind::<Nullable<Jsonb>, _>(metadata)
    .bind::<SqlUuid, _>(org)
    .bind::<Bool, _>(req.clear_expiry)
    .execute(&mut conn)
    .map_err(db_error)?;

    audit(
        &mut conn,
        AuditEvent {
            item_id: Some(item_id),
            org_id: org,
            user: Some(&user),
            action: "update",
            allowed: true,
            reason: None,
            ip: request_ip(&headers).as_deref(),
            metadata: json!({}),
        },
    );

    let item = load_item(&mut conn, org, item_id)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;
    let access = access_for(&mut conn, &item, &user)?;
    let mut response = item.to_response(access.can_reveal, access.can_manage);
    response.reference_count = reference_count(&mut conn, org, item.id)?;
    Ok(Json(json!(response)))
}

pub async fn delete_item(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path(item_id): Path<Uuid>,
    headers: HeaderMap,
) -> Result<Json<Value>, ApiError> {
    let org = caller_org(&user);
    let mut conn = state.conn.get().map_err(db_error)?;
    let item = load_item(&mut conn, org, item_id)?
        .ok_or_else(|| error(StatusCode::NOT_FOUND, "not_found"))?;
    let access = access_for(&mut conn, &item, &user)?;
    if !access.can_manage {
        return Err(error(StatusCode::FORBIDDEN, "forbidden"));
    }

    let deletion = delete_unreferenced_item(&mut conn, org, item_id).map_err(db_error)?;
    if deletion == ItemDeletion::Missing {
        return Err(error(StatusCode::NOT_FOUND, "not_found"));
    }
    if let ItemDeletion::InUse(references) = deletion {
        audit(
            &mut conn,
            AuditEvent {
                item_id: Some(item_id),
                org_id: org,
                user: Some(&user),
                action: "delete_denied",
                allowed: false,
                reason: Some("in_use"),
                ip: request_ip(&headers).as_deref(),
                metadata: json!({ "references": references }),
            },
        );
        return Err(error(StatusCode::CONFLICT, "vault_item_in_use"));
    }

    if let Ok(manager) = SecretsManager::from_env() {
        if manager.is_enabled() {
            if let Err(e) = manager.delete_secret(&item.vault_path).await {
                log::warn!("vault: best-effort Vault delete failed for {item_id}: {e}");
            }
        }
    }

    audit(
        &mut conn,
        AuditEvent {
            item_id: Some(item_id),
            org_id: org,
            user: Some(&user),
            action: "delete",
            allowed: true,
            reason: None,
            ip: request_ip(&headers).as_deref(),
            metadata: json!({ "name": item.name }),
        },
    );
    Ok(Json(json!({ "deleted": true, "id": item_id })))
}
