//! Plaid read-only actions over the shared HTTP client (#4391).

use serde_json::{json, Value};

use crate::providers::plaid::{
    normalize_transaction, PlaidImportContext, PLAID_ERR_ACCOUNT_NOT_GRANTED,
    PLAID_ERR_LISTING_CAP, PROVIDER_SLUG,
};
use crate::providers::{ActionOutcome, ERR_ACTION_NOT_AVAILABLE, ERR_INVALID_REQUEST};

use super::client::{fetch_accounts, fetch_transactions_page, PlaidCredentials};

async fn fetch_statement_rows(credentials: &PlaidCredentials) -> Result<Vec<Value>, String> {
    let response = super::client::post_json(
        credentials,
        "/statements/list",
        json!({}),
        true,
    )
    .await?;
    let allowed: std::collections::BTreeSet<&str> = credentials
        .allowed_accounts
        .iter()
        .map(|account| account.trim())
        .collect();
    let mut rows = Vec::new();
    if let Some(accounts) = response.get("accounts").and_then(Value::as_array) {
        for account in accounts {
            let Some(account_id) = account
                .get("account_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            if !allowed.contains(account_id) {
                continue;
            }
            if let Some(statements) = account.get("statements").and_then(Value::as_array) {
                for statement in statements {
                    rows.push(json!({
                        "account_id": account_id,
                        "statement_id": statement.get("statement_id").cloned().unwrap_or(Value::Null),
                        "month": statement.get("month").cloned().unwrap_or(Value::Null),
                        "year": statement.get("year").cloned().unwrap_or(Value::Null),
                    }));
                }
            }
        }
    }
    Ok(rows)
}

fn sanitize_transaction_rows(
    credentials: &PlaidCredentials,
    raw_rows: &[Value],
    query: Option<&str>,
    allowed_account: Option<&str>,
) -> Vec<Value> {
    let allowed: std::collections::BTreeSet<&str> = credentials
        .allowed_accounts
        .iter()
        .map(|account| account.trim())
        .collect();
    let query = query.map(|value| value.trim().to_ascii_lowercase());
    let mut output = Vec::new();
    for raw in raw_rows {
        let Some(account_id) = raw
            .get("account_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            continue;
        };
        if !allowed.contains(account_id) {
            continue;
        }
        if let Some(allowed_account) = allowed_account {
            if allowed_account != account_id {
                continue;
            }
        }
        if let Some(query) = query.as_deref() {
            let haystack = format!(
                "{} {} {}",
                raw.get("name").and_then(Value::as_str).unwrap_or(""),
                raw.get("merchant_name").and_then(Value::as_str).unwrap_or(""),
                raw.get("category")
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(" ")
                    })
                    .unwrap_or_default()
            )
            .to_ascii_lowercase();
            if !haystack.contains(query) {
                continue;
            }
        }
        let currency = raw
            .get("iso_currency_code")
            .or_else(|| raw.get("unofficial_currency_code"))
            .or_else(|| raw.get("currency"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or("")
            .to_ascii_uppercase();
        let country = if currency == "CAD" { "CA" } else { "US" };
        let context = PlaidImportContext {
            branch_id: String::new(),
            connection_id: String::new(),
            environment: credentials.environment.clone(),
            account_id: account_id.to_string(),
            currency: currency.clone(),
            country: country.to_string(),
        };
        let Ok(transaction) = normalize_transaction(&context, raw) else {
            continue;
        };
        if transaction.currency != currency {
            continue;
        }
        output.push(json!({
            "transaction_id": raw.get("transaction_id").cloned().unwrap_or(Value::Null),
            "pending_transaction_id": raw.get("pending_transaction_id").cloned().unwrap_or(Value::Null),
            "account_id": transaction.source_account_id.clone(),
            "amount_minor": transaction.amount_minor,
            "currency": transaction.currency,
            "booking_date": transaction.booking_date,
            "value_date": transaction.value_date,
            "status": transaction.status.as_str(),
            "description": transaction.description_masked,
            "source_account_id": transaction.source_account_id,
            "institution_country": country,
        }));
    }
    output
}

fn param_text(params: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = params.get(*key).and_then(Value::as_str) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn limit_from(params: &Value) -> usize {
    params
        .get("limit")
        .and_then(Value::as_u64)
        .map(|value| value.clamp(1, PLAID_ERR_LISTING_CAP as u64) as usize)
        .unwrap_or(PLAID_ERR_LISTING_CAP)
}

/// Execute one read-only Plaid action after validating credentials, account
/// grants and parameters.
pub(crate) async fn invoke(
    action: &str,
    credentials: &Value,
    params: &Value,
) -> Result<ActionOutcome, String> {
    if !params.is_object() {
        return Err(format!("{ERR_INVALID_REQUEST}: params must be a JSON object"));
    }
    let credentials = PlaidCredentials::parse(credentials)?;
    match action {
        "plaid.accounts.list" => {
            let (accounts, omitted) = fetch_accounts(&credentials, false).await?;
            let limit = limit_from(params);
            let accounts: Vec<Value> = accounts.into_iter().take(limit).collect();
            Ok(ActionOutcome {
                summary: format!("Listed {} authorized Plaid account(s).", accounts.len()),
                data: json!({
                    "provider": PROVIDER_SLUG,
                    "accounts": accounts,
                    "omitted_unsupported": omitted,
                    "read_only": true,
                }),
                truncated: accounts.len() >= limit,
            })
        }
        "plaid.balances.get" => {
            let account_id = param_text(params, &["account_id", "resource_id"]);
            if let Some(account_id) = account_id.as_deref() {
                if !credentials.account_allowed(account_id) {
                    return Err(PLAID_ERR_ACCOUNT_NOT_GRANTED.to_string());
                }
            }
            let (accounts, omitted) = fetch_accounts(&credentials, true).await?;
            let accounts: Vec<Value> = accounts
                .into_iter()
                .filter(|account| match account_id.as_deref() {
                    Some(expected) => account.get("account_id").and_then(Value::as_str) == Some(expected),
                    None => true,
                })
                .collect();
            if accounts.is_empty() && account_id.is_some() {
                return Err(PLAID_ERR_ACCOUNT_NOT_GRANTED.to_string());
            }
            Ok(ActionOutcome {
                summary: format!("Read Plaid balances for {} authorized account(s).", accounts.len()),
                data: json!({
                    "provider": PROVIDER_SLUG,
                    "accounts": accounts,
                    "omitted_unsupported": omitted,
                    "read_only": true,
                }),
                truncated: false,
            })
        }
        "plaid.transactions.list" | "plaid.transactions.search" => {
            let account_id = param_text(params, &["account_id", "resource_id"]);
            if let Some(account_id) = account_id.as_deref() {
                if !credentials.account_allowed(account_id) {
                    return Err(PLAID_ERR_ACCOUNT_NOT_GRANTED.to_string());
                }
            }
            let query = if action == "plaid.transactions.search" {
                Some(
                    param_text(params, &["query", "q"])
                        .ok_or_else(|| format!("{ERR_INVALID_REQUEST}: query is required"))?,
                )
            } else {
                None
            };
            let limit = limit_from(params);
            let mut raw_rows: Vec<Value> = Vec::new();
            let mut cursor: Option<String> = None;
            let mut pages = 0_usize;
            loop {
                let page = fetch_transactions_page(&credentials, cursor.as_deref()).await?;
                pages += 1;
                for key in ["added", "modified"] {
                    if let Some(items) = page.get(key).and_then(Value::as_array) {
                        raw_rows.extend(items.iter().cloned());
                    }
                }
                let has_more = page.get("has_more").and_then(Value::as_bool).unwrap_or(false);
                cursor = page
                    .get("next_cursor")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string);
                if !has_more || pages >= 20 {
                    break;
                }
                if cursor.is_none() {
                    break;
                }
            }
            let mut rows = sanitize_transaction_rows(
                &credentials,
                &raw_rows,
                query.as_deref(),
                account_id.as_deref(),
            );
            let truncated = rows.len() > limit;
            rows.truncate(limit);
            Ok(ActionOutcome {
                summary: format!("Listed {} Plaid transaction(s).", rows.len()),
                data: json!({
                    "provider": PROVIDER_SLUG,
                    "transactions": rows,
                    "next_cursor_present": cursor.is_some(),
                    "pages_read": pages,
                    "read_only": true,
                }),
                truncated,
            })
        }
        "plaid.statements.list" => {
            let rows = fetch_statement_rows(&credentials).await?;
            Ok(ActionOutcome {
                summary: format!("Listed {} Plaid statement(s).", rows.len()),
                data: json!({
                    "provider": PROVIDER_SLUG,
                    "statements": rows,
                    "read_only": true,
                }),
                truncated: false,
            })
        }
        _ => Err(ERR_ACTION_NOT_AVAILABLE.to_string()),
    }
}
