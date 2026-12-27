//! Enable/disable, secret rotation and bounded connection test handlers.

use super::*;

use crate::auth_providers::{
    audit_details, check_expected_version, preflight_provider_test, provider_response,
    provider_test_response, validate_client_secret, LoginProvider, ProviderTestOutcome,
    VersionDecision, PROVIDER_TEST_CONNECT_TIMEOUT_SECS, PROVIDER_TEST_MAX_RESPONSE_BYTES,
    PROVIDER_TEST_TIMEOUT_SECS,
};
use super::auth_providers_common::{
    audit_provider_change, load_provider, map_policy_error, not_found, stale_conflict,
    store_vault_secret, vault_secret_configured, AuthProviderSecretBody, AuthProviderVersionBody,
};
use super::saas_provider_db::{actor_email, internal_error, require_platform_admin};

async fn set_provider_enabled(
    service: Arc<SaasService>,
    headers: HeaderMap,
    provider_path: &str,
    enabled: bool,
    expected_version: Option<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (provider, meta) = {
        let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
        require_platform_admin(&headers, &mut conn)?;
        let provider = LoginProvider::parse(provider_path).map_err(map_policy_error)?;
        let existing = load_provider(&mut conn, provider)?.ok_or_else(|| not_found(provider))?;
        if let Some(expected) = expected_version {
            match check_expected_version(Some(expected), Some(existing.version)) {
                Ok(VersionDecision::Update) => {}
                Ok(VersionDecision::Insert) => return Err(not_found(provider)),
                Err(error) => return Err(map_policy_error(error)),
            }
        }
        let actor = actor_email(&headers);
        let updated = diesel::sql_query(
            "UPDATE cloud_auth_providers SET enabled = $1, version = version + 1, \
             updated_by = $2, updated_at = NOW() WHERE provider = $3 AND version = $4",
        )
        .bind::<diesel::sql_types::Bool, _>(enabled)
        .bind::<diesel::sql_types::Text, _>(&actor)
        .bind::<diesel::sql_types::Text, _>(provider.as_str())
        .bind::<diesel::sql_types::BigInt, _>(existing.version)
        .execute(&mut conn)
        .map_err(|e| internal_error("Update auth provider enabled", e))?;
        if updated == 0 {
            let current = load_provider(&mut conn, provider)?
                .map_or(existing.version, |row| row.version);
            return Err(stale_conflict(provider, current));
        }
        let meta = load_provider(&mut conn, provider)?.ok_or_else(|| not_found(provider))?;
        (provider, meta)
    };
    let action = if enabled {
        "auth_provider.enable"
    } else {
        "auth_provider.disable"
    };
    let change = if enabled { "enabled" } else { "disabled" };
    audit_provider_change(
        &service,
        &headers,
        provider,
        action,
        meta.version,
        change,
        &["enabled"],
    );
    let configured = vault_secret_configured(provider).await;
    Ok(Json(serde_json::json!({
        "status": change,
        "provider": provider_response(&meta, configured),
    })))
}

/// `POST /api/cloud/admin/auth-providers/{provider}/enable`
pub(crate) async fn enable_auth_provider(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_path): Path<String>,
    body: Option<Json<AuthProviderVersionBody>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let expected = body.and_then(|Json(body)| body.expected_version);
    set_provider_enabled(service, headers, &provider_path, true, expected).await
}

/// `POST /api/cloud/admin/auth-providers/{provider}/disable`
pub(crate) async fn disable_auth_provider(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_path): Path<String>,
    body: Option<Json<AuthProviderVersionBody>>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let expected = body.and_then(|Json(body)| body.expected_version);
    set_provider_enabled(service, headers, &provider_path, false, expected).await
}

/// `POST|PUT /api/cloud/admin/auth-providers/{provider}/secret`
pub(crate) async fn rotate_auth_provider_secret(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_path): Path<String>,
    Json(body): Json<AuthProviderSecretBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (provider, existing) = {
        let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
        require_platform_admin(&headers, &mut conn)?;
        let provider = LoginProvider::parse(&provider_path).map_err(map_policy_error)?;
        let existing = load_provider(&mut conn, provider)?.ok_or_else(|| not_found(provider))?;
        if let Some(expected) = body.expected_version {
            match check_expected_version(Some(expected), Some(existing.version)) {
                Ok(VersionDecision::Update) => {}
                Ok(VersionDecision::Insert) => return Err(not_found(provider)),
                Err(error) => return Err(map_policy_error(error)),
            }
        }
        (provider, existing)
    };
    validate_client_secret(&body.client_secret).map_err(map_policy_error)?;
    store_vault_secret(provider, &body.client_secret).await?;

    let actor = actor_email(&headers);
    let meta = {
        let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
        let updated = diesel::sql_query(
            "UPDATE cloud_auth_providers SET secret_version = secret_version + 1, \
             version = version + 1, updated_by = $1, updated_at = NOW() \
             WHERE provider = $2 AND version = $3",
        )
        .bind::<diesel::sql_types::Text, _>(&actor)
        .bind::<diesel::sql_types::Text, _>(provider.as_str())
        .bind::<diesel::sql_types::BigInt, _>(existing.version)
        .execute(&mut conn)
        .map_err(|e| internal_error("Update auth provider secret version", e))?;
        if updated == 0 {
            let current = load_provider(&mut conn, provider)?
                .map_or(existing.version, |row| row.version);
            return Err(stale_conflict(provider, current));
        }
        load_provider(&mut conn, provider)?.ok_or_else(|| not_found(provider))?
    };
    audit_provider_change(
        &service,
        &headers,
        provider,
        "auth_provider.secret.rotate",
        meta.version,
        "secret_rotated",
        &["secret"],
    );
    let configured = vault_secret_configured(provider).await;
    Ok(Json(serde_json::json!({
        "status": "rotated",
        "provider": provider_response(&meta, configured),
    })))
}

fn append_provider_test_chunk(bytes: &mut Vec<u8>, chunk: &[u8]) -> bool {
    let limit = PROVIDER_TEST_MAX_RESPONSE_BYTES as usize;
    if bytes.len() > limit || chunk.len() > limit - bytes.len() {
        return false;
    }
    bytes.extend_from_slice(chunk);
    true
}

async fn run_provider_test(url: &str) -> ProviderTestOutcome {
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(PROVIDER_TEST_TIMEOUT_SECS))
        .connect_timeout(std::time::Duration::from_secs(
            PROVIDER_TEST_CONNECT_TIMEOUT_SECS,
        ))
        .redirect(reqwest::redirect::Policy::none())
        .build()
    {
        Ok(client) => client,
        Err(_) => {
            return ProviderTestOutcome::failure(
                "client_error",
                None,
                "The connection test could not be started.",
            )
        }
    };
    let mut response = match client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) if error.is_timeout() => {
            return ProviderTestOutcome::failure(
                "provider_timeout",
                None,
                "The provider did not answer within the test timeout.",
            )
        }
        Err(_) => {
            return ProviderTestOutcome::failure(
                "provider_unreachable",
                None,
                "The provider discovery endpoint could not be reached.",
            )
        }
    };
    let status = response.status();
    if !status.is_success() {
        return ProviderTestOutcome::failure(
            "provider_rejected",
            Some(status.as_u16()),
            "The provider rejected the discovery request.",
        );
    }
    if response
        .content_length()
        .is_some_and(|len| len > PROVIDER_TEST_MAX_RESPONSE_BYTES)
    {
        return ProviderTestOutcome::failure(
            "invalid_response",
            Some(status.as_u16()),
            "The provider response was too large.",
        );
    }
    let mut bytes = Vec::new();
    loop {
        let chunk = match response.chunk().await {
            Ok(Some(chunk)) => chunk,
            Ok(None) => break,
            Err(error) if error.is_timeout() => {
                return ProviderTestOutcome::failure(
                    "provider_timeout",
                    Some(status.as_u16()),
                    "The provider did not finish within the test timeout.",
                )
            }
            Err(_) => {
                return ProviderTestOutcome::failure(
                    "invalid_response",
                    Some(status.as_u16()),
                    "The provider discovery response could not be read.",
                )
            }
        };
        if !append_provider_test_chunk(&mut bytes, &chunk) {
            return ProviderTestOutcome::failure(
                "invalid_response",
                Some(status.as_u16()),
                "The provider response was too large.",
            );
        }
    }
    let body: serde_json::Value = match serde_json::from_slice(&bytes) {
        Ok(body) => body,
        Err(_) => {
            return ProviderTestOutcome::failure(
                "invalid_response",
                Some(status.as_u16()),
                "The provider discovery response was not valid JSON.",
            )
        }
    };
    if body
        .get("issuer")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|issuer| !issuer.trim().is_empty())
    {
        ProviderTestOutcome::success(status.as_u16())
    } else {
        ProviderTestOutcome::failure(
            "invalid_response",
            Some(status.as_u16()),
            "The provider discovery document did not contain an issuer.",
        )
    }
}

/// `POST /api/cloud/admin/auth-providers/{provider}/test`
pub(crate) async fn test_auth_provider(
    State(service): State<Arc<SaasService>>,
    headers: HeaderMap,
    Path(provider_path): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let (provider, meta) = {
        let mut conn = service.pool().get().map_err(|e| internal_error("DB", e))?;
        require_platform_admin(&headers, &mut conn)?;
        let provider = LoginProvider::parse(&provider_path).map_err(map_policy_error)?;
        let meta = load_provider(&mut conn, provider)?.ok_or_else(|| not_found(provider))?;
        (provider, meta)
    };
    let secret_configured = vault_secret_configured(provider).await;
    let outcome = match preflight_provider_test(&meta, secret_configured) {
        Ok(url) => run_provider_test(&url).await,
        Err(failure) => ProviderTestOutcome::failure(failure.status, None, &failure.message),
    };
    let checked_at = chrono::Utc::now();
    let actor = actor_email(&headers);
    let details = audit_details(provider, meta.version, outcome.status, &["test"]);
    crate::payment_cards::record_cloud_audit(
        &service,
        Uuid::nil(),
        Some(actor.as_str()),
        "auth_provider.test",
        "auth_provider",
        Some(provider.as_str()),
        Some(&details),
    );
    Ok(Json(provider_test_response(provider, &outcome, checked_at)))
}

#[cfg(test)]
mod provider_test_response_limit_tests {
    use super::{append_provider_test_chunk, PROVIDER_TEST_MAX_RESPONSE_BYTES};

    #[test]
    fn accepts_exact_limit_and_rejects_the_next_byte() {
        let limit = PROVIDER_TEST_MAX_RESPONSE_BYTES as usize;
        let mut bytes = vec![0; limit - 2];

        assert!(append_provider_test_chunk(&mut bytes, b"ok"));
        assert_eq!(bytes.len(), limit);
        assert!(!append_provider_test_chunk(&mut bytes, b"!"));
        assert_eq!(bytes.len(), limit);
    }

    #[test]
    fn rejects_a_chunk_that_would_cross_the_limit_without_appending_it() {
        let limit = PROVIDER_TEST_MAX_RESPONSE_BYTES as usize;
        let mut bytes = vec![0; limit - 2];

        assert!(!append_provider_test_chunk(&mut bytes, b"bad"));
        assert_eq!(bytes.len(), limit - 2);
    }
}
