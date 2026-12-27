use chrono::{DateTime, Utc};

use super::model::{
    start_url, AuthProviderMetadata, LoginProvider, ProviderTestOutcome,
};
use super::rules::provider_is_usable;

/// Admin API representation. Client secrets are write-only: only the
/// configured flag and rotation version are exposed.
#[must_use]
pub fn provider_response(meta: &AuthProviderMetadata, secret_configured: bool) -> serde_json::Value {
    serde_json::json!({
        "id": meta.id,
        "provider": meta.provider.as_str(),
        "name": meta.provider.display_name(),
        "enabled": meta.enabled,
        "configured": secret_configured,
        "usable": provider_is_usable(meta, secret_configured),
        "client_id": meta.client_id,
        "microsoft_tenant": meta.microsoft_tenant,
        "allowed_email_domains": meta.allowed_email_domains,
        "redirect_uri": meta.redirect_uri,
        "login_url": start_url(meta.provider),
        "callback_path": format!(
            "/api/cloud/auth/oauth/{}/callback",
            meta.provider.as_str()
        ),
        "version": meta.version,
        "secret_version": meta.secret_version,
        "updated_by": meta.updated_by,
        "updated_at": meta.updated_at,
    })
}

/// Discovery representation for the unauthenticated login app. Only enabled,
/// fully configured providers with a Vault-stored secret are emitted.
#[must_use]
pub fn discovery_entries(rows: &[(AuthProviderMetadata, bool)]) -> Vec<serde_json::Value> {
    let mut entries: Vec<(LoginProvider, serde_json::Value)> = rows
        .iter()
        .filter(|(meta, secret_configured)| provider_is_usable(meta, *secret_configured))
        .map(|(meta, _)| {
            (
                meta.provider,
                serde_json::json!({
                    "id": meta.provider.as_str(),
                    "name": meta.provider.display_name(),
                    "start_url": start_url(meta.provider),
                }),
            )
        })
        .collect();
    entries.sort_by_key(|(provider, _)| provider.as_str());
    entries.into_iter().map(|(_, value)| value).collect()
}

#[must_use]
pub fn provider_test_response(
    provider: LoginProvider,
    outcome: &ProviderTestOutcome,
    checked_at: DateTime<Utc>,
) -> serde_json::Value {
    serde_json::json!({
        "provider": provider.as_str(),
        "ok": outcome.ok,
        "status": outcome.status,
        "http_status": outcome.http_status,
        "message": outcome.message,
        "checked_at": checked_at,
    })
}
