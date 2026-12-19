//! Plaid Transactions Sync page processing through the shared importer (#4391).
//!
//! The cursor remains at the provider Item scope while account-level grants
//! are enforced on every row. A mutation during pagination restarts from the
//! original cursor and commits only after all pages are complete and durable.

use serde_json::Value;

use botbanking::plaid_sync::{
    apply_plaid_sync_pages, drain_plaid_sync_pages, plaid_notification_run_id,
    sync_plaid_transactions,
};

use crate::providers::plaid::{
    build_plaid_contexts, NormalizedAccount, PlaidContextAccount, PlaidError, PlaidSyncState,
};

pub const PLAID_SYNC_ENDPOINT: &str = "/transactions/sync";
pub const PLAID_SYNC_MUTATION_ERROR: &str = "transactions_sync_mutation_during_pagination";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaidSyncPageSummary {
    pub pages: usize,
    pub pages_staged: bool,
    pub item_scoped_cursor: bool,
}

impl PlaidSyncPageSummary {
    pub fn complete(&self) -> bool {
        self.pages > 0 && self.pages_staged
    }
}

/// Apply already-fetched `/transactions/sync` pages atomically. If Plaid
/// reported `TRANSACTIONS_SYNC_MUTATION_DURING_PAGINATION`, the pages are
/// rejected so the caller can restart from the original cursor without
/// duplicating writes.
pub fn apply_plaid_pages_with_restart(
    ledger: &mut botbanking::feed_core::FeedLedger,
    state: &mut PlaidSyncState,
    contexts: &[PlaidContextAccount],
    pages: &[Value],
    run_id: &str,
    consent_active: bool,
) -> Result<botbanking::feed_core::ImportSummary, PlaidError> {
    apply_plaid_sync_pages(ledger, state, contexts, pages, run_id, consent_active)
}

/// Build per-account contexts from normalized accounts and the selected grants.
pub fn plaid_sync_contexts(
    accounts: &[NormalizedAccount],
    granted_accounts: &[String],
    branch_id: &str,
    connection_id: &str,
    environment: &str,
) -> Result<Vec<PlaidContextAccount>, PlaidError> {
    build_plaid_contexts(
        accounts,
        granted_accounts,
        branch_id,
        connection_id,
        environment,
    )
}

/// Drain a complete snapshot, restarting from the original cursor on
/// `TRANSACTIONS_SYNC_MUTATION_DURING_PAGINATION`, then apply it atomically.
pub fn run_plaid_sync<F>(
    ledger: &mut botbanking::feed_core::FeedLedger,
    state: &mut PlaidSyncState,
    contexts: &[PlaidContextAccount],
    original_cursor: Option<&str>,
    run_id: &str,
    max_restarts: usize,
    consent_active: bool,
    fetch: F,
) -> Result<botbanking::feed_core::ImportSummary, PlaidError>
where
    F: FnMut(Option<&str>) -> Result<Value, PlaidError>,
{
    sync_plaid_transactions(
        ledger,
        state,
        contexts,
        original_cursor,
        run_id,
        max_restarts,
        consent_active,
        fetch,
    )
}

/// Drain pages only; used by the connection refresh job before staging.
pub fn drain_pages<F>(
    state: &mut PlaidSyncState,
    original_cursor: Option<&str>,
    max_restarts: usize,
    fetch: F,
) -> Result<Vec<Value>, PlaidError>
where
    F: FnMut(Option<&str>) -> Result<Value, PlaidError>,
{
    drain_plaid_sync_pages(state, original_cursor, max_restarts, fetch)
}

/// Stable run id for a replayed Plaid notification.
pub fn notification_run_id(item_id: &str, notification_id: &str) -> String {
    plaid_notification_run_id(item_id, notification_id)
}
