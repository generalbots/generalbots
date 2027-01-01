//! Domain verification and delegated operator grant actions (#4224).

use super::*;

use botbilling::commercial::{CommercialRefusal, CommercialRefusalCode};
use crate::saas_provider_policy::{audit_details, validate_domain_claim};

use super::saas_provider_db::{
    api_error, conflict_error, internal_error, load_snapshot, provider_installation_id,
    record_provider_audit, require_platform_admin,
};
use super::saas_providers::{GrantOperatorBody, ProviderDomainBody};

pub(crate) async fn upsert_saas_provider_domain(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_id): Path<Uuid>,
    Json(body): Json<ProviderDomainBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let installation_id = provider_installation_id(&mut conn, provider_id)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string()))?;
    let snapshot = load_snapshot(&mut conn, installation_id)?;
    let verify = body.verify.unwrap_or(false);
    let revoke = body.revoke.unwrap_or(false);
    if verify && revoke {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "A domain cannot be verified and revoked in the same action.",
        )));
    }
    let host = validate_domain_claim(&snapshot, provider_id, &body.host, verify)
        .map_err(api_error)?;
    if revoke
        && !snapshot.domains.iter().any(|domain| {
            domain.provider_id == provider_id
                && domain.normalized_host == host
                && !domain.revoked
        })
    {
        return Err((
            StatusCode::NOT_FOUND,
            serde_json::json!({
                "error": "not_found",
                "message": "The provider does not have an active claim for that domain.",
            })
            .to_string(),
        ));
    }
    diesel::sql_query(
        "INSERT INTO saas_provider_domains \
         (provider_id, normalized_host, verified_at, revoked_at, created_at) \
         VALUES ($1, $2, CASE WHEN $3 THEN NOW() ELSE NULL END, \
                 CASE WHEN $4 THEN NOW() ELSE NULL END, NOW()) \
         ON CONFLICT (provider_id, normalized_host) DO UPDATE SET \
            verified_at = CASE WHEN $3 THEN NOW() \
                               WHEN $4 THEN saas_provider_domains.verified_at \
                               ELSE NULL END, \
            revoked_at = CASE WHEN $4 THEN NOW() ELSE NULL END",
    )
    .bind::<diesel::sql_types::Uuid, _>(provider_id)
    .bind::<diesel::sql_types::Text, _>(&host)
    .bind::<diesel::sql_types::Bool, _>(verify)
    .bind::<diesel::sql_types::Bool, _>(revoke)
    .execute(&mut conn)
    .map_err(|e| {
        let text = e.to_string();
        if text.contains("uq_saas_provider_domains_active_verified") {
            conflict_error(
                CommercialRefusalCode::DomainConflict,
                "Another provider already owns this verified host.",
            )
        } else {
            internal_error("Domain upsert", e)
        }
    })?;
    let details = audit_details(
        &super::saas_provider_db::actor_email(&headers),
        "saas_provider.domain.update",
        installation_id,
        Some(provider_id),
        None,
        None,
        0,
        body.reason.as_deref(),
    );
    record_provider_audit(
        &service,
        &headers,
        snapshot.provider(provider_id).map(|p| p.commercial_branch_id),
        "saas_provider.domain.update",
        Some(provider_id),
        &details,
    );
    Ok(Json(serde_json::json!({
        "status": "updated",
        "provider_id": provider_id,
        "normalized_host": host,
        "verified": verify,
        "revoked": revoke,
    })))
}

/// `GET /api/cloud/admin/saas-providers/{provider_id}/grants` — platform
/// superadmin list of active delegated operator grants for one provider.
pub(crate) async fn list_saas_provider_grants(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let installation_id = provider_installation_id(&mut conn, provider_id)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string()))?;

    #[derive(QueryableByName)]
    struct GrantRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        grantee_user_id: Uuid,
        #[diesel(sql_type = diesel::sql_types::Text)]
        role: String,
        #[diesel(sql_type = diesel::sql_types::Text)]
        status: String,
        #[diesel(sql_type = diesel::sql_types::BigInt)]
        revision: i64,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        email: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
        username: Option<String>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        created_at: chrono::DateTime<chrono::Utc>,
        #[diesel(sql_type = diesel::sql_types::Timestamptz)]
        updated_at: chrono::DateTime<chrono::Utc>,
    }

    let rows = diesel::sql_query(
        "SELECT g.id, g.grantee_user_id, g.role, g.status, g.revision, \
                u.email AS email, u.username AS username, g.created_at, g.updated_at \
           FROM saas_provider_grants g \
           LEFT JOIN users u ON u.id = g.grantee_user_id \
          WHERE g.installation_id = $1 AND g.provider_id = $2 AND g.status = 'active' \
          ORDER BY g.created_at, g.id",
    )
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_id)
    .load::<GrantRow>(&mut conn)
    .map_err(|e| internal_error("Grant list", e))?;

    let grants: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|row| {
            serde_json::json!({
                "id": row.id,
                "provider_id": provider_id,
                "grantee_user_id": row.grantee_user_id,
                "email": row.email,
                "username": row.username,
                "role": row.role,
                "status": row.status,
                "revision": row.revision,
                "created_at": row.created_at,
                "updated_at": row.updated_at,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "provider_id": provider_id,
        "grants": grants,
    })))
}

/// `POST /api/cloud/admin/saas-providers/{provider_id}/grants`
pub(crate) async fn grant_saas_provider_operator(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_id): Path<Uuid>,
    Json(body): Json<GrantOperatorBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let installation_id = provider_installation_id(&mut conn, provider_id)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string()))?;
    let role = body.role.as_deref().unwrap_or("operator").trim().to_ascii_lowercase();
    if !matches!(role.as_str(), "operator" | "admin") {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "Unknown grant role.",
        )));
    }
    #[derive(QueryableByName)]
    struct GranteeRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let grantee = diesel::sql_query(
        "SELECT id FROM users WHERE id = $1 AND is_active = true LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(body.grantee_user_id)
    .get_result::<GranteeRow>(&mut conn)
    .optional()
    .map_err(|e| internal_error("Grantee lookup", e))?;
    if grantee.is_none() {
        return Err(api_error(CommercialRefusal::new(
            CommercialRefusalCode::InvalidInput,
            "The grantee user does not exist or is inactive.",
        )));
    }
    let details = audit_details(
        &super::saas_provider_db::actor_email(&headers),
        "saas_provider.grant",
        installation_id,
        Some(provider_id),
        None,
        None,
        1,
        body.reason.as_deref(),
    );
    #[derive(QueryableByName)]
    struct GrantIdRow {
        #[diesel(sql_type = diesel::sql_types::Uuid)]
        id: Uuid,
    }
    let grant_id = diesel::sql_query(
        "INSERT INTO saas_provider_grants \
         (id, installation_id, provider_id, grantee_user_id, role, status, revision, created_at, updated_at) \
         VALUES ($1, $2, $3, $4, $5, 'active', 1, NOW(), NOW()) \
         ON CONFLICT (provider_id, grantee_user_id) WHERE status = 'active' \
         DO UPDATE SET role = EXCLUDED.role, revision = saas_provider_grants.revision + 1, \
                       updated_at = NOW() \
         RETURNING id",
    )
    .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_id)
    .bind::<diesel::sql_types::Uuid, _>(body.grantee_user_id)
    .bind::<diesel::sql_types::Text, _>(&role)
    .get_result::<GrantIdRow>(&mut conn)
    .map_err(|e| internal_error("Grant insert", e))?
    .id;
    record_provider_audit(
        &service,
        &headers,
        None,
        "saas_provider.grant",
        Some(provider_id),
        &details,
    );
    Ok(Json(serde_json::json!({
        "status": "granted",
        "grant_id": grant_id,
        "provider_id": provider_id,
        "grantee_user_id": body.grantee_user_id,
        "role": role,
    })))
}

/// `DELETE /api/cloud/admin/saas-providers/{provider_id}/grants/{grant_id}`
pub(crate) async fn revoke_saas_provider_operator(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path((provider_id, grant_id)): Path<(Uuid, Uuid)>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let installation_id = provider_installation_id(&mut conn, provider_id)?
        .ok_or_else(|| (StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string()))?;
    let revoked = diesel::sql_query(
        "UPDATE saas_provider_grants SET status = 'revoked', revision = revision + 1, \
                updated_at = NOW() \
          WHERE id = $1 AND provider_id = $2 AND installation_id = $3 AND status = 'active'",
    )
    .bind::<diesel::sql_types::Uuid, _>(grant_id)
    .bind::<diesel::sql_types::Uuid, _>(provider_id)
    .bind::<diesel::sql_types::Uuid, _>(installation_id)
    .execute(&mut conn)
    .map_err(|e| internal_error("Grant revoke", e))?;
    if revoked == 0 {
        return Err((StatusCode::NOT_FOUND, serde_json::json!({"error":"not_found"}).to_string()));
    }
    let details = audit_details(
        &super::saas_provider_db::actor_email(&headers),
        "saas_provider.grant.revoke",
        installation_id,
        Some(provider_id),
        None,
        None,
        1,
        None,
    );
    record_provider_audit(
        &service,
        &headers,
        None,
        "saas_provider.grant.revoke",
        Some(provider_id),
        &details,
    );
    Ok(Json(serde_json::json!({
        "status": "revoked",
        "grant_id": grant_id,
    })))
}
