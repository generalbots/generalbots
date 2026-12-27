pub mod platform;
pub mod transaction;
pub mod reconcile;
pub mod reconcile_evidence;
pub mod reconcile_store;
pub mod bank_feed;
pub mod feed_core;
pub mod feed_model;
pub mod feed_provider;
pub mod feed_runtime;
pub mod plaid;
mod plaid_eligibility;
mod plaid_import;
mod plaid_state;
pub mod plaid_sync;
mod feed_schema;
pub mod truelayer;
pub mod truelayer_eligibility;
pub mod truelayer_import;
#[cfg(test)]
mod truelayer_tests;
#[cfg(test)]
mod truelayer_window_tests;
pub mod billing;
pub mod dashboard;
pub mod cashflow;
pub mod db;
pub mod storage;
pub mod handlers;
pub mod platform_sync;
pub mod records;
pub mod accounts_pix;
pub mod routes;
pub mod sample;
pub(crate) mod branch_scope;
pub mod intent;

pub use intent::{
    BankTransactionImport, BankTransactionRow, BankingRequest, BankingRequestKind,
    DeliveryMarginsSummary, DeliveryTransactionImport, DeliveryTransactionRow, PlatformRevenue,
    ReconciliationRuleRequest, ReconciliationSummary, RevenueByPlatformReport,
    UnmatchedDeliveriesQuery, UnmatchedFilter,
};

pub use routes::configure;
pub use platform::{DeliveryPlatform, PlatformConnector, ConnectorKind, ConnectorError};
pub use transaction::{BankTransaction, TransactionKind, TransactionSide, ReconcileStatus};
pub use reconcile::{
    Reconciliation, ReconciliationMatch, MatchConfidence, ReconcileError,
    match_transactions, window_duration,
};
pub use billing::{BillingEntry, BillingKind, BillingPeriod};
pub use dashboard::{BillingDashboard, DashboardSummary, DashboardKpi};
