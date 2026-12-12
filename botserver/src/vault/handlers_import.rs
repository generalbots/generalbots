//! Admin metadata importer (#3321).
//!
//! Only metadata crosses the boundary. The importer never accepts, writes or
//! returns a secret value; items are matched by `(org_id, vault_path)` or by
//! `(org_id, name, username, category)` so re-running the same fixture is
//! idempotent.

use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::Extension;
use axum::Json;
use diesel::prelude::*;
use diesel::sql_types::{Array, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use botcore::shared::state::AppState;
use botsecurity::auth::AuthenticatedUser;

use super::models::{
    audit, caller_org, db_error, error, normalize_metadata, normalize_optional, normalize_tags,
    request_ip, valid_category, valid_status, vault_path_for, ApiError, AuditEvent, ImportItem,
    ImportRequest,
};

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

fn find_existing(
    conn: &mut PgConnection,
    org: Uuid,
    path: Option<&str>,
    item: &ImportItem,
    category: &str,
) -> Result<Option<Uuid>, diesel::result::Error> {
    let rows: Vec<IdRow> = match path {
        Some(path) => diesel::sql_query(
            "SELECT id FROM vault_items WHERE org_id = $1 AND vault_path = $2 LIMIT 1",
        )
        .bind::<SqlUuid, _>(org)
        .bind::<Text, _>(path)
        .load(conn)?,
        None => diesel::sql_query(
            "SELECT id FROM vault_items \
             WHERE org_id = $1 AND name = $2 AND category = $3 \
               AND COALESCE(username, '') = COALESCE($4, '') LIMIT 1",
        )
        .bind::<SqlUuid, _>(org)
        .bind::<Text, _>(item.name.trim())
        .bind::<Text, _>(category)
        .bind::<Nullable<Text>, _>(normalize_optional(item.username.clone()))
        .load(conn)?,
    };
    Ok(rows.into_iter().next().map(|row| row.id))
}

fn insert_item(
    conn: &mut PgConnection,
    org: Uuid,
    owner: Uuid,
    item: &ImportItem,
    category: &str,
    status: &str,
) -> Result<(), diesel::result::Error> {
    let id = Uuid::new_v4();
    let path = normalize_optional(item.vault_path.clone()).unwrap_or_else(|| vault_path_for(id));
    let environment = normalize_optional(item.environment.clone()).unwrap_or_else(|| "prod".to_string());
    let tags = normalize_tags(item.tags.clone());
    diesel::sql_query(
        "INSERT INTO vault_items \
         (id, org_id, branch_id, owner_user_id, name, category, environment, username, url, \
          notes, status, expires_at, last_rotated_at, credential_version, tags, metadata, \
          vault_path, secret_present) \
         VALUES ($1, $2, NULL, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, 1, $13, $14, $15, FALSE)",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org)
    .bind::<SqlUuid, _>(owner)
    .bind::<Text, _>(item.name.trim())
    .bind::<Text, _>(category)
    .bind::<Text, _>(environment)
    .bind::<Nullable<Text>, _>(normalize_optional(item.username.clone()))
    .bind::<Nullable<Text>, _>(normalize_optional(item.url.clone()))
    .bind::<Nullable<Text>, _>(normalize_optional(item.notes.clone()))
    .bind::<Text, _>(status)
    .bind::<Nullable<Timestamptz>, _>(item.expires_at)
    .bind::<Nullable<Timestamptz>, _>(item.last_rotated_at)
    .bind::<Nullable<Array<Nullable<Text>>>, _>(if tags.is_empty() {
        None
    } else {
        Some(tags)
    })
    .bind::<Jsonb, _>(normalize_metadata(item.metadata.clone()))
    .bind::<Text, _>(path)
    .execute(conn)?;
    Ok(())
}

fn update_item(
    conn: &mut PgConnection,
    id: Uuid,
    org: Uuid,
    item: &ImportItem,
    category: &str,
    status: &str,
) -> Result<(), diesel::result::Error> {
    let tags = normalize_tags(item.tags.clone());
    diesel::sql_query(
        "UPDATE vault_items SET \
           name = $3, category = $4, environment = $5, username = $6, url = $7, \
           notes = $8, status = $9, expires_at = $10, last_rotated_at = $11, \
           tags = $12, metadata = $13, updated_at = now() \
         WHERE id = $1 AND org_id = $2",
    )
    .bind::<SqlUuid, _>(id)
    .bind::<SqlUuid, _>(org)
    .bind::<Text, _>(item.name.trim())
    .bind::<Text, _>(category)
    .bind::<Text, _>(normalize_optional(item.environment.clone()).unwrap_or_else(|| "prod".to_string()))
    .bind::<Nullable<Text>, _>(normalize_optional(item.username.clone()))
    .bind::<Nullable<Text>, _>(normalize_optional(item.url.clone()))
    .bind::<Nullable<Text>, _>(normalize_optional(item.notes.clone()))
    .bind::<Text, _>(status)
    .bind::<Nullable<Timestamptz>, _>(item.expires_at)
    .bind::<Nullable<Timestamptz>, _>(item.last_rotated_at)
    .bind::<Nullable<Array<Nullable<Text>>>, _>(if tags.is_empty() {
        None
    } else {
        Some(tags)
    })
    .bind::<Jsonb, _>(normalize_metadata(item.metadata.clone()))
    .execute(conn)?;
    Ok(())
}

pub async fn import_items(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: HeaderMap,
    Json(req): Json<ImportRequest>,
) -> Result<Json<Value>, ApiError> {
    if !user.is_admin() {
        return Err(error(StatusCode::FORBIDDEN, "forbidden"));
    }
    if req.items.len() > 5_000 {
        return Err(error(StatusCode::BAD_REQUEST, "invalid_request"));
    }
    let org = caller_org(&user);
    let mut conn = state.conn.get().map_err(db_error)?;
    let mut inserted = 0usize;
    let mut updated = 0usize;
    let mut skipped = 0usize;

    for item in &req.items {
        let name = item.name.trim();
        let category = item.category.clone().unwrap_or_else(|| "app".to_string());
        let status = item.status.clone().unwrap_or_else(|| "active".to_string());
        if name.is_empty()
            || name.len() > 200
            || !valid_category(&category)
            || !valid_status(&status)
        {
            skipped += 1;
            continue;
        }
        let path = normalize_optional(item.vault_path.clone());
        match find_existing(&mut conn, org, path.as_deref(), item, &category) {
            Ok(Some(id)) => match update_item(&mut conn, id, org, item, &category, &status) {
                Ok(()) => updated += 1,
                Err(e) => {
                    log::warn!("vault import: update failed for {id}: {e}");
                    skipped += 1;
                }
            },
            Ok(None) => match insert_item(&mut conn, org, user.user_id, item, &category, &status) {
                Ok(()) => inserted += 1,
                Err(e) => {
                    log::warn!("vault import: insert failed for {}: {e}", name);
                    skipped += 1;
                }
            },
            Err(e) => {
                log::warn!("vault import: lookup failed for {}: {e}", name);
                skipped += 1;
            }
        }
    }

    audit(
        &mut conn,
        AuditEvent {
            item_id: None,
            org_id: org,
            user: Some(&user),
            action: "import",
            allowed: true,
            reason: None,
            ip: request_ip(&headers).as_deref(),
            metadata: json!({
                "inserted": inserted,
                "updated": updated,
                "skipped": skipped,
            }),
        },
    );

    Ok(Json(json!({
        "inserted": inserted,
        "updated": updated,
        "skipped": skipped,
    })))
}
