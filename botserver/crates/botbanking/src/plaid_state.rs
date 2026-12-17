//! Plaid Item-scoped sync state, pending/posted aliases and error classification (#4391).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::feed_core::{FeedStatus, FeedTransaction};
use crate::plaid::{
    environment_base_url, is_pending_transaction, normalize_transaction, PlaidError,
    PlaidImportContext,
};
use crate::plaid_import::NormalizedAccount;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaidSyncState {
    pub item_id: Option<String>,
    pub canonical_ids: BTreeMap<String, String>,
    pub processed_notifications: BTreeSet<String>,
}

impl Default for PlaidSyncState {
    fn default() -> Self {
        Self {
            item_id: None,
            canonical_ids: BTreeMap::new(),
            processed_notifications: BTreeSet::new(),
        }
    }
}

impl PlaidSyncState {
    pub fn bind_item(&mut self, item_id: &str) -> Result<(), PlaidError> {
        let trimmed = item_id.trim();
        if trimmed.is_empty() {
            return Err(PlaidError::InvalidItemScope);
        }
        match self.item_id.as_deref() {
            Some(existing) if existing != trimmed => Err(PlaidError::InvalidItemScope),
            _ => {
                self.item_id = Some(trimmed.to_string());
                Ok(())
            }
        }
    }

    pub fn canonical_external_id(&self, raw: &Value) -> Option<String> {
        let transaction_id = raw
            .get("transaction_id")
            .or_else(|| raw.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())?;
        if !is_pending_transaction(raw) {
            if let Some(pending) = raw
                .get("pending_transaction_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            {
                return Some(pending.to_string());
            }
        }
        if let Some(canonical) = self.canonical_ids.get(transaction_id) {
            return Some(canonical.clone());
        }
        Some(transaction_id.to_string())
    }

    pub fn remember_pending_link(&mut self, raw: &Value) {
        let Some(transaction_id) = raw
            .get("transaction_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            return;
        };
        if let Some(pending) = raw
            .get("pending_transaction_id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            self.canonical_ids
                .insert(transaction_id.to_string(), pending.to_string());
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaidContextAccount {
    pub account: NormalizedAccount,
    pub import: PlaidImportContext,
}

/// Build the per-account import contexts and enforce selected-account grants.
/// Unsupported or ungranted accounts stay out of every future refresh.
pub fn build_plaid_contexts(
    accounts: &[NormalizedAccount],
    granted_account_ids: &[String],
    branch_id: &str,
    connection_id: &str,
    environment: &str,
) -> Result<Vec<PlaidContextAccount>, PlaidError> {
    let granted: BTreeSet<&str> = granted_account_ids
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .collect();
    if granted.is_empty() {
        return Err(PlaidError::AccountNotGranted);
    }
    let mut contexts = Vec::new();
    for account in accounts {
        if !granted.contains(account.provider_account_id.as_str()) {
            continue;
        }
        contexts.push(PlaidContextAccount {
            import: PlaidImportContext {
                branch_id: branch_id.to_string(),
                connection_id: connection_id.to_string(),
                environment: environment.to_string(),
                account_id: account.provider_account_id.clone(),
                currency: account.currency.clone(),
                country: account.country.clone(),
            },
            account: account.clone(),
        });
    }
    if contexts.is_empty() {
        return Err(PlaidError::AccountNotGranted);
    }
    Ok(contexts)
}

/// Classify a Plaid API error into a stable, actionable code and failure
/// state. Never echo provider details into user-facing text or logs.
pub fn classify_plaid_error(http_status: u16, error_code: &str) -> PlaidError {
    let code = error_code.trim().to_ascii_uppercase();
    match code.as_str() {
        "ITEM_LOGIN_REQUIRED" | "PENDING_EXPIRATION" | "INVALID_CREDENTIALS" => {
            PlaidError::ItemLoginRequired
        }
        "INSTITUTION_DOWN" | "INSTITUTION_NOT_RESPONDING" | "INSTITUTION_NOT_AVAILABLE" => {
            PlaidError::InstitutionDown
        }
        "TRANSACTIONS_SYNC_MUTATION_DURING_PAGINATION" => PlaidError::MutationDuringPagination,
        "PRODUCTS_NOT_SUPPORTED"
        | "PRODUCT_NOT_READY"
        | "PRODUCT_NOT_ENABLED"
        | "NO_ACCOUNTS" => PlaidError::ProductUnavailable,
        "RATE_LIMIT_EXCEEDED" | "TRANSACTIONS_LIMIT_EXCEEDED" => PlaidError::RateLimited,
        "INVALID_ACCESS_TOKEN" | "ITEM_NOT_FOUND" => PlaidError::ItemLoginRequired,
        "ACCESS_NOT_GRANTED" => PlaidError::AccountNotGranted,
        _ if http_status == 429 => PlaidError::RateLimited,
        _ if http_status >= 500 => PlaidError::InstitutionDown,
        other => PlaidError::InvalidEnvironment(format!("provider error {other}")),
    }
}

pub fn classify_plaid_error_value(http_status: u16, body: &Value) -> PlaidError {
    let code = body
        .get("error_code")
        .and_then(Value::as_str)
        .unwrap_or("UNKNOWN");
    classify_plaid_error(http_status, code)
}

pub fn ensure_item_scope(state: &mut PlaidSyncState, page_item_id: &str) -> Result<(), PlaidError> {
    state.bind_item(page_item_id)?;
    Ok(())
}

pub fn page_item_id(raw: &Value) -> Option<String> {
    raw.get("item")
        .and_then(|item| item.get("item_id"))
        .or_else(|| raw.get("item_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub fn page_has_more(raw: &Value) -> bool {
    raw.get("has_more").and_then(Value::as_bool).unwrap_or(false)
}

pub fn page_next_cursor(raw: &Value) -> Option<String> {
    raw.get("next_cursor")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub fn page_error_code(raw: &Value) -> Option<String> {
    raw.get("error_code")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

/// Convert one already-validated Plaid transaction to a feed row with the
/// canonical external id, enforcing account grants and currency separation.
pub fn transaction_for_context(
    state: &PlaidSyncState,
    context: &PlaidContextAccount,
    raw: &Value,
) -> Result<Option<FeedTransaction>, PlaidError> {
    let account_id = raw
        .get("account_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if account_id != context.account.provider_account_id {
        return Err(PlaidError::AccountNotGranted);
    }
    let mut transaction = normalize_transaction(&context.import, raw)?;
    transaction.external_id = state.canonical_external_id(raw);
    Ok(Some(transaction))
}

/// Convert one Plaid removed event. Removed rows do not carry amounts, so the
/// prior ledger row supplies the preserved evidence; an unknown removal has
/// no financial event to apply and is ignored.
pub fn removed_transaction_for_context(
    state: &PlaidSyncState,
    context: &PlaidContextAccount,
    raw: &Value,
    previous: Option<&FeedTransaction>,
) -> Option<FeedTransaction> {
    let account_id = raw.get("account_id").and_then(Value::as_str).map(str::trim)?;
    if account_id != context.account.provider_account_id {
        return None;
    }
    let transaction_id = raw
        .get("transaction_id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    let canonical = state
        .canonical_ids
        .get(transaction_id)
        .map(String::as_str)
        .unwrap_or(transaction_id);
    let previous = previous?;
    if previous.external_id.as_deref().map(str::trim) != Some(canonical) {
        return None;
    }
    let mut removed = previous.clone();
    removed.status = FeedStatus::Removed;
    removed.revision = removed.revision.saturating_add(1);
    removed.source_account_id = account_id.to_string();
    removed.external_id = Some(canonical.to_string());
    Some(removed)
}

pub fn decode_environment_base_url(environment: &str) -> Result<&'static str, PlaidError> {
    environment_base_url(environment)
}
