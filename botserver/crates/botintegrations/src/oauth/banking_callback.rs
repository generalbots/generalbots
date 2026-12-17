//! TrueLayer hosted-consent callback helpers (#4392).
//!
//! Keeps `callback.rs` below the size limit while enforcing read-only scopes,
//! recording the explicit environment and creating the pending consent row
//! that must be completed with selected accounts before any feed read runs.

use super::*;
use crate::banking::{binding_from_scope, ensure_schema, load_consent, save_consent};
use crate::banking_core::{
    is_banking_provider, validate_required_scopes, BankingConsent,
};

pub(crate) enum BankingScopes {
    Rejected,
    Accepted(Option<Vec<String>>),
}

pub(crate) fn parse_scope_list(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => text
            .split_whitespace()
            .map(str::trim)
            .filter(|scope| !scope.is_empty())
            .map(str::to_string)
            .collect(),
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .flat_map(|text| text.split_whitespace())
            .map(str::trim)
            .filter(|scope| !scope.is_empty())
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn validate_token_scopes(
    provider: &str,
    raw_scopes: &Value,
    config: &OAuthProviderConfig,
) -> BankingScopes {
    if !is_banking_provider(provider) {
        return BankingScopes::Accepted(None);
    }
    let mut scopes = parse_scope_list(raw_scopes);
    if scopes.is_empty() && provider.eq_ignore_ascii_case("truelayer") {
        scopes = config.scopes.split_whitespace().map(str::to_string).collect();
    }
    if scopes.is_empty() {
        return BankingScopes::Accepted(None);
    }
    if let Err(error) = validate_required_scopes(provider, &scopes) {
        log::warn!("banking callback rejected token scopes for {provider}: {error}");
        return BankingScopes::Rejected;
    }
    BankingScopes::Accepted(Some(scopes))
}

pub(crate) fn stored_scopes(raw_scopes: &Value, banking_scopes: Option<&[String]>) -> Value {
    match banking_scopes {
        Some(scopes) => json!(scopes),
        None => raw_scopes.clone(),
    }
}

pub(crate) fn environment(client: &Value) -> String {
    client
        .get("environment")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("sandbox")
        .to_ascii_lowercase()
}

pub(crate) fn connection_configuration(provider: &str, environment: &str) -> Value {
    if provider.eq_ignore_ascii_case("truelayer") {
        json!({
            "via": "authorization-code",
            "banking_feed": true,
            "api_version": "v1",
            "environment": environment,
        })
    } else {
        json!({ "via": "authorization-code" })
    }
}

pub(crate) fn record_pending_consent(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
    provider: &str,
    scopes: &[String],
    environment: &str,
    now: i64,
) {
    if let Err(error) =
        record_pending_inner(conn, scope, connection_id, provider, scopes, environment, now)
    {
        log::warn!("banking consent pending row failed for {connection_id}: {error:?}");
    }
}

fn record_pending_inner(
    conn: &mut PgConnection,
    scope: &ConnectionScope,
    connection_id: Uuid,
    provider: &str,
    scopes: &[String],
    environment: &str,
    now: i64,
) -> Result<(), IntegrationError> {
    ensure_schema(conn)?;
    if load_consent(conn, scope, connection_id)?.is_some() {
        return Ok(());
    }
    let mut consent = BankingConsent::new_pending(
        &connection_id.to_string(),
        binding_from_scope(scope),
        provider,
        environment,
        now,
    );
    consent.granted_scopes = scopes.to_vec();
    save_consent(conn, scope, &consent)?;
    Ok(())
}
