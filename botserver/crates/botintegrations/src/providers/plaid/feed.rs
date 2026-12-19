//! Shared read-only `BankFeedProvider` implementation for Plaid (#4391).
//!
//! This adapter registers Plaid in the in-process feed-provider registry so
//! generic refresh paths can list accounts, balances and transaction pages.
//! The item-scoped `Transactions Sync` path lives in the Plaid sync handler;
//! both paths enforce the credential's allowed account grants and only read.

use botbanking::feed_provider::{
    AccountBalances, BankFeedProvider, ProviderAccount, ProviderCapabilities, ProviderContext,
    ProviderFetchError, ProviderFuture, TransactionPage, TransactionQuery,
};
use botbanking::feed_provider::parse_exact_minor_units;
use serde_json::Value;

use crate::providers::plaid::{
    normalize_account, normalize_transaction, PlaidCredentials, PlaidImportContext, PROVIDER_SLUG,
};

fn parse_credentials(context: &ProviderContext) -> Result<PlaidCredentials, ProviderFetchError> {
    let envelope = context
        .credential_envelope
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(ProviderFetchError::Unauthorized)?;
    let value: Value = serde_json::from_str(envelope)
        .map_err(|_| ProviderFetchError::InvalidResponse("invalid Plaid credential envelope".to_string()))?;
    PlaidCredentials::parse(&value).map_err(ProviderFetchError::InvalidResponse)
}

fn map_fetch_error(detail: String) -> ProviderFetchError {
    match detail.as_str() {
        "provider_unauthorized" | "plaid_reauthorization_required" => ProviderFetchError::Unauthorized,
        "account_not_granted" => ProviderFetchError::NotFound,
        "provider_rate_limited" => ProviderFetchError::RateLimited {
            retry_after_seconds: None,
        },
        "institution_down" | "plaid_institution_unavailable" | "provider_unavailable"
        | "plaid_product_unavailable" => ProviderFetchError::Transient(detail.clone()),
        other if other.starts_with("invalid_request") => {
            ProviderFetchError::InvalidResponse(detail.clone())
        }
        other => ProviderFetchError::Transient(other.to_string()),
    }
}

pub struct PlaidFeedAdapter;

impl BankFeedProvider for PlaidFeedAdapter {
    fn provider_id(&self) -> &str {
        PROVIDER_SLUG
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supports_incremental_cursor: true,
            supports_date_windows: false,
            supports_change_notifications: true,
            requires_webhook_signature: true,
        }
    }

    fn list_accounts<'a>(
        &'a self,
        context: &'a ProviderContext,
    ) -> ProviderFuture<'a, Vec<ProviderAccount>> {
        Box::pin(async move {
            let credentials = parse_credentials(context)?;
            let (rows, _) = super::client::fetch_accounts(&credentials, false)
                .await
                .map_err(map_fetch_error)?;
            let mut accounts = Vec::new();
            for row in rows {
                let Ok(normalized) = normalize_account(&row, &credentials.country.clone().unwrap_or_default(), true) else {
                    continue;
                };
                accounts.push(ProviderAccount {
                    external_account_id: normalized.provider_account_id,
                    masked_label: normalized.masked_account,
                    currency: normalized.currency,
                    account_type: normalized.account_type,
                    institution_id: normalized.institution_id,
                    branch_code: None,
                });
            }
            Ok(accounts)
        })
    }

    fn fetch_balances<'a>(
        &'a self,
        context: &'a ProviderContext,
        account_id: &'a str,
    ) -> ProviderFuture<'a, AccountBalances> {
        Box::pin(async move {
            let credentials = parse_credentials(context)?;
            let (rows, _) = super::client::fetch_accounts(&credentials, true)
                .await
                .map_err(map_fetch_error)?;
            let row = rows
                .iter()
                .find(|row| row.get("account_id").and_then(Value::as_str) == Some(account_id))
                .ok_or(ProviderFetchError::NotFound)?;
            let currency = row
                .get("currency")
                .and_then(Value::as_str)
                .unwrap_or("USD")
                .to_ascii_uppercase();
            let minor = |key: &str| -> Option<i64> {
                let value = row.get(key)?;
                let text = match value {
                    Value::String(text) => text.clone(),
                    Value::Number(number) => number.to_string(),
                    _ => return None,
                };
                parse_exact_minor_units(&text, 2)
            };
            Ok(AccountBalances {
                currency,
                available_minor: minor("available"),
                booked_minor: minor("current"),
                as_of: None,
            })
        })
    }

    fn fetch_transaction_page<'a>(
        &'a self,
        context: &'a ProviderContext,
        account_id: &'a str,
        query: &'a TransactionQuery,
        page_cursor: Option<&'a str>,
    ) -> ProviderFuture<'a, TransactionPage> {
        Box::pin(async move {
            let credentials = parse_credentials(context)?;
            if !credentials.allowed_accounts.iter().any(|allowed| allowed == account_id) {
                return Err(ProviderFetchError::NotFound);
            }
            let cursor = page_cursor.or(match query {
                TransactionQuery::Incremental { cursor } => Some(cursor.as_str()),
                TransactionQuery::Window(_) => None,
            });
            let page = crate::providers::plaid::fetch_transactions_page(&credentials, cursor)
                .await
                .map_err(map_fetch_error)?;
            if let Some(code) = page.get("error_code").and_then(Value::as_str) {
                return Err(map_fetch_error(code.to_ascii_uppercase()));
            }
            let import_context = PlaidImportContext {
                branch_id: context.branch_id.clone(),
                connection_id: context.connection_id.clone(),
                environment: context.environment.clone(),
                account_id: account_id.to_string(),
                currency: String::new(),
                country: credentials.country.clone().unwrap_or_default(),
            };
            let mut rows = Vec::new();
            for key in ["added", "modified"] {
                if let Some(items) = page.get(key).and_then(Value::as_array) {
                    for raw in items {
                        if raw.get("account_id").and_then(Value::as_str) != Some(account_id) {
                            continue;
                        }
                        // Use the transaction's own currency, keeping USD and
                        // CAD accounts separate even under one Item.
                        let mut item_context = import_context.clone();
                        if let Some(currency) = raw
                            .get("iso_currency_code")
                            .and_then(Value::as_str)
                            .filter(|value| !value.trim().is_empty())
                        {
                            item_context.currency = currency.to_string();
                        }
                        if let Ok(transaction) = normalize_transaction(&item_context, raw) {
                            rows.push(transaction);
                        }
                    }
                }
            }
            let has_more = page.get("has_more").and_then(Value::as_bool).unwrap_or(false);
            let next_cursor = page
                .get("next_cursor")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            Ok(TransactionPage {
                rows,
                next_cursor,
                complete: !has_more,
            })
        })
    }

    fn fetch_changes<'a>(
        &'a self,
        context: &'a ProviderContext,
        account_id: &'a str,
        query: &'a TransactionQuery,
        page_cursor: Option<&'a str>,
    ) -> ProviderFuture<'a, botbanking::feed_provider::ChangePage> {
        Box::pin(async move {
            let page = self
                .fetch_transaction_page(context, account_id, query, page_cursor)
                .await?;
            Ok(botbanking::feed_provider::ChangePage {
                changes: page.rows,
                next_cursor: page.next_cursor,
                complete: page.complete,
            })
        })
    }
}
