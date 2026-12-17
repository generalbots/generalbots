//! Plaid Transactions Sync pagination and atomic commit (#4391).
//!
//! The cursor is Item scoped; every page row is filtered through the selected
//! account grants. A mutation during pagination discards the partial pages and
//! restarts from the original cursor before anything is written, so recovery
//! produces the same ledger and checkpoint as a clean run.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::feed_core::{FeedError, FeedLedger, ImportSummary, StagedImport};
use crate::feed_model::{FeedStatus, FeedTransaction};
use crate::plaid::{
    classify_plaid_error, page_error_code, page_has_more, page_item_id, page_next_cursor,
    removed_transaction_for_context, transaction_for_context, PlaidContextAccount, PlaidError,
    PlaidSyncState, PROVIDER_SLUG,
};

const MAX_SYNC_PAGES: usize = 1000;

fn validate_page_item(state: &mut PlaidSyncState, page: &Value) -> Result<(), PlaidError> {
    if let Some(item_id) = page_item_id(page) {
        state.bind_item(&item_id)?;
    }
    if state.item_id.is_none() {
        return Err(PlaidError::InvalidItemScope);
    }
    Ok(())
}

fn page_failure(page: &Value) -> Option<PlaidError> {
    page_error_code(page).map(|code| classify_plaid_error(400, &code))
}

/// Drain every page of one Transactions Sync snapshot, restarting from the
/// original cursor when Plaid reports a mutation between pages. No ledger write
/// happens while draining.
pub fn drain_plaid_sync_pages<F>(
    state: &mut PlaidSyncState,
    original_cursor: Option<&str>,
    max_restarts: usize,
    mut fetch: F,
) -> Result<Vec<Value>, PlaidError>
where
    F: FnMut(Option<&str>) -> Result<Value, PlaidError>,
{
    let mut restarts_left = max_restarts;
    loop {
        let mut pages: Vec<Value> = Vec::new();
        let mut cursor = original_cursor.map(str::to_string);
        let mut previous_cursor: Option<String> = None;
        let mut restart = false;
        loop {
            if pages.len() >= MAX_SYNC_PAGES {
                return Err(PlaidError::IncompletePages);
            }
            let page = match fetch(cursor.as_deref()) {
                Ok(page) => page,
                Err(PlaidError::MutationDuringPagination) if restarts_left > 0 => {
                    restarts_left -= 1;
                    restart = true;
                    break;
                }
                Err(error) => return Err(error),
            };
            if let Some(error) = page_failure(&page) {
                if matches!(error, PlaidError::MutationDuringPagination) && restarts_left > 0 {
                    restarts_left -= 1;
                    restart = true;
                    break;
                }
                return Err(error);
            }
            validate_page_item(state, &page)?;
            let next_cursor = page_next_cursor(&page);
            let has_more = page_has_more(&page);
            if has_more {
                let Some(next) = next_cursor.as_deref() else {
                    return Err(PlaidError::IncompletePages);
                };
                if next.trim().is_empty() || previous_cursor.as_deref() == Some(next) {
                    return Err(PlaidError::IncompletePages);
                }
                previous_cursor = Some(next.to_string());
            }
            pages.push(page);
            if !has_more {
                return Ok(pages);
            }
            cursor = next_cursor;
        }
        if restart {
            continue;
        }
    }
}

/// Run a Plaid Transactions Sync with mutation recovery and commit all pages
/// atomically. The checkpoint cursor advances only after a verified, durable
/// commit with active consent.
pub fn sync_plaid_transactions<F>(
    ledger: &mut FeedLedger,
    state: &mut PlaidSyncState,
    contexts: &[PlaidContextAccount],
    original_cursor: Option<&str>,
    run_id: &str,
    max_restarts: usize,
    consent_active: bool,
    fetch: F,
) -> Result<ImportSummary, PlaidError>
where
    F: FnMut(Option<&str>) -> Result<Value, PlaidError>,
{
    let mut working_state = state.clone();
    let pages = drain_plaid_sync_pages(&mut working_state, original_cursor, max_restarts, fetch)?;
    let summary = apply_plaid_sync_pages(
        ledger,
        &mut working_state,
        contexts,
        &pages,
        run_id,
        consent_active,
    )?;
    *state = working_state;
    Ok(summary)
}

fn row_key(transaction: &FeedTransaction) -> (String, String) {
    (
        transaction.source_account_id.trim().to_string(),
        transaction
            .external_id
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_string(),
    )
}

/// Stage every page into the shared importer without committing. The caller
/// persists the returned staged import atomically through `feed_core` so a
/// database-backed refresh and the pure harness share identical row mapping,
/// grant enforcement, pending/posted supersession and cursor validation.
pub fn stage_plaid_sync_pages(
    ledger: &FeedLedger,
    state: &PlaidSyncState,
    contexts: &[PlaidContextAccount],
    pages: &[Value],
    run_id: &str,
) -> Result<(StagedImport, PlaidSyncState), PlaidError> {
    if pages.is_empty() {
        return Err(PlaidError::IncompletePages);
    }
    let mut working_state = state.clone();
    for page in pages {
        if let Some(error) = page_failure(page) {
            return Err(error);
        }
        validate_page_item(&mut working_state, page)?;
    }
    let Some(last_page) = pages.last() else {
        return Err(PlaidError::IncompletePages);
    };
    if page_has_more(last_page) {
        return Err(PlaidError::IncompletePages);
    }

    let mut known_rows: BTreeMap<(String, String), FeedTransaction> = BTreeMap::new();
    for stored in &ledger.transactions {
        if stored.key.provider_slug == PROVIDER_SLUG {
            known_rows.insert(row_key(&stored.transaction), stored.transaction.clone());
        }
    }

    let mut staged = StagedImport::begin(
        run_id,
        &ledger.checkpoint.connection_id,
        ledger.checkpoint.cursor.clone(),
    );
    let page_count = pages.len();
    for (index, page) in pages.iter().enumerate() {
        let mut rows: Vec<FeedTransaction> = Vec::new();
        let added = page
            .get("added")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let modified = page
            .get("modified")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for raw in added.iter().chain(modified.iter()) {
            let Some(account_id) = raw
                .get("account_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            let Some(context) = contexts
                .iter()
                .find(|context| context.account.provider_account_id == account_id)
            else {
                // Account-level grants: events for accounts that were not
                // selected are excluded from every future refresh.
                continue;
            };
            if raw
                .get("pending_transaction_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .map(|value| !value.is_empty())
                .unwrap_or(false)
            {
                working_state.remember_pending_link(raw);
            }
            if let Some(transaction) = transaction_for_context(&working_state, context, raw)? {
                known_rows.insert(row_key(&transaction), transaction.clone());
                rows.push(transaction);
            }
        }
        let removed = page
            .get("removed")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for raw in removed.iter() {
            let Some(account_id) = raw
                .get("account_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
            else {
                continue;
            };
            let Some(context) = contexts
                .iter()
                .find(|context| context.account.provider_account_id == account_id)
            else {
                continue;
            };
            let transaction_id = raw
                .get("transaction_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or("");
            let canonical = working_state
                .canonical_ids
                .get(transaction_id)
                .map(String::as_str)
                .unwrap_or(transaction_id);
            let previous = known_rows.get(&(account_id.to_string(), canonical.to_string()));
            if let Some(removed_row) =
                removed_transaction_for_context(&working_state, context, raw, previous)
            {
                rows.push(removed_row);
            }
        }
        let next_cursor = page_next_cursor(page);
        if index + 1 == page_count {
            staged.stage_final_page(next_cursor, rows);
        } else {
            staged.stage_page(next_cursor, rows);
        }
    }

    Ok((staged, working_state))
}

/// Stage all pages and commit them once. Nothing is written when a page is
/// incomplete, consent is inactive, a mutation error is present, or a row
/// cannot be normalized.
pub fn apply_plaid_sync_pages(
    ledger: &mut FeedLedger,
    state: &mut PlaidSyncState,
    contexts: &[PlaidContextAccount],
    pages: &[Value],
    run_id: &str,
    consent_active: bool,
) -> Result<ImportSummary, PlaidError> {
    let (staged, working_state) =
        stage_plaid_sync_pages(ledger, state, contexts, pages, run_id)?;
    let summary = staged.commit(ledger, consent_active).map_err(|error| match error {
        FeedError::ConsentRevoked => PlaidError::ConsentRevoked,
        FeedError::ConnectionMismatch | FeedError::InvalidPage(_) => PlaidError::InvalidItemScope,
        FeedError::NoPagesStaged | FeedError::Incomplete => PlaidError::IncompletePages,
    })?;
    if !summary.committed {
        return Err(PlaidError::IncompleteRun(
            "commit did not complete".to_string(),
        ));
    }
    *state = working_state;
    Ok(summary)
}

/// Deterministic run id for one webhook notification so replaying the same
/// notification is idempotent in the shared importer.
pub fn plaid_notification_run_id(item_id: &str, notification_id: &str) -> String {
    format!(
        "plaid:{}:notification:{}",
        item_id.trim(),
        notification_id.trim()
    )
}

/// Mark a notification as processed; returns false when it was already seen.
pub fn claim_plaid_notification(state: &mut PlaidSyncState, notification_id: &str) -> bool {
    let trimmed = notification_id.trim();
    if trimmed.is_empty() {
        return false;
    }
    state.processed_notifications.insert(trimmed.to_string())
}

/// Map feed status to the connection-detail sync state label.
pub fn feed_status_label(status: FeedStatus) -> &'static str {
    match status {
        FeedStatus::Pending => "pending",
        FeedStatus::Posted => "posted",
        FeedStatus::Removed => "removed",
        FeedStatus::Reversed => "reversed",
    }
}
