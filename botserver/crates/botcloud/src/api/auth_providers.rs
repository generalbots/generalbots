//! Super-admin configuration API for cloud login identity providers (#4591).
//!
//! All admin handlers gate through the canonical platform-admin helper before
//! any provider metadata is read. Metadata lives in `cloud_auth_providers`;
//! the OAuth client secret is stored only in Vault and never returned/logged.

use super::*;

use crate::auth_providers::{
    changed_fields, check_expected_version, discovery_entries, domains_to_json,
    normalize_auth_provider, provider_response, AuthProviderDraft, LoginProvider,
    VersionDecision,
};
use super::auth_providers_common::{
    audit_provider_change, load_all_providers, load_enabled_providers, load_provider,
    map_policy_error, not_found, stale_conflict, vault_secret_configured,
    AuthProviderUpsertBody,
};
use super::saas_provider_db::{actor_email, internal_error, require_platform_admin};

/// `GET /api/cloud/admin/auth-providers`
pub(crate) async fn list_auth_providers(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let rows = {
        let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
        require_platform_admin(&headers, &mut conn)?;
        load_all_providers(&mut conn)?
    };
    let mut providers = Vec::with_capacity(rows.len());
    for meta in rows {
        let configured = vault_secret_configured(meta.provider).await;
        providers.push(provider_response(&meta, configured));
    }
    Ok(Json(serde_json::json!({ "providers": providers })))
}

/// `GET /api/cloud/admin/auth-providers/{provider}`
pub(crate) async fn get_auth_provider(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_path): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let meta = {
        let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
        require_platform_admin(&headers, &mut conn)?;
        let provider = LoginProvider::parse(&provider_path).map_err(map_policy_error)?;
        load_provider(&mut conn, provider)?.ok_or_else(|| not_found(provider))?
    };
    let configured = vault_secret_configured(meta.provider).await;
    Ok(Json(serde_json::json!({
        "provider": provider_response(&meta, configured),
    })))
}

/// `PUT|POST /api/cloud/admin/auth-providers/{provider}` — versioned upsert.
pub(crate) async fn upsert_auth_provider(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_path): Path<String>,
    Json(body): Json<AuthProviderUpsertBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
    require_platform_admin(&headers, &mut conn)?;
    let provider = LoginProvider::parse(&provider_path).map_err(map_policy_error)?;
    let existing = load_provider(&mut conn, provider)?;
    let existing_enabled = existing.as_ref().is_some_and(|row| row.enabled);
    let draft = AuthProviderDraft {
        client_id: body.client_id,
        microsoft_tenant: body.microsoft_tenant,
        allowed_email_domains: body.allowed_email_domains,
        redirect_uri: body.redirect_uri,
        enabled: body.enabled,
    };
    let normalized =
        normalize_auth_provider(provider, &draft, existing_enabled).map_err(map_policy_error)?;
    let decision = check_expected_version(
        body.expected_version,
        existing.as_ref().map(|row| row.version),
    )
    .map_err(map_policy_error)?;
    let actor = actor_email(&headers);
    let domains_json = domains_to_json(&normalized.allowed_email_domains);
    let fields = changed_fields(existing.as_ref(), &normalized);
    let status = match decision {
        VersionDecision::Insert => "created",
        VersionDecision::Update => "updated",
    };

    match decision {
        VersionDecision::Insert => {
            let inserted = diesel::sql_query(
                "INSERT INTO cloud_auth_providers \
                 (id, provider, enabled, client_id, microsoft_tenant, allowed_email_domains, \
                  redirect_uri, version, secret_version, updated_by, created_at, updated_at) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, 1, 0, $8, NOW(), NOW())",
            )
            .bind::<diesel::sql_types::Uuid, _>(Uuid::new_v4())
            .bind::<diesel::sql_types::Text, _>(provider.as_str())
            .bind::<diesel::sql_types::Bool, _>(normalized.enabled)
            .bind::<diesel::sql_types::Text, _>(&normalized.client_id)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
                normalized.microsoft_tenant.as_deref(),
            )
            .bind::<diesel::sql_types::Jsonb, _>(&domains_json)
            .bind::<diesel::sql_types::Text, _>(&normalized.redirect_uri)
            .bind::<diesel::sql_types::Text, _>(&actor)
            .execute(&mut conn);
            match inserted {
                Ok(_) => {}
                Err(error)
                    if error.to_string().contains("duplicate key")
                        || error.to_string().contains("cloud_auth_providers_provider_key") =>
                {
                    return Err(stale_conflict(provider, 1));
                }
                Err(error) => {
                    return Err(internal_error("Create auth provider", error));
                }
            }
        }
        VersionDecision::Update => {
            let current_version = existing.as_ref().map_or(0, |row| row.version);
            let updated = diesel::sql_query(
                "UPDATE cloud_auth_providers SET enabled = $1, client_id = $2, \
                 microsoft_tenant = $3, allowed_email_domains = $4, redirect_uri = $5, \
                 version = version + 1, updated_by = $6, updated_at = NOW() \
                 WHERE provider = $7 AND version = $8",
            )
            .bind::<diesel::sql_types::Bool, _>(normalized.enabled)
            .bind::<diesel::sql_types::Text, _>(&normalized.client_id)
            .bind::<diesel::sql_types::Nullable<diesel::sql_types::Text>, _>(
                normalized.microsoft_tenant.as_deref(),
            )
            .bind::<diesel::sql_types::Jsonb, _>(&domains_json)
            .bind::<diesel::sql_types::Text, _>(&normalized.redirect_uri)
            .bind::<diesel::sql_types::Text, _>(&actor)
            .bind::<diesel::sql_types::Text, _>(provider.as_str())
            .bind::<diesel::sql_types::BigInt, _>(current_version)
            .execute(&mut conn)
            .map_err(|e| internal_error("Update auth provider", e))?;
            if updated == 0 {
                let current = load_provider(&mut conn, provider)?
                    .map_or(current_version, |row| row.version);
                return Err(stale_conflict(provider, current));
            }
        }
    }

    let meta = load_provider(&mut conn, provider)?.ok_or_else(|| not_found(provider))?;
    drop(conn);
    audit_provider_change(
        &service,
        &headers,
        provider,
        "auth_provider.upsert",
        meta.version,
        status,
        &fields,
    );
    let configured = vault_secret_configured(provider).await;
    Ok(Json(serde_json::json!({
        "status": status,
        "provider": provider_response(&meta, configured),
    })))
}

/// `GET /api/cloud/auth/providers` — anonymous login discovery.
///
/// Returns only enabled, fully configured providers whose client secret is
/// present in Vault. Disabled or misconfigured rows are omitted.
pub(crate) async fn discover_auth_providers(
    State(service): State<Arc<SaasService>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let rows = {
        let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
        load_enabled_providers(&mut conn)?
    };
    let mut evaluated = Vec::with_capacity(rows.len());
    for meta in rows {
        let configured = vault_secret_configured(meta.provider).await;
        evaluated.push((meta, configured));
    }
    let providers = discovery_entries(&evaluated);
    Ok(Json(serde_json::json!({ "providers": providers })))
}
