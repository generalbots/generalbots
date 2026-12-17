use base64::Engine as _;
use serde_json::Value;

use crate::oauth;
use crate::scope::ConnectionScope;
use crate::state::IntegrationState;

use crate::banking_store::BankingAuthorizationRequest;
use super::BankingCallbackQuery;

pub(super) fn scopes_from_token_body(
    body: &Value,
    query: &BankingCallbackQuery,
    request: &BankingAuthorizationRequest,
) -> Vec<String> {
    if let Some(raw) = body.get("scope").and_then(Value::as_str) {
        return crate::banking_core::parse_scope_list(raw);
    }
    if let Some(items) = body.get("scope").and_then(Value::as_array) {
        let joined = items
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(" ");
        return crate::banking_core::parse_scope_list(&joined);
    }
    if let Some(raw) = query.scope.as_deref() {
        return crate::banking_core::parse_scope_list(raw);
    }
    request.requested_scopes.clone()
}

pub(super) fn accounts_from_value(value: &Value) -> Vec<String> {
    let mut accounts = Vec::new();
    let Some(items) = value.as_array() else {
        return accounts;
    };
    for item in items {
        if let Some(text) = item.as_str() {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                accounts.push(trimmed.to_string());
            }
        } else if let Some(object) = item.as_object() {
            for key in ["account_id", "accountId", "account_ref", "accountRef", "id"] {
                if let Some(text) = object.get(key).and_then(Value::as_str) {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        accounts.push(trimmed.to_string());
                        break;
                    }
                }
            }
        }
    }
    accounts
}

pub(super) fn accounts_from_query(raw: Option<&str>) -> Vec<String> {
    raw.map(|value| {
        value
            .split(|character: char| character.is_whitespace() || character == ',')
            .map(str::trim)
            .filter(|account| !account.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

pub(super) async fn exchange_provider_code(
    state: &IntegrationState,
    scope: &ConnectionScope,
    provider: &str,
    request: &BankingAuthorizationRequest,
    code: &str,
) -> Result<Value, String> {
    let config = oauth::provider_config(provider)
        .ok_or_else(|| "provider_config_missing".to_string())?;
    let (client, _) = oauth::load_client_or_managed(state, scope, provider)
        .await
        .map_err(|_| "oauth_client_missing".to_string())?;
    let client_id = client
        .get("client_id")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| "client_id_missing".to_string())?
        .to_string();
    let client_secret = client
        .get("client_secret")
        .and_then(Value::as_str)
        .map(str::to_string);
    if config.basic_client_auth && client_secret.as_deref().unwrap_or("").is_empty() {
        return Err("client_secret_missing".to_string());
    }
    let base = request.base.trim_end_matches('/');
    let redirect_uri = format!(
        "{base}/api/bots/{}/integration-connections/{}/banking/callback",
        scope.bot_id,
        request
            .connection_id
            .map(|id| id.to_string())
            .unwrap_or_default()
    );
    let http = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|_| "http_client_failed".to_string())?;
    let mut form: Vec<(&str, String)> = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code.to_string()),
        ("client_id", client_id.clone()),
        ("redirect_uri", redirect_uri),
        ("code_verifier", request.pkce_verifier.clone()),
    ];
    if let Some(secret) = client_secret.as_deref().filter(|value| !value.is_empty()) {
        form.push(("client_secret", secret.to_string()));
    }
    let mut outgoing = http.post(config.token_url).form(&form);
    if config.basic_client_auth {
        let secret = client_secret.as_deref().unwrap_or("");
        let basic = base64::engine::general_purpose::STANDARD
            .encode(format!("{client_id}:{secret}"));
        outgoing = outgoing.header(axum::http::header::AUTHORIZATION, format!("Basic {basic}"));
    }
    let response = outgoing
        .send()
        .await
        .map_err(|_| "provider_unreachable".to_string())?;
    let status = response.status();
    let body: Value = response.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        return Err(format!("provider_status_{}", status.as_u16()));
    }
    if body
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|token| !token.trim().is_empty())
        .is_none()
    {
        return Err("provider_token_missing".to_string());
    }
    Ok(body)
}
