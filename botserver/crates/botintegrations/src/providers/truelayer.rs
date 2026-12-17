//! TrueLayer Data API v1 read-only adapter (#4392).
//!
//! The adapter only implements account, balance and transaction reads. It
//! never calls payment, mandate or transfer endpoints, never requests those
//! scopes, and returns masked account labels instead of full account numbers.
//! Normalization reuses the shared `botbanking::truelayer` rules before data
//! reaches the common importer.

use std::future::Future;
use std::pin::Pin;

use serde_json::{json, Value};

use botbanking::truelayer as tl;

pub use botbanking::truelayer::*;

use crate::providers::rest_client::{self, invalid, RestRequest, MAX_RESPONSE_BYTES};
use crate::providers::{
    ActionOutcome, ProviderAdapter, ERR_ACTION_NOT_AVAILABLE, ERR_CONSENT_INACTIVE,
};

pub const TRUELAYER_IMPLEMENTED_ACTIONS: &[&str] = &[
    "truelayer.accounts.list",
    "truelayer.balances.get",
    "truelayer.transactions.list",
];

const USER_AGENT: &str = "generalbots-botintegrations";
const MAX_TOKEN_LEN: usize = 4096;
const MAX_ACCOUNT_ID_LEN: usize = 128;

pub struct TruelayerAdapter;

struct Credentials {
    token: String,
}

impl Credentials {
    fn parse(credentials: &Value) -> Result<Self, String> {
        let object = credentials
            .as_object()
            .ok_or_else(|| invalid("stored credential envelope must be an object".to_string()))?;
        let token = object
            .get("token")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .ok_or_else(|| invalid("credential key token is missing or empty".to_string()))?;
        if token.len() > MAX_TOKEN_LEN {
            return Err(invalid(format!(
                "credential key token must be at most {MAX_TOKEN_LEN} characters"
            )));
        }
        Ok(Self {
            token: token.to_string(),
        })
    }

    fn headers(&self) -> Vec<(&'static str, String)> {
        vec![
            ("authorization", format!("Bearer {}", self.token)),
            ("accept", "application/json".to_string()),
            ("user-agent", USER_AGENT.to_string()),
        ]
    }
}

fn short_action(action: &str) -> Option<&'static str> {
    let trimmed = action.trim();
    let short = trimmed.strip_prefix("truelayer.").unwrap_or(trimmed);
    match short {
        "accounts.list" => Some("accounts.list"),
        "balances.get" => Some("balances.get"),
        "transactions.list" => Some("transactions.list"),
        _ => None,
    }
}

async fn get_json(
    credentials: &Credentials,
    path_and_query: &str,
    what: &str,
) -> Result<Value, String> {
    let response = rest_client::send(RestRequest {
        method: reqwest::Method::GET,
        url: format!("{}{}", tl::DATA_BASE_URL, path_and_query),
        headers: credentials.headers(),
        body: None,
        response_cap: MAX_RESPONSE_BYTES,
    })
    .await?;
    if matches!(response.status, 401 | 403 | 410) {
        log::warn!("truelayer {what} requires renewed consent (status {})", response.status);
        return Err(ERR_CONSENT_INACTIVE.to_string());
    }
    if response.status == 429 || response.status >= 500 {
        log::warn!("truelayer {what} unavailable with status {}", response.status);
        return Err("provider_unavailable".to_string());
    }
    response.require_success(what)?;
    response.json(what)
}

fn sanitize_account(account: &Value) -> Value {
    let provider = account.get("provider");
    json!({
        "account_id": account
            .get("account_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim(),
        "display_name": tl::mask_text(
            account.get("display_name").and_then(Value::as_str).unwrap_or(""),
            80
        ),
        "masked_account": tl::masked_account(account),
        "currency": tl::normalize_currency(
            account.get("currency").and_then(Value::as_str).unwrap_or("")
        ),
        "account_type": account
            .get("account_type")
            .and_then(Value::as_str)
            .unwrap_or(""),
        "provider_id": provider
            .and_then(|value| value.get("provider_id"))
            .and_then(Value::as_str)
            .unwrap_or(""),
        "provider_name": provider
            .and_then(|value| value.get("display_name"))
            .and_then(Value::as_str)
            .unwrap_or(""),
    })
}

fn sanitize_balance(balance: &Value) -> Value {
    json!({
        "currency": tl::normalize_currency(
            balance.get("currency").and_then(Value::as_str).unwrap_or("")
        ),
        "available": balance.get("available").cloned().unwrap_or(Value::Null),
        "current": balance.get("current").cloned().unwrap_or(Value::Null),
        "overdraft": balance.get("overdraft").cloned().unwrap_or(Value::Null),
    })
}

fn query_string(params: &Value) -> Result<String, String> {
    let mut query = String::new();
    for key in ["from", "to", "type"] {
        if let Some(value) = params.get(key).and_then(Value::as_str) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                rest_client::push_query_pair(&mut query, key, trimmed);
            }
        }
    }
    Ok(query)
}

fn normalize_transaction_page(account_id: &str, params: &Value, body: &Value) -> Result<Value, String> {
    let country = params
        .get("country")
        .and_then(Value::as_str)
        .unwrap_or("GB");
    let timezone = params
        .get("timezone")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| tl::default_timezone(country).map(str::to_string))
        .ok_or_else(|| invalid("country or timezone is required".to_string()))?;
    let currency = params
        .get("currency")
        .and_then(Value::as_str)
        .map(tl::normalize_currency)
        .unwrap_or_default();
    let context = tl::TruelayerImportContext {
        branch_id: params
            .get("branch_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        environment: params
            .get("environment")
            .and_then(Value::as_str)
            .unwrap_or("sandbox")
            .to_string(),
        connection_id: params
            .get("connection_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        account_id: account_id.to_string(),
        currency,
        timezone,
    };
    let rows = body
        .get("results")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let (transactions, rejected) = tl::normalize_transactions(&context, &rows);
    let mut pending = 0u32;
    let mut settled = 0u32;
    let normalized: Vec<Value> = transactions
        .into_iter()
        .map(|transaction| {
            if transaction.status == botbanking::feed_core::FeedStatus::Pending {
                pending += 1;
            } else if transaction.status == botbanking::feed_core::FeedStatus::Posted {
                settled += 1;
            }
            json!({
                "provider": transaction.provider_slug,
                "account_id": transaction.source_account_id,
                "external_id": transaction.external_id,
                "status": transaction.status.as_str(),
                "amount_minor": transaction.amount_minor,
                "currency": transaction.currency,
                "booking_date": transaction.booking_date,
                "value_date": transaction.value_date,
                "source_reference": transaction.source_reference,
                "reversal_of": transaction.reversal_of,
                "description_masked": transaction.description_masked,
            })
        })
        .collect();
    let rejected_json: Vec<Value> = rejected
        .into_iter()
        .map(|row| json!({ "reason": row.reason }))
        .collect();
    Ok(json!({
        "api_version": tl::API_VERSION,
        "account_id": account_id,
        "transactions": normalized,
        "pending_count": pending,
        "settled_count": settled,
        "rejected_count": rejected_json.len(),
        "rejected": rejected_json,
    }))
}

impl TruelayerAdapter {
    async fn accounts(&self, credentials: &Credentials) -> Result<ActionOutcome, String> {
        let value = get_json(credentials, "/accounts", "truelayer accounts").await?;
        let results = value
            .get("results")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let accounts: Vec<Value> = results
            .iter()
            .map(sanitize_account)
            .filter(|account| {
                account
                    .get("account_id")
                    .and_then(Value::as_str)
                    .map(|id| !id.is_empty())
                    .unwrap_or(false)
            })
            .collect();
        let count = accounts.len();
        Ok(ActionOutcome {
            summary: format!("Listed {count} authorized TrueLayer account(s)."),
            data: json!({ "api_version": tl::API_VERSION, "accounts": accounts }),
            truncated: false,
        })
    }

    async fn balance(&self, credentials: &Credentials, params: &Value) -> Result<ActionOutcome, String> {
        let account_id = rest_client::required_text(params, "account_id", MAX_ACCOUNT_ID_LEN)?;
        let path = format!(
            "/accounts/{}/balance",
            urlencoding::encode(&account_id)
        );
        let value = get_json(credentials, &path, "truelayer balance").await?;
        let results = value
            .get("results")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let balances: Vec<Value> = results.iter().map(sanitize_balance).collect();
        Ok(ActionOutcome {
            summary: format!("Read balances for {account_id}."),
            data: json!({ "api_version": tl::API_VERSION, "balances": balances }),
            truncated: false,
        })
    }

    async fn transactions(
        &self,
        credentials: &Credentials,
        params: &Value,
    ) -> Result<ActionOutcome, String> {
        let account_id = rest_client::required_text(params, "account_id", MAX_ACCOUNT_ID_LEN)?;
        let query = query_string(params)?;
        let mut path = format!(
            "/accounts/{}/transactions",
            urlencoding::encode(&account_id)
        );
        if !query.is_empty() {
            path.push('?');
            path.push_str(&query);
        }
        let value = get_json(credentials, &path, "truelayer transactions").await?;
        let data = normalize_transaction_page(&account_id, params, &value)?;
        let total = data
            .get("transactions")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or(0);
        Ok(ActionOutcome {
            summary: format!("Read {total} TrueLayer transaction(s) for {account_id}."),
            data,
            truncated: false,
        })
    }
}

impl ProviderAdapter for TruelayerAdapter {
    fn provider(&self) -> &'static str {
        "truelayer"
    }

    fn implemented_actions(&self) -> &'static [&'static str] {
        TRUELAYER_IMPLEMENTED_ACTIONS
    }

    /// Bank-feed actions are control-plane reads only. Returning an empty chat
    /// catalog prevents account data or feed credentials from being offered to
    /// Chat/LLM execution.
    fn safe_action_catalog(&self) -> Vec<crate::providers::LlmSafeAction> {
        Vec::new()
    }

    fn invoke<'a>(
        &'a self,
        action: &'a str,
        credentials: &'a Value,
        params: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<ActionOutcome, String>> + Send + 'a>> {
        Box::pin(async move {
            let Some(short) = short_action(action) else {
                return Err(ERR_ACTION_NOT_AVAILABLE.to_string());
            };
            if !params.is_object() {
                return Err(invalid("params must be a JSON object".to_string()));
            }
            let credentials = Credentials::parse(credentials)?;
            match short {
                "accounts.list" => self.accounts(&credentials).await,
                "balances.get" => self.balance(&credentials, params).await,
                "transactions.list" => self.transactions(&credentials, params).await,
                _ => Err(ERR_ACTION_NOT_AVAILABLE.to_string()),
            }
        })
    }
}
