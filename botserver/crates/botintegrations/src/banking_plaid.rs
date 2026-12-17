//! Plaid connector policy and normalization facade (#4391).
//!
//! Plaid supports selected US and Canadian accounts only when the institution
//! reports the Transactions product and the business account type is supported.
//! The pure rules live in `botbanking::plaid` so the offline botcheck harness
//! can exercise them without network, Vault or database access. This module
//! exposes the same vocabulary used by the Integration catalog, the read-only
//! action adapter and the shared `feed_core` importer.

pub const PLAID_PROVIDER: &str = "plaid";
pub const PLAID_API_ENVIRONMENTS: [&str; 2] = ["sandbox", "production"];
pub const PLAID_SUPPORTED_COUNTRIES: [&str; 2] = ["US", "CA"];
pub const PLAID_SUPPORTED_CURRENCIES: [&str; 2] = ["USD", "CAD"];
pub const PLAID_BUSINESS_ACCOUNT_TYPES: [&str; 2] = ["business_checking", "business_savings"];
pub const PLAID_READ_SCOPES: [&str; 3] = ["accounts.read", "balances.read", "transactions.read"];
pub const PLAID_READ_ONLY_PRODUCTS: [&str; 1] = ["transactions"];
pub const PLAID_TRANSACTIONS_SYNC_PATH: &str = "/transactions/sync";
pub const PLAID_HOSTED_LINK_ORIGIN: &str = "https://hosted.plaid.com/link";

pub const PLAID_LIMIT_UNSUPPORTED_COUNTRY: &str = "unsupported_country";
pub const PLAID_LIMIT_MISSING_TRANSACTIONS_PRODUCT: &str = "missing_transactions_product";
pub const PLAID_LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT: &str = "unsupported_business_account";
pub const PLAID_LIMIT_ACCOUNT_NOT_GRANTED: &str = "account_not_granted";
pub const PLAID_LIMIT_MISSING_PERMISSION: &str = "missing_read_permission";
pub const PLAID_LIMIT_UNSUPPORTED_ACCOUNT_TYPE: &str = "unsupported_account_type";

pub use botbanking::plaid::{
    build_link_token_payload, classify_plaid_error, environment_base_url, evaluate_institution,
    expected_currency, hosted_link_url, market_supported, masked_account, normalize_account,
    normalize_account_type, normalize_country, normalize_currency, normalize_environment,
    normalize_transaction, normalize_transactions, validate_read_only_permissions,
    InstitutionEligibility, NormalizedAccount, PlaidContextAccount, PlaidError,
    PlaidImportContext, PlaidRejectedRow, PlaidSyncState, PROVIDER_SLUG, READ_ONLY_SCOPES,
    SUPPORTED_COUNTRIES, SUPPORTED_CURRENCIES, BUSINESS_ACCOUNT_TYPES,
};
pub use botbanking::plaid_sync::{
    apply_plaid_sync_pages, claim_plaid_notification, drain_plaid_sync_pages,
    plaid_notification_run_id, sync_plaid_transactions,
};
pub use crate::providers::plaid::{
    evaluate_plaid_selection, parse_plaid_notification, plaid_notification_action,
    PlaidAccountDecision, PlaidNotification, PlaidNotificationAction, PlaidRefreshDecision,
    PlaidRefreshQueue, PlaidSelectionReport, PlaidSelectionRequest, PlaidVerificationClaims,
    PlaidWebhookError, PLAID_IMPLEMENTED_ACTIONS, PLAID_VERIFICATION_HEADER,
};

/// Actionable limitation text used by the connection detail when a Plaid
/// institution, product or account cannot be imported.
pub fn actionable_limitation(reason_code: &str) -> &'static str {
    match reason_code {
        PLAID_LIMIT_UNSUPPORTED_COUNTRY => {
            "Plaid institution is not available in the selected country; only US and CA institutions are supported."
        }
        PLAID_LIMIT_MISSING_TRANSACTIONS_PRODUCT => {
            "The Transactions product is not enabled for this institution; transaction history cannot be imported."
        }
        PLAID_LIMIT_UNSUPPORTED_BUSINESS_ACCOUNT => {
            "This institution does not support business accounts for read-only transaction feeds."
        }
        PLAID_LIMIT_ACCOUNT_NOT_GRANTED => {
            "This account was not selected in the grant and is not connected."
        }
        PLAID_LIMIT_MISSING_PERMISSION => {
            "The grant is missing account or transaction read permission. Reauthorize and allow the read scopes."
        }
        PLAID_LIMIT_UNSUPPORTED_ACCOUNT_TYPE => {
            "This account type is not supported for read-only transaction import."
        }
        _ => "This Plaid account cannot be imported with the current grant.",
    }
}
