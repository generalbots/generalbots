//! Shared row mapping, Vault and audit helpers for the auth-provider API.

use super::*;

use crate::auth_providers::{
    audit_details, domains_from_json, vault_path, AuthProviderError, AuthProviderErrorKind,
    AuthProviderMetadata, LoginProvider,
};
use super::saas_provider_db::{actor_email, internal_error};

const AUTH_PROVIDER_COLUMNS: &str = "id, provider, enabled, client_id, microsoft_tenant, \
    allowed_email_domains, redirect_uri, version, secret_version, updated_by, updated_at";

#[derive(Debug, Deserialize)]
pub(crate) struct AuthProviderUpsertBody {
    #[serde(default)]
    pub expected_version: Option<i64>,
    pub client_id: String,
    #[serde(default)]
    pub microsoft_tenant: Option<String>,
    #[serde(default)]
    pub allowed_email_domains: Option<Vec<String>>,
    pub redirect_uri: String,
    #[serde(default)]
    pub enabled: Option<bool>,
}

#[derive(Debug, Deserialize, Default)]
pub(crate) struct AuthProviderVersionBody {
    #[serde(default)]
    pub expected_version: Option<i64>,
}

#[derive(Deserialize)]
pub(crate) struct AuthProviderSecretBody {
    pub client_secret: String,
    #[serde(default)]
    pub expected_version: Option<i64>,
}

#[derive(QueryableByName)]
pub(crate) struct AuthProviderRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    id: Uuid,
    #[diesel(sql_type = diesel::sql_types::Text)]
    provider: String,
    #[diesel(sql_type = diesel::sql_types::Bool)]
    enabled: bool,
    #[diesel(sql_type = diesel::sql_types::Text)]
    client_id: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    microsoft_tenant: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Jsonb)]
    allowed_email_domains: serde_json::Value,
    #[diesel(sql_type = diesel::sql_types::Text)]
    redirect_uri: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    version: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    secret_version: i64,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::Text>)]
    updated_by: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Timestamptz)]
    updated_at: chrono::DateTime<chrono::Utc>,
}

impl AuthProviderRow {
    fn into_metadata(self) -> Result<AuthProviderMetadata, (StatusCode, String)> {
        let provider = LoginProvider::parse(&self.provider).map_err(map_policy_error)?;
        Ok(AuthProviderMetadata {
            id: self.id,
            provider,
            enabled: self.enabled,
            client_id: self.client_id,
            microsoft_tenant: self.microsoft_tenant,
            allowed_email_domains: domains_from_json(&self.allowed_email_domains),
            redirect_uri: self.redirect_uri,
            version: self.version,
            secret_version: self.secret_version,
            updated_by: self.updated_by,
            updated_at: self.updated_at,
        })
    }
}

pub(crate) fn map_policy_error(err: AuthProviderError) -> (StatusCode, String) {
    let status = match err.kind {
        AuthProviderErrorKind::InvalidInput | AuthProviderErrorKind::VersionRequired => {
            StatusCode::BAD_REQUEST
        }
        AuthProviderErrorKind::StaleVersion => StatusCode::CONFLICT,
    };
    (
        status,
        serde_json::json!({
            "error": err.code,
            "message": err.message,
        })
        .to_string(),
    )
}

pub(crate) fn not_found(provider: LoginProvider) -> (StatusCode, String) {
    (
        StatusCode::NOT_FOUND,
        serde_json::json!({
            "error": "not_found",
            "message": format!(
                "The {} identity provider is not configured.",
                provider.display_name()
            ),
        })
        .to_string(),
    )
}

pub(crate) fn stale_conflict(provider: LoginProvider, current_version: i64) -> (StatusCode, String) {
    (
        StatusCode::CONFLICT,
        serde_json::json!({
            "error": "stale_version",
            "message": "The provider was modified by another request; reload before saving.",
            "provider": provider.as_str(),
            "current_version": current_version,
        })
        .to_string(),
    )
}

pub(crate) fn load_provider(
    conn: &mut diesel::PgConnection,
    provider: LoginProvider,
) -> Result<Option<AuthProviderMetadata>, (StatusCode, String)> {
    let sql = format!(
        "SELECT {AUTH_PROVIDER_COLUMNS} FROM cloud_auth_providers WHERE provider = $1 LIMIT 1"
    );
    let row = diesel::sql_query(sql)
        .bind::<diesel::sql_types::Text, _>(provider.as_str())
        .get_result::<AuthProviderRow>(conn)
        .optional()
        .map_err(|e| internal_error("Load auth provider", e))?;
    row.map(AuthProviderRow::into_metadata).transpose()
}

pub(crate) fn load_all_providers(
    conn: &mut diesel::PgConnection,
) -> Result<Vec<AuthProviderMetadata>, (StatusCode, String)> {
    let sql = format!("SELECT {AUTH_PROVIDER_COLUMNS} FROM cloud_auth_providers ORDER BY provider");
    let rows = diesel::sql_query(sql)
        .load::<AuthProviderRow>(conn)
        .map_err(|e| internal_error("List auth providers", e))?;
    rows.into_iter()
        .map(AuthProviderRow::into_metadata)
        .collect()
}

pub(crate) fn load_enabled_providers(
    conn: &mut diesel::PgConnection,
) -> Result<Vec<AuthProviderMetadata>, (StatusCode, String)> {
    let sql = format!(
        "SELECT {AUTH_PROVIDER_COLUMNS} FROM cloud_auth_providers WHERE enabled = TRUE ORDER BY provider"
    );
    let rows = diesel::sql_query(sql)
        .load::<AuthProviderRow>(conn)
        .map_err(|e| internal_error("Discovery auth providers", e))?;
    rows.into_iter()
        .map(AuthProviderRow::into_metadata)
        .collect()
}

pub(crate) async fn vault_secret_configured(provider: LoginProvider) -> bool {
    let Ok(manager) = botcoresecrets::manager::SecretsManager::get_clone() else {
        return false;
    };
    match manager.get_secret_strict(&vault_path(provider)).await {
        Ok(data) => data
            .get("client_secret")
            .is_some_and(|value| !value.trim().is_empty()),
        Err(_) => false,
    }
}

pub(crate) async fn store_vault_secret(
    provider: LoginProvider,
    client_secret: &str,
) -> Result<(), (StatusCode, String)> {
    let manager = botcoresecrets::manager::SecretsManager::get_clone().map_err(|_| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            serde_json::json!({
                "error": "vault_unavailable",
                "message": "The credential service is unavailable.",
            })
            .to_string(),
        )
    })?;
    let mut data = std::collections::HashMap::new();
    data.insert("client_secret".to_string(), client_secret.to_string());
    manager
        .put_secret(&vault_path(provider), data)
        .await
        .map_err(|_| {
            tracing::error!(
                "auth provider secret write failed for {}",
                provider.as_str()
            );
            (
                StatusCode::SERVICE_UNAVAILABLE,
                serde_json::json!({
                    "error": "vault_unavailable",
                    "message": "The credential service could not store the client secret.",
                })
                .to_string(),
            )
        })?;
    Ok(())
}

pub(crate) fn audit_provider_change(
    service: &SaasService,
    headers: &HeaderMap,
    provider: LoginProvider,
    action: &str,
    version: i64,
    change: &str,
    fields: &[&str],
) {
    let actor = actor_email(headers);
    let details = audit_details(provider, version, change, fields);
    crate::payment_cards::record_cloud_audit(
        service,
        Uuid::nil(),
        Some(actor.as_str()),
        action,
        "auth_provider",
        Some(provider.as_str()),
        Some(&details),
    );
}
