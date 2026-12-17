//! Plaid HTTP client, Link token and credential envelope handling (#4391).
//!
//! Every request validates the credential envelope and parameter shape before
//! any network use. Provider error details are logged only as status/error
//! code; secrets and raw account numbers never enter outcomes or errors.

use std::collections::BTreeSet;

use serde_json::{json, Value};

use crate::providers::plaid::{
    build_link_token_payload, classify_plaid_error_value, hosted_link_url, normalize_account,
    normalize_environment, PlaidError, PLAID_ERR_ACCOUNT_NOT_GRANTED,
    PLAID_ERR_INSTITUTION_DOWN, PLAID_ERR_NOT_CONFIGURED, PLAID_ERR_PRODUCT_UNAVAILABLE,
    PLAID_ERR_PROVIDER_UNAVAILABLE, PLAID_ERR_RATE_LIMITED, PLAID_ERR_REAUTH_REQUIRED,
    PLAID_SYNC_MUTATION_ERROR, READ_ONLY_SCOPES,
};
use crate::providers::rest_client::{send, RestRequest, MAX_RESPONSE_BYTES};
use crate::providers::ERR_INVALID_REQUEST;

const PLAID_ALLOWED_PATHS: [&str; 8] = [
    "/link/token/create",
    "/item/public_token/exchange",
    "/accounts/get",
    "/accounts/balance/get",
    "/transactions/sync",
    "/statements/list",
    "/item/remove",
    "/webhook_verification_key/get",
];

#[derive(Debug, Clone)]
pub struct PlaidCredentials {
    pub(crate) client_id: String,
    pub(crate) secret: String,
    pub(crate) access_token: Option<String>,
    pub(crate) environment: String,
    pub(crate) allowed_accounts: Vec<String>,
    pub(crate) country: Option<String>,
}

impl PlaidCredentials {
    pub(crate) fn parse(credentials: &Value) -> Result<Self, String> {
        let client_id = text_field(credentials, &["client_id", "plaid_client_id"])
            .ok_or_else(|| format!("{ERR_INVALID_REQUEST}: plaid client_id is required"))?;
        let secret = text_field(credentials, &["client_secret", "secret", "plaid_secret"])
            .ok_or_else(|| format!("{ERR_INVALID_REQUEST}: plaid client_secret is required"))?;
        let access_token = text_field(credentials, &["access_token", "plaid_access_token"]);
        let environment = normalize_environment(
            text_field(credentials, &["environment", "plaid_environment"])
                .as_deref()
                .unwrap_or("sandbox"),
        )
        .map_err(|error| format!("{ERR_INVALID_REQUEST}: {error}"))?
        .to_string();
        let allowed_accounts = account_list(credentials, &["allowed_accounts", "allowed_account_ids"]);
        let country = text_field(credentials, &["country", "institution_country"]);
        Ok(Self {
            client_id,
            secret,
            access_token,
            environment,
            allowed_accounts,
            country,
        })
    }

    pub(crate) fn require_access_token(&self) -> Result<&str, String> {
        self.access_token
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| format!("{ERR_INVALID_REQUEST}: plaid access_token is required"))
    }

    pub(super) fn allowed_set(&self) -> BTreeSet<&str> {
        self.allowed_accounts
            .iter()
            .map(|account| account.trim())
            .filter(|account| !account.is_empty())
            .collect()
    }

    pub(super) fn account_allowed(&self, account_id: &str) -> bool {
        self.allowed_set().contains(account_id.trim())
    }
}

fn text_field(credentials: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = credentials.get(*key) {
            if let Some(text) = value.as_str() {
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    return Some(trimmed.to_string());
                }
            }
        }
    }
    None
}

fn account_list(credentials: &Value, keys: &[&str]) -> Vec<String> {
    let mut accounts = BTreeSet::new();
    for key in keys {
        let Some(value) = credentials.get(*key) else {
            continue;
        };
        match value {
            Value::Array(items) => {
                for item in items {
                    if let Some(text) = item.as_str() {
                        let trimmed = text.trim();
                        if !trimmed.is_empty() {
                            accounts.insert(trimmed.to_string());
                        }
                    }
                }
            }
            Value::String(text) => {
                let trimmed = text.trim();
                if trimmed.starts_with('[') {
                    if let Ok(Value::Array(items)) = serde_json::from_str(trimmed) {
                        for item in items {
                            if let Some(account) = item.as_str() {
                                let account = account.trim();
                                if !account.is_empty() {
                                    accounts.insert(account.to_string());
                                }
                            }
                        }
                    }
                } else {
                    for account in trimmed.split(',') {
                        let account = account.trim();
                        if !account.is_empty() {
                            accounts.insert(account.to_string());
                        }
                    }
                }
            }
            _ => {}
        }
    }
    accounts.into_iter().collect()
}

/// Map a sanitized client error sentinel back to the shared Plaid error enum.
pub fn classify_client_error(detail: &str) -> PlaidError {
    match detail.trim() {
        PLAID_SYNC_MUTATION_ERROR => PlaidError::MutationDuringPagination,
        PLAID_ERR_REAUTH_REQUIRED => PlaidError::ItemLoginRequired,
        PLAID_ERR_RATE_LIMITED => PlaidError::RateLimited,
        PLAID_ERR_INSTITUTION_DOWN => PlaidError::InstitutionDown,
        PLAID_ERR_PRODUCT_UNAVAILABLE => PlaidError::ProductUnavailable,
        PLAID_ERR_ACCOUNT_NOT_GRANTED => PlaidError::AccountNotGranted,
        PLAID_ERR_PROVIDER_UNAVAILABLE => PlaidError::InstitutionDown,
        other => PlaidError::Shared(other.to_string()),
    }
}

pub(super) fn action_error_for_plaid(error: &PlaidError) -> String {
    match error {
        PlaidError::MutationDuringPagination => PLAID_SYNC_MUTATION_ERROR.to_string(),
        PlaidError::ItemLoginRequired => PLAID_ERR_REAUTH_REQUIRED.to_string(),
        PlaidError::RateLimited => PLAID_ERR_RATE_LIMITED.to_string(),
        PlaidError::InstitutionDown => PLAID_ERR_INSTITUTION_DOWN.to_string(),
        PlaidError::ProductUnavailable => PLAID_ERR_PRODUCT_UNAVAILABLE.to_string(),
        PlaidError::AccountNotGranted => PLAID_ERR_ACCOUNT_NOT_GRANTED.to_string(),
        PlaidError::InvalidEnvironment(_) => PLAID_ERR_NOT_CONFIGURED.to_string(),
        other => format!("{ERR_INVALID_REQUEST}: {}", other.code()),
    }
}

pub(super) async fn post_json(
    credentials: &PlaidCredentials,
    path: &str,
    mut body: Value,
    require_access_token: bool,
) -> Result<Value, String> {
    if !PLAID_ALLOWED_PATHS.contains(&path) {
        return Err(format!("{ERR_INVALID_REQUEST}: unsupported Plaid endpoint"));
    }
    if !body.is_object() {
        return Err(format!("{ERR_INVALID_REQUEST}: request body must be an object"));
    }
    body["client_id"] = Value::String(credentials.client_id.clone());
    body["secret"] = Value::String(credentials.secret.clone());
    if require_access_token {
        let token = credentials.require_access_token()?;
        body["access_token"] = Value::String(token.to_string());
    }
    let base_url = super::environment_base_url(&credentials.environment)
        .map_err(|error| action_error_for_plaid(&error))?;
    let encoded = serde_json::to_vec(&body)
        .map_err(|_| format!("{ERR_INVALID_REQUEST}: request encoding failed"))?;
    let response = send(RestRequest {
        method: reqwest::Method::POST,
        url: format!("{base_url}{path}"),
        headers: vec![("content-type", "application/json".to_string())],
        body: Some(encoded),
        response_cap: MAX_RESPONSE_BYTES,
    })
    .await
    .map_err(|error| {
        log::warn!("plaid request {path} failed before response: {error}");
        PLAID_ERR_PROVIDER_UNAVAILABLE.to_string()
    })?;
    if !(200..300).contains(&response.status) {
        let parsed: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        let code = parsed
            .get("error_code")
            .and_then(Value::as_str)
            .unwrap_or("UNKNOWN");
        let error = classify_plaid_error_value(response.status, &parsed);
        log::warn!("plaid request {path} failed with status {} code {}", response.status, code);
        return Err(action_error_for_plaid(&error));
    }
    serde_json::from_slice(&response.body).map_err(|error| {
        log::warn!("plaid request {path} returned malformed JSON: {error}");
        PLAID_ERR_PROVIDER_UNAVAILABLE.to_string()
    })
}

pub(super) fn account_country(credentials: &PlaidCredentials, raw: &Value) -> String {
    if let Some(country) = raw
        .get("country")
        .or_else(|| raw.get("country_code"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        return country.to_ascii_uppercase();
    }
    if let Some(country) = credentials.country.as_deref() {
        return country.trim().to_ascii_uppercase();
    }
    let currency = raw
        .get("balances")
        .and_then(|value| value.get("iso_currency_code"))
        .or_else(|| raw.get("iso_currency_code"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    match currency.as_str() {
        "USD" => "US".to_string(),
        "CAD" => "CA".to_string(),
        _ => String::new(),
    }
}

pub(super) fn sanitized_accounts(
    credentials: &PlaidCredentials,
    response: &Value,
    include_balances: bool,
) -> Result<(Vec<Value>, usize), String> {
    let accounts = response
        .get("accounts")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("{ERR_INVALID_REQUEST}: plaid response has no accounts array"))?;
    let allowed = credentials.allowed_set();
    let mut output = Vec::new();
    let mut omitted = 0_usize;
    for raw in accounts {
        let Some(account_id) = raw
            .get("account_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            omitted += 1;
            continue;
        };
        if !allowed.contains(account_id) {
            continue;
        }
        let country = account_country(credentials, raw);
        let normalized = match normalize_account(raw, &country, true) {
            Ok(account) => account,
            Err(_) => {
                omitted += 1;
                continue;
            }
        };
        let mut row = json!({
            "account_id": normalized.provider_account_id,
            "masked_account": normalized.masked_account,
            "name": normalized.display_name_masked,
            "type": normalized.account_type,
            "currency": normalized.currency,
            "country": normalized.country,
            "institution_id": normalized.institution_id,
            "institution_name": normalized.institution_name,
        });
        if include_balances {
            if let Some(balances) = raw.get("balances") {
                row["available"] = balances.get("available").cloned().unwrap_or(Value::Null);
                row["current"] = balances.get("current").cloned().unwrap_or(Value::Null);
                row["limit"] = balances.get("limit").cloned().unwrap_or(Value::Null);
            }
        }
        output.push(row);
    }
    Ok((output, omitted))
}

pub async fn fetch_accounts(
    credentials: &PlaidCredentials,
    include_balances: bool,
) -> Result<(Vec<Value>, usize), String> {
    let path = if include_balances {
        "/accounts/balance/get"
    } else {
        "/accounts/get"
    };
    let response = post_json(credentials, path, json!({}), true).await?;
    sanitized_accounts(credentials, &response, include_balances)
}

/// Create a Plaid Link token for the approved hosted Link flow. Only the
/// read-only Transactions product and US/CA country are requested.
pub async fn create_link_token(
    credentials: &PlaidCredentials,
    client_user_id: &str,
    country: &str,
    language: &str,
    webhook: Option<&str>,
    redirect_uri: Option<&str>,
) -> Result<Value, String> {
    let client_id = credentials.client_id.trim();
    let secret = credentials.secret.trim();
    let payload = build_link_token_payload(
        client_id,
        secret,
        client_user_id,
        country,
        language,
        webhook,
        redirect_uri,
    )
    .map_err(|error| action_error_for_plaid(&error))?;
    let response = post_json(credentials, "/link/token/create", payload, false).await?;
    let link_token = response
        .get("link_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| PLAID_ERR_PROVIDER_UNAVAILABLE.to_string())?;
    let hosted = response
        .get("hosted_link_url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| value.starts_with("https://"))
        .map(str::to_string)
        .unwrap_or_else(|| hosted_link_url(link_token));
    Ok(json!({
        "link_token": link_token,
        "hosted_link_url": hosted,
        "expiration": response.get("expiration").cloned().unwrap_or(Value::Null),
        "read_only_products": ["transactions"],
        "read_only_scopes": READ_ONLY_SCOPES,
    }))
}

#[derive(Debug, Clone)]
pub struct PlaidExchangeResult {
    pub access_token: String,
    pub item_id: String,
}

/// Exchange a Link public token for a durable Item access token. The result
/// must be written to ConnectionVault and never returned to the browser.
pub async fn exchange_public_token(
    credentials: &PlaidCredentials,
    public_token: &str,
) -> Result<PlaidExchangeResult, String> {
    if public_token.trim().is_empty() {
        return Err(format!("{ERR_INVALID_REQUEST}: public_token is required"));
    }
    let response = post_json(
        credentials,
        "/item/public_token/exchange",
        json!({ "public_token": public_token.trim() }),
        false,
    )
    .await?;
    let access_token = response
        .get("access_token")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| PLAID_ERR_PROVIDER_UNAVAILABLE.to_string())?
        .to_string();
    let item_id = response
        .get("item_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| PLAID_ERR_PROVIDER_UNAVAILABLE.to_string())?
        .to_string();
    Ok(PlaidExchangeResult {
        access_token,
        item_id,
    })
}

/// Fetch one `/transactions/sync` page for the Item-scoped cursor.
pub async fn fetch_transactions_page(
    credentials: &PlaidCredentials,
    cursor: Option<&str>,
) -> Result<Value, String> {
    let mut body = json!({});
    if let Some(cursor) = cursor.map(str::trim).filter(|value| !value.is_empty()) {
        body["cursor"] = Value::String(cursor.to_string());
    }
    post_json(credentials, "/transactions/sync", body, true).await
}
