//! Pure bank-feed ingestion state machine (#4387, #4388, #4391, #4392,
//! #4393).
//!
//! Provider pages are staged and committed atomically against one immutable
//! source key per authorized account + external transaction id. The module is
//! standard-library only so the offline Rust `botcheck` harness can execute
//! the import, retry, correction and lifecycle scenarios without a database.

use std::collections::BTreeSet;
use std::fmt;

pub use crate::feed_model::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedError {
    ConsentRevoked,
    ConnectionMismatch,
    NoPagesStaged,
    Incomplete,
    InvalidPage(String),
}

impl fmt::Display for FeedError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ConsentRevoked => formatter.write_str("banking consent is no longer active"),
            Self::ConnectionMismatch => formatter.write_str("import belongs to another connection"),
            Self::NoPagesStaged => formatter.write_str("no transaction pages were staged"),
            Self::Incomplete => formatter.write_str("provider pages are incomplete"),
            Self::InvalidPage(reason) => write!(formatter, "invalid provider page: {reason}"),
        }
    }
}

impl std::error::Error for FeedError {}

/// Per-run counts shown on the connection detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportSummary {
    pub run_id: String,
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    pub failed: usize,
    pub committed_cursor: Option<String>,
    pub committed: bool,
    pub verified: bool,
    pub correction_reviews: usize,
}

impl ImportSummary {
    /// Only a complete run with zero failed/quarantined rows is verified.
    pub fn is_verified(&self) -> bool {
        self.committed && self.verified && self.failed == 0
    }
}

/// Pages buffered for one provider refresh. Nothing touches the ledger or the
/// checkpoint until [`StagedImport::commit`] succeeds with active consent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedImport {
    pub run_id: String,
    pub connection_id: String,
    base_cursor: Option<String>,
    next_cursor: Option<String>,
    pages_staged: usize,
    complete: bool,
    rows: Vec<FeedTransaction>,
    balances: Vec<FeedBalance>,
}

impl StagedImport {
    pub fn begin(run_id: &str, connection_id: &str, base_cursor: Option<String>) -> Self {
        Self {
            run_id: run_id.to_string(),
            connection_id: connection_id.to_string(),
            base_cursor,
            next_cursor: None,
            pages_staged: 0,
            complete: false,
            rows: Vec::new(),
            balances: Vec::new(),
        }
    }

    /// Stage a provider page. A page with no next cursor closes the snapshot;
    /// calling this for pages 1..N without the final page leaves the run
    /// incomplete so [`Self::commit`] refuses to create partial success.
    pub fn stage_page(&mut self, next_cursor: Option<String>, rows: Vec<FeedTransaction>) {
        self.complete = next_cursor.is_none();
        self.stage_rows(next_cursor, rows);
    }

    /// Stage a page and explicitly mark the provider snapshot complete (used
    /// for single-page imports or a final page that still reports a cursor).
    pub fn stage_final_page(&mut self, next_cursor: Option<String>, rows: Vec<FeedTransaction>) {
        self.complete = true;
        self.stage_rows(next_cursor, rows);
    }

    fn stage_rows(&mut self, next_cursor: Option<String>, rows: Vec<FeedTransaction>) {
        self.rows.extend(rows);
        if next_cursor.is_some() {
            self.next_cursor = next_cursor;
        }
        self.pages_staged += 1;
    }

    /// Stage a balance snapshot committed with the same verified import.
    pub fn stage_balance(&mut self, balance: FeedBalance) {
        self.balances.push(balance);
    }

    pub fn staged_rows(&self) -> usize {
        self.rows.len()
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    /// Commits all staged pages in one step. On consent loss, invalid input,
    /// an interrupted page sequence or any error the original ledger and
    /// checkpoint stay untouched.
    pub fn commit(self, ledger: &mut FeedLedger, consent_active: bool) -> Result<ImportSummary, FeedError> {
        if !consent_active {
            return Err(FeedError::ConsentRevoked);
        }
        if ledger.checkpoint.connection_id != self.connection_id {
            return Err(FeedError::ConnectionMismatch);
        }
        if self.pages_staged == 0 {
            return Err(FeedError::NoPagesStaged);
        }
        if ledger.committed_runs.iter().any(|run| *run == self.run_id) {
            return Ok(ImportSummary {
                run_id: self.run_id.clone(),
                added: 0,
                updated: 0,
                skipped: self.rows.len(),
                failed: 0,
                committed_cursor: ledger.checkpoint.cursor.clone(),
                committed: true,
                verified: ledger.checkpoint.last_success_run.as_deref() == Some(self.run_id.as_str()),
                correction_reviews: 0,
            });
        }
        if !self.complete {
            return Err(FeedError::Incomplete);
        }

        let StagedImport {
            run_id,
            base_cursor,
            next_cursor,
            rows,
            balances,
            ..
        } = self;
        let mut staged = ledger.clone();
        let mut summary = ImportSummary {
            run_id: run_id.clone(),
            added: 0,
            updated: 0,
            skipped: 0,
            failed: 0,
            committed_cursor: None,
            committed: false,
            verified: false,
            correction_reviews: 0,
        };
        let mut seen_in_run: BTreeSet<SourceKey> = BTreeSet::new();

        for transaction in rows {
            if transaction.currency.trim().is_empty() || transaction.booking_date.trim().is_empty() {
                return Err(FeedError::InvalidPage(
                    "currency and booking date are required".to_string(),
                ));
            }
            let normalized = normalize_transaction(transaction);
            let Some(key) = SourceKey::from_transaction(&normalized) else {
                staged.quarantine.push(QuarantinedRow {
                    import_run_id: run_id.clone(),
                    reason: "missing external transaction identifier".to_string(),
                    branch_id: normalized.branch_id.clone(),
                    provider_slug: normalized.provider_slug.clone(),
                    environment: normalized.environment.clone(),
                    source_account_id: normalized.source_account_id.clone(),
                    amount_minor: normalized.amount_minor,
                    currency: normalized.currency.clone(),
                    booking_date: normalized.booking_date.clone(),
                });
                summary.failed += 1;
                continue;
            };
            if !seen_in_run.insert(key.clone()) {
                summary.skipped += 1;
                continue;
            }
            match apply_one(&mut staged, &run_id, key, normalized) {
                ApplyResult::Added => summary.added += 1,
                ApplyResult::Updated { correction } => {
                    summary.updated += 1;
                    if correction {
                        summary.correction_reviews += 1;
                    }
                }
                ApplyResult::Skipped => summary.skipped += 1,
            }
        }

        let next_window = next_cursor.clone();
        let verified = summary.failed == 0;
        if verified {
            staged.checkpoint.cursor = next_cursor
                .or(base_cursor)
                .or(staged.checkpoint.cursor);
            staged.checkpoint.last_success_run = Some(run_id.clone());
            if !balances.is_empty() {
                staged.balances = balances;
            }
            if let Some(window_end) = next_window {
                staged.checkpoint.window_end = Some(window_end);
            }
        }
        staged.committed_runs.push(run_id);
        summary.committed = true;
        summary.verified = verified;
        summary.committed_cursor = staged.checkpoint.cursor.clone();
        *ledger = staged;
        Ok(summary)
    }
}

/// Convenience one-page import built on the same staged commit path.
pub fn import_page(
    ledger: &mut FeedLedger,
    run_id: &str,
    cursor: Option<String>,
    rows: Vec<FeedTransaction>,
    consent_active: bool,
) -> Result<ImportSummary, FeedError> {
    let mut staged = StagedImport::begin(run_id, &ledger.checkpoint.connection_id, None);
    staged.stage_final_page(cursor, rows);
    staged.commit(ledger, consent_active)
}

fn normalize_transaction(mut transaction: FeedTransaction) -> FeedTransaction {
    transaction.branch_id = transaction.branch_id.trim().to_string();
    transaction.provider_slug = transaction.provider_slug.trim().to_ascii_lowercase();
    transaction.environment = normalized_environment(&transaction.environment);
    transaction.connection_id = transaction.connection_id.trim().to_string();
    transaction.source_account_id = transaction.source_account_id.trim().to_string();
    transaction.currency = transaction.currency.trim().to_ascii_uppercase();
    transaction.booking_date = transaction.booking_date.trim().to_string();
    transaction.external_id = transaction
        .external_id
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    transaction
}

enum ApplyResult {
    Added,
    Updated { correction: bool },
    Skipped,
}

fn apply_one(
    ledger: &mut FeedLedger,
    run_id: &str,
    key: SourceKey,
    incoming: FeedTransaction,
) -> ApplyResult {
    let Some(index) = ledger.transactions.iter().position(|stored| stored.key == key) else {
        ledger.transactions.push(StoredFeedTransaction {
            key,
            transaction: incoming,
            first_import_run: run_id.to_string(),
            last_import_run: run_id.to_string(),
            allocation_linked: false,
            correction_review_required: false,
            history: Vec::new(),
        });
        return ApplyResult::Added;
    };

    let existing = &ledger.transactions[index];
    let current = &existing.transaction;
    if current == &incoming {
        // A replay that adds no new transaction evidence must not mutate the
        // stored row. Keep the original import run as part of that evidence.
        return ApplyResult::Skipped;
    }

    // Never regress a posted entry back to pending or apply an older revision.
    if incoming.revision < current.revision {
        ledger.transactions[index].last_import_run = run_id.to_string();
        return ApplyResult::Skipped;
    }
    if current.status == FeedStatus::Posted && incoming.status == FeedStatus::Pending {
        ledger.transactions[index].last_import_run = run_id.to_string();
        return ApplyResult::Skipped;
    }
    if incoming.status.lifecycle_rank() < current.status.lifecycle_rank()
        && incoming.revision == current.revision
    {
        ledger.transactions[index].last_import_run = run_id.to_string();
        return ApplyResult::Skipped;
    }

    let previous_evidence = RevisionEvidence {
        import_run_id: existing.last_import_run.clone(),
        revision: current.revision,
        status: current.status,
        amount_minor: current.amount_minor,
        booking_date: current.booking_date.clone(),
        source_reference: current.source_reference.clone(),
    };
    let confirmed_credit = current.status == FeedStatus::Posted && current.amount_minor > 0;
    let correction = existing.allocation_linked && confirmed_credit;

    let stored = &mut ledger.transactions[index];
    stored.history.push(previous_evidence);
    stored.transaction = incoming;
    stored.last_import_run = run_id.to_string();
    if correction {
        stored.correction_review_required = true;
    }
    ApplyResult::Updated { correction }
}
