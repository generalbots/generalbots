//! Plaid read-only bank-feed provider adapter (#4391).
//!
//! One Plaid provider is registered in the shared catalog with read-only
//! account, balance, transaction and statement actions. Hosted Link
//! authorization exchanges a public token for a durable Item access token that
//! is stored only in ConnectionVault. Transactions use `/transactions/sync`
//! with an Item-scoped cursor while every row is filtered through the selected
//! account grants. Transfer, account funding, payment initiation and
//! credential exposure to Chat are never implemented or advertised.

mod actions;
mod client;
mod eligibility;
mod feed;
mod sync;
mod webhook;
mod webhook_key;

pub use botbanking::plaid::*;
pub use client::{
    classify_client_error, create_link_token, exchange_public_token, fetch_accounts,
    fetch_transactions_page, PlaidCredentials, PlaidExchangeResult,
};
pub use webhook_key::{
    fetch_webhook_verification_key, remove_item, verification_public_key_bytes,
    verify_webhook_signature,
};
pub use eligibility::{
    evaluate_plaid_selection, PlaidAccountDecision, PlaidSelectionRequest, PlaidSelectionReport,
};
pub use sync::{
    apply_plaid_pages_with_restart, drain_pages, notification_run_id, plaid_sync_contexts,
    run_plaid_sync, PlaidSyncPageSummary, PLAID_SYNC_ENDPOINT, PLAID_SYNC_MUTATION_ERROR,
};
pub use botbanking::plaid_sync::stage_plaid_sync_pages;
pub use feed::PlaidFeedAdapter;
pub use webhook::{
    parse_plaid_notification, plaid_notification_action, plaid_verification_key_id,
    verify_plaid_verification,
    PlaidNotification, PlaidNotificationAction, PlaidRefreshDecision, PlaidRefreshQueue,
    PlaidRefreshRequest, PlaidVerificationClaims, PlaidWebhookError, PLAID_ITEM_ERROR,
    PLAID_SYNC_UPDATES_AVAILABLE, PLAID_TRANSACTIONS_REMOVED, PLAID_VERIFICATION_HEADER,
    PLAID_WEBHOOK_ITEM, PLAID_WEBHOOK_TRANSACTIONS,
};

use std::future::Future;
use std::pin::Pin;

use serde_json::Value;

use super::{ActionOutcome, ProviderAdapter};

/// Catalog action keys implemented by this adapter. Every action is a read;
/// no transfer, payment-initiation, funding or credential action exists.
pub const PLAID_IMPLEMENTED_ACTIONS: &[&str] = &[
    "plaid.accounts.list",
    "plaid.balances.get",
    "plaid.transactions.list",
    "plaid.transactions.search",
    "plaid.statements.list",
];

/// Products that must never be requested through a read-only bank-feed Link
/// token or accepted from a grant.
pub const PLAID_FORBIDDEN_PRODUCTS: &[&str] = &[
    "transfer",
    "payment_initiation",
    "account_funding",
    "auth",
    "identity",
    "investments",
    "liabilities",
    "income",
    "assets",
    "signal",
    "cra",
    "processor",
];

/// Error sentinels returned by the Plaid adapter; safe to map to HTTP status.
pub const PLAID_ERR_PROVIDER_UNAVAILABLE: &str = "provider_unavailable";
pub const PLAID_ERR_REAUTH_REQUIRED: &str = "plaid_reauthorization_required";
pub const PLAID_ERR_RATE_LIMITED: &str = "provider_rate_limited";
pub const PLAID_ERR_INSTITUTION_DOWN: &str = "plaid_institution_unavailable";
pub const PLAID_ERR_PRODUCT_UNAVAILABLE: &str = "plaid_product_unavailable";
pub const PLAID_ERR_ACCOUNT_NOT_GRANTED: &str = "account_not_granted";
pub const PLAID_ERR_NOT_CONFIGURED: &str = "plaid_not_configured";
pub const PLAID_ERR_LISTING_CAP: usize = 200;

pub struct PlaidAdapter;

impl ProviderAdapter for PlaidAdapter {
    fn provider(&self) -> &'static str {
        "plaid"
    }

    fn implemented_actions(&self) -> &'static [&'static str] {
        PLAID_IMPLEMENTED_ACTIONS
    }

    /// Bank-feed actions are control-plane reads only. Returning an empty chat
    /// catalog prevents account data or feed credentials from being offered to
    /// Chat/LLM execution.
    fn safe_action_catalog(&self) -> Vec<super::LlmSafeAction> {
        Vec::new()
    }

    fn invoke<'a>(
        &'a self,
        action: &'a str,
        credentials: &'a Value,
        params: &'a Value,
    ) -> Pin<Box<dyn Future<Output = Result<ActionOutcome, String>> + Send + 'a>> {
        Box::pin(async move { actions::invoke(action, credentials, params).await })
    }
}
