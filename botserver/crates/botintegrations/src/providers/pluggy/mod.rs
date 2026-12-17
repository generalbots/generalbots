//! Pluggy Open Finance read-only provider adapter (#4388).
//!
//! Implements the five read actions advertised by the Banking catalog. Every
//! action returns normalized, masked data; raw provider records and account
//! numbers never cross this boundary. Only read endpoints are ever invoked,
//! so transfer, Pix initiation and payment mandates are structurally absent.

mod client;

use serde_json::{json, Value};

use crate::banking_pluggy::{
    discover_accounts, map_balance, map_transaction, parse_transaction_page,
    PluggyMappingContext, PLUGGY_PROVIDER,
};
use crate::providers::rest_client;
use crate::providers::{ActionOutcome, ProviderAdapter, ERR_ACTION_NOT_AVAILABLE};

pub(crate) use client::{PluggyClient, PluggyCreds};

pub const PLUGGY_IMPLEMENTED_ACTIONS: &[&str] = &[
    "pluggy.accounts.list",
    "pluggy.balances.get",
    "pluggy.transactions.list",
    "pluggy.transactions.search",
    "pluggy.statements.list",
];

fn short_action(action: &str) -> Option<&'static str> {
    let trimmed = action.trim();
    let short = trimmed.strip_prefix("pluggy.").unwrap_or(trimmed);
    match short {
        "accounts.list" => Some("accounts.list"),
        "balances.get" => Some("balances.get"),
        "transactions.list" => Some("transactions.list"),
        "transactions.search" => Some("transactions.search"),
        "statements.list" => Some("statements.list"),
        _ => None,
    }
}

fn account_id_param(params: &Value) -> Result<String, String> {
    for key in ["account_id", "resource_id", "accountId"] {
        if let Some(value) = params
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            if value.len() > 128 {
                return Err(rest_client::invalid(format!(
                    "{key} must be at most 128 characters"
                )));
            }
            return Ok(value.to_string());
        }
    }
    Err(rest_client::invalid(
        "account_id or resource_id is required".to_string(),
    ))
}

fn context_for(account_id: &str) -> PluggyMappingContext {
    PluggyMappingContext {
        branch_id: "adapter".to_string(),
        connection_id: "adapter".to_string(),
        environment: "sandbox".to_string(),
        account_id: account_id.trim().to_string(),
    }
}

fn mapped_summary(transaction: &crate::banking_pluggy::MappedPluggyTransaction) -> Value {
    json!({
        "id": transaction.transaction.external_id,
        "status": transaction.transaction.status.as_str(),
        "amount_minor": transaction.transaction.amount_minor,
        "currency": transaction.transaction.currency,
        "booking_date": transaction.transaction.booking_date,
        "value_date": transaction.transaction.value_date,
        "booking_time": transaction.booking_time,
        "bank_reference": transaction.bank_reference,
        "source_reference": transaction.transaction.source_reference,
        "reversal_of": transaction.transaction.reversal_of,
        "description_masked": transaction.transaction.description_masked,
        "fee_minor": transaction.fee_minor,
        "pix_receipt_id": transaction.pix_receipt_id,
        "revision": transaction.transaction.revision,
    })
}

fn map_rows(
    rows: &[Value],
    fallback_account_id: &str,
) -> Result<Vec<Value>, String> {
    let mut mapped_rows = Vec::new();
    for raw in rows {
        let account_id = raw
            .get("accountId")
            .or_else(|| raw.get("account_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .unwrap_or(fallback_account_id);
        let mapped = map_transaction(raw, &context_for(account_id))
            .map_err(|error| rest_client::invalid(format!("transaction {}", error.code())))?;
        mapped_rows.push(mapped_summary(&mapped));
    }
    Ok(mapped_rows)
}

pub struct PluggyAdapter;

impl ProviderAdapter for PluggyAdapter {
    fn provider(&self) -> &'static str {
        PLUGGY_PROVIDER
    }

    fn implemented_actions(&self) -> &'static [&'static str] {
        PLUGGY_IMPLEMENTED_ACTIONS
    }

    /// Bank-feed actions are control-plane reads only. Returning an empty chat
    /// catalog prevents account data or feed credentials from being offered to
    /// Chat/LLM execution.
    fn safe_action_catalog(&self) -> Vec<super::LlmSafeAction> {
        Vec::new()
    }

    fn invoke<'a>(
        &'a self,
        action_key: &'a str,
        credentials: &'a Value,
        params: &'a Value,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<ActionOutcome, String>> + Send + 'a>,
    > {
        Box::pin(async move {
            let Some(action) = short_action(action_key) else {
                return Err(ERR_ACTION_NOT_AVAILABLE.to_string());
            };
            if !params.is_object() {
                return Err(rest_client::invalid(
                    "params must be a JSON object".to_string(),
                ));
            }
            let creds = PluggyCreds::parse(credentials)?;
            let client = PluggyClient::new(creds);
            let limit = rest_client::bounded_limit(params, "limit", 25, 100)?;
            match action {
                "accounts.list" => {
                    let item_id = rest_client::optional_text(params, "item_id", 128)?;
                    let raw = client.list_accounts(item_id.as_deref()).await?;
                    let accounts = discover_accounts(&raw, None, None);
                    let truncated = accounts.len() > limit;
                    let visible: Vec<_> = accounts.into_iter().take(limit).collect();
                    Ok(ActionOutcome {
                        summary: format!(
                            "Listed {} eligible business account(s).",
                            visible.len()
                        ),
                        data: json!({ "accounts": visible }),
                        truncated,
                    })
                }
                "balances.get" => {
                    let account_id = account_id_param(params)?;
                    let raw = client.get_balance(&account_id).await?;
                    let context = context_for(&account_id);
                    let balance = map_balance(&raw, &context).ok_or_else(|| {
                        rest_client::invalid(
                            "only BRL business accounts are supported".to_string(),
                        )
                    })?;
                    Ok(ActionOutcome {
                        summary: "Read a read-only BRL balance snapshot.".to_string(),
                        data: json!({
                            "account_id": account_id,
                            "currency": balance.currency,
                            "available_minor": balance.available_minor,
                            "booked_minor": balance.booked_minor,
                            "as_of": balance.as_of,
                        }),
                        truncated: false,
                    })
                }
                "transactions.list" => {
                    let account_id = account_id_param(params)?;
                    let cursor = rest_client::optional_text(params, "cursor", 512)?;
                    let raw = client
                        .list_transactions(&account_id, cursor.as_deref(), limit)
                        .await?;
                    let parsed = parse_transaction_page(&raw)?;
                    let rows = map_rows(&parsed.rows, &account_id)?;
                    let truncated = rows.len() >= limit;
                    Ok(ActionOutcome {
                        summary: format!(
                            "Fetched {} normalized BRL transaction row(s).",
                            rows.len()
                        ),
                        data: json!({
                            "account_id": account_id,
                            "transactions": rows,
                            "next_cursor": parsed.next_cursor,
                            "complete": parsed.complete,
                        }),
                        truncated,
                    })
                }
                "transactions.search" => {
                    let account_id = account_id_param(params)?;
                    let query = rest_client::required_text(params, "query", 120)?;
                    let needle = query.to_lowercase();
                    let raw = client.list_transactions(&account_id, None, limit).await?;
                    let parsed = parse_transaction_page(&raw)?;
                    let rows = map_rows(&parsed.rows, &account_id)?;
                    let matches: Vec<Value> = rows
                        .into_iter()
                        .filter(|row| row.to_string().to_lowercase().contains(&needle))
                        .take(limit)
                        .collect();
                    Ok(ActionOutcome {
                        summary: format!("Found {} matching transaction(s).", matches.len()),
                        data: json!({ "account_id": account_id, "transactions": matches }),
                        truncated: false,
                    })
                }
                "statements.list" => {
                    let account_id = account_id_param(params)?;
                    let raw = client.list_transactions(&account_id, None, limit).await?;
                    let parsed = parse_transaction_page(&raw)?;
                    let mapped_rows = map_rows(&parsed.rows, &account_id)?;
                    let posted_credits: i64 = mapped_rows
                        .iter()
                        .filter(|row| {
                            row.get("status").and_then(Value::as_str) == Some("posted")
                                && row
                                    .get("amount_minor")
                                    .and_then(Value::as_i64)
                                    .unwrap_or(0)
                                    > 0
                        })
                        .filter_map(|row| row.get("amount_minor").and_then(Value::as_i64))
                        .sum();
                    let posted_debits: i64 = mapped_rows
                        .iter()
                        .filter(|row| {
                            row.get("status").and_then(Value::as_str) == Some("posted")
                                && row
                                    .get("amount_minor")
                                    .and_then(Value::as_i64)
                                    .unwrap_or(0)
                                    < 0
                        })
                        .filter_map(|row| row.get("amount_minor").and_then(Value::as_i64))
                        .sum();
                    let truncated = mapped_rows.len() >= limit;
                    Ok(ActionOutcome {
                        summary: format!(
                            "Read a read-only BRL statement summary with {} row(s).",
                            mapped_rows.len()
                        ),
                        data: json!({
                            "account_id": account_id,
                            "currency": "BRL",
                            "transaction_count": mapped_rows.len(),
                            "posted_credits_minor": posted_credits,
                            "posted_debits_minor": posted_debits,
                            "transactions": mapped_rows,
                            "next_cursor": parsed.next_cursor,
                            "complete": parsed.complete,
                        }),
                        truncated,
                    })
                }
                _ => Err(ERR_ACTION_NOT_AVAILABLE.to_string()),
            }
        })
    }
}
