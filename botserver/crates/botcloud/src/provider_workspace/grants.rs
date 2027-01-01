//! Grants matrix and scoped invitation/revocation handlers (#4239).

use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::Json;
use diesel::prelude::*;
use diesel::OptionalExtension;
use std::sync::Arc;
use uuid::Uuid;

use crate::provider_workspace::authz::{record_audit, require_provider, AuditEntry};
use crate::provider_workspace::model::{
    grant_matrix, GrantBody, ProviderError, ProviderRole, ProviderScope, ReasonBody,
};
use crate::SaasService;

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
}

#[derive(QueryableByName)]
struct GrantDetailsRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    user_email: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    role: String,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    extra_scopes: serde_json::Value,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Uuid>)]
    user_id: Option<Uuid>,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    active: bool,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    granted_at: chrono::DateTime<chrono::Utc>,
}

fn grant_json(conn: &mut PgConnection, provider_org_id: Uuid) -> Result<Vec<serde_json::Value>, ProviderError> {
    let rows = diesel::sql_query(
        "SELECT id, user_email, role, extra_scopes, user_id, (revoked_at IS NULL) AS active, \
                granted_at \
           FROM provider_workspace_grants \
          WHERE provider_org_id = $1 \
          ORDER BY (revoked_at IS NULL) DESC, granted_at DESC",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .load::<GrantDetailsRow>(conn)
    .map_err(|_| ProviderError::Database)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            let scopes = ProviderRole::parse(&row.role)
                .map(|role| role.base_scopes())
                .unwrap_or_default();
            let mut all: Vec<String> = scopes.into_iter().map(ProviderScope::as_str).map(str::to_string).collect();
            all.extend(
                row.extra_scopes
                    .as_array()
                    .filter(|_| ProviderRole::parse(&row.role) != Some(ProviderRole::Support))
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(serde_json::Value::as_str)
                            .filter_map(ProviderScope::parse)
                            .map(ProviderScope::as_str)
                            .map(str::to_string)
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default(),
            );
            if ProviderRole::parse(&row.role) == Some(ProviderRole::Support) {
                all.retain(|scope| ProviderRole::Support.base_scopes().iter().any(|s| s.as_str() == scope.as_str()));
            }
            all.sort();
            all.dedup();
            serde_json::json!({
                "id": row.id,
                "provider_org_id": provider_org_id,
                "user_id": row.user_id,
                "user_email": row.user_email,
                "role": row.role,
                "extra_scopes": row.extra_scopes,
                "effective_scopes": all,
                "active": row.active,
                "granted_at": row.granted_at,
            })
        })
        .collect())
}

/// `GET /api/cloud/provider/workspaces/:provider_org_id/grants`
pub(crate) async fn list_provider_grants(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    require_provider(&mut conn, &headers, provider_org_id, ProviderScope::GrantsManage)?;
    let grants = grant_json(&mut conn, provider_org_id)?;
    Ok(Json(serde_json::json!({
        "provider_org_id": provider_org_id,
        "roles": grant_matrix(),
        "grants": grants,
    })))
}

/// `POST /api/cloud/provider/workspaces/:provider_org_id/grants`
pub(crate) async fn upsert_provider_grant(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_org_id): Path<Uuid>,
    Json(body): Json<GrantBody>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized =
        require_provider(&mut conn, &headers, provider_org_id, ProviderScope::GrantsManage)?;
    let email = body.user_email.trim().to_ascii_lowercase();
    if email.is_empty() || !email.contains('@') || email.len() > 255 {
        return Err(ProviderError::InvalidInput(
            "A valid staff email is required.".to_string(),
        ));
    }
    let role = ProviderRole::parse(&body.role)
        .ok_or_else(|| ProviderError::InvalidInput("Unknown provider role.".to_string()))?;
    if role == ProviderRole::Support && !body.extra_scopes.is_empty() {
        return Err(ProviderError::InvalidInput("Support cannot receive extra scopes.".to_string()));
    }
    let mut extra = Vec::new();
    for raw in &body.extra_scopes {
        let scope = ProviderScope::parse(raw)
            .ok_or_else(|| ProviderError::InvalidInput("Unknown provider scope.".to_string()))?;
        if role == ProviderRole::Support && !role.base_scopes().contains(&scope) {
            return Err(ProviderError::InvalidInput(
                "Support cannot receive additional privileges.".to_string(),
            ));
        }
        let canonical = scope.as_str().to_string();
        if !extra.contains(&canonical) {
            extra.push(canonical);
        }
    }
    if body.reason.trim().chars().count() < 4 {
        return Err(ProviderError::InvalidInput(
            "A grant reason is required.".to_string(),
        ));
    }
    let user_id = diesel::sql_query(
        "SELECT id FROM users WHERE lower(email) = lower($1) AND is_active = true LIMIT 1",
    )
    .bind::<diesel::sql_types::Text, _>(&email)
    .get_result::<IdRow>(&mut conn)
    .optional()
    .map_err(|_| ProviderError::Database)?
    .map(|row| row.id);
    let extra_json = serde_json::json!(extra);
    let grant_id = diesel::sql_query(
        "INSERT INTO provider_workspace_grants \
         (id, provider_org_id, user_id, user_email, role, extra_scopes, granted_by, \
          granted_by_email, granted_at, revoked_at, revoked_by, revoked_by_email, updated_at) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, NOW(), NULL, NULL, NULL, NOW()) \
         ON CONFLICT (provider_org_id, user_email) DO UPDATE SET \
           user_id = COALESCE(EXCLUDED.user_id, provider_workspace_grants.user_id), \
           role = EXCLUDED.role, \
           extra_scopes = EXCLUDED.extra_scopes, \
           granted_by = EXCLUDED.granted_by, \
           granted_by_email = EXCLUDED.granted_by_email, \
           granted_at = NOW(), \
           revoked_at = NULL, \
           revoked_by = NULL, \
           revoked_by_email = NULL, \
           updated_at = NOW() \
         RETURNING id",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(user_id)
    .bind::<diesel::sql_types::Text, _>(&email)
    .bind::<diesel::sql_types::Text, _>(role.as_str())
    .bind::<diesel::sql_types::Jsonb, _>(&extra_json)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(authorized.actor.user_id)
    .bind::<diesel::sql_types::Text, _>(&authorized.actor.email)
    .get_result::<IdRow>(&mut conn)
    .map_err(|_| ProviderError::Database)?
    .id;
    record_audit(
        &mut conn,
        AuditEntry {
            provider_org_id,
            actor: &authorized.actor,
            action: "grant_upsert",
            entity: "provider_workspace_grant",
            entity_id: Some(&grant_id.to_string()),
            reason: Some(body.reason.trim()),
            details: serde_json::json!({
                "user_email": email,
                "role": role.as_str(),
                "extra_scopes": extra_json,
            }),
        },
    )?;
    let grants = grant_json(&mut conn, provider_org_id)?;
    Ok(Json(serde_json::json!({
        "status": "ok",
        "grant_id": grant_id,
        "grant": grants.into_iter().find(|g| g["id"] == serde_json::json!(grant_id)),
    })))
}

/// `POST /api/cloud/provider/workspaces/:provider_org_id/grants/:grant_id/revoke`
pub(crate) async fn revoke_provider_grant(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((provider_org_id, grant_id)): Path<(Uuid, Uuid)>,
    Json(body): Json<ReasonBody>,
) -> Result<Json<serde_json::Value>, ProviderError> {
    let mut conn = service.pool().get().map_err(|_| ProviderError::Database)?;
    let authorized =
        require_provider(&mut conn, &headers, provider_org_id, ProviderScope::GrantsManage)?;
    if body.reason.trim().chars().count() < 4 {
        return Err(ProviderError::InvalidInput(
            "A revocation reason is required.".to_string(),
        ));
    }
    let existing = diesel::sql_query(
        "SELECT id, user_email, role, extra_scopes, user_id, (revoked_at IS NULL) AS active, \
                granted_at \
           FROM provider_workspace_grants \
          WHERE provider_org_id = $1 AND id = $2 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Uuid, _>(grant_id)
    .get_result::<GrantDetailsRow>(&mut conn)
    .optional()
    .map_err(|_| ProviderError::Database)?
    .ok_or_else(|| ProviderError::NotFound("Grant not found.".to_string()))?;
    if !existing.active {
        return Err(ProviderError::Conflict(
            "The grant is already revoked.".to_string(),
        ));
    }
    if ProviderRole::parse(&existing.role) == Some(ProviderRole::Admin) {
        #[derive(QueryableByName)]
        struct CountRow {
            #[diesel(sql_type = diesel::sql_types::BigInt)]
            count: i64,
        }
        let admins = diesel::sql_query(
            "SELECT COUNT(*) AS count FROM provider_workspace_grants \
              WHERE provider_org_id = $1 AND revoked_at IS NULL \
                AND lower(role) IN ('admin', 'provider_admin', 'provider-admin')",
        )
        .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
        .get_result::<CountRow>(&mut conn)
        .map_err(|_| ProviderError::Database)?
        .count;
        if admins <= 1 {
            return Err(ProviderError::Conflict(
                "The last active provider admin cannot be revoked.".to_string(),
            ));
        }
    }
    diesel::sql_query(
        "UPDATE provider_workspace_grants \
            SET revoked_at = NOW(), revoked_by = $3, revoked_by_email = $4, updated_at = NOW() \
          WHERE provider_org_id = $1 AND id = $2 AND revoked_at IS NULL",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_org_id)
    .bind::<diesel::sql_types::Uuid, _>(grant_id)
    .bind::<diesel::sql_types::Nullable<diesel::sql_types::Uuid>, _>(authorized.actor.user_id)
    .bind::<diesel::sql_types::Text, _>(&authorized.actor.email)
    .execute(&mut conn)
    .map_err(|_| ProviderError::Database)?;
    record_audit(
        &mut conn,
        AuditEntry {
            provider_org_id,
            actor: &authorized.actor,
            action: "grant_revoke",
            entity: "provider_workspace_grant",
            entity_id: Some(&grant_id.to_string()),
            reason: Some(body.reason.trim()),
            details: serde_json::json!({
                "user_email": existing.user_email,
                "role": existing.role,
            }),
        },
    )?;
    Ok(Json(serde_json::json!({ "status": "revoked", "grant_id": grant_id })))
}
