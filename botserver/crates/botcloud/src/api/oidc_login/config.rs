//! Provider runtime configuration: enabled metadata plus the Vault-only secret.

use super::*;
use super::auth_providers_common::load_provider;

use crate::SaasService;
use crate::auth_providers::{
    provider_is_usable, validate_client_secret, vault_path, AuthProviderMetadata, LoginProvider,
};
use botsecurity_auth::oidc_login::{normalize_tenant, OidcProvider};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RuntimeError {
    DisabledOrMissing,
    InvalidConfiguration,
    StorageUnavailable,
}

pub(crate) struct ProviderRuntime {
    pub meta: AuthProviderMetadata,
    pub client_secret: String,
    pub tenant: Option<String>,
}

impl ProviderRuntime {
    pub(crate) fn allowed_email_domains(&self) -> &[String] {
        &self.meta.allowed_email_domains
    }
}

fn login_provider(provider: OidcProvider) -> LoginProvider {
    match provider {
        OidcProvider::Google => LoginProvider::Google,
        OidcProvider::Microsoft => LoginProvider::Microsoft,
    }
}

async fn load_client_secret(provider: LoginProvider) -> Option<String> {
    let manager = botcoresecrets::manager::SecretsManager::get_clone().ok()?;
    let data = manager
        .get_secret_strict(&vault_path(provider))
        .await
        .ok()?;
    let secret = data.get("client_secret")?.trim().to_string();
    validate_client_secret(&secret).ok()?;
    Some(secret)
}

/// Loads an enabled, fully usable provider before any redirect or code
/// exchange. Disabled, missing, secret-less or invalid providers fail closed.
pub(crate) async fn load_provider_runtime(
    service: &SaasService,
    provider: OidcProvider,
) -> Result<ProviderRuntime, RuntimeError> {
    let login = login_provider(provider);
    let meta = {
        let mut conn = service
            .pool()
            .get()
            .map_err(|_| RuntimeError::StorageUnavailable)?;
        load_provider(&mut conn, login).map_err(|_| RuntimeError::StorageUnavailable)?
    };
    let Some(meta) = meta else {
        return Err(RuntimeError::DisabledOrMissing);
    };
    if !meta.enabled {
        return Err(RuntimeError::DisabledOrMissing);
    }
    let Some(client_secret) = load_client_secret(login).await else {
        return Err(RuntimeError::DisabledOrMissing);
    };
    if !provider_is_usable(&meta, true) {
        return Err(RuntimeError::InvalidConfiguration);
    }
    let tenant = normalize_tenant(provider, meta.microsoft_tenant.as_deref())
        .map_err(|_| RuntimeError::InvalidConfiguration)?;
    Ok(ProviderRuntime {
        meta,
        client_secret,
        tenant,
    })
}
