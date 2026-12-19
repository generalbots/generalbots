//! Offline Rust botcheck regression for #4387 — bank-feed ingestion state machine.
//!
//! Exercises the standard-library-only ingestion module (interrupted pages,
//! idempotent replay, lifecycle, dedup, quarantine, corrections, exact units,
//! bounded windows, retries, serialized jobs and provider events). Source/UI/
//! migration wiring lives in `issue_4387_banking_import_wiring.rs`.

use std::fs;
use std::path::PathBuf;

#[path = "../../../../../botserver/crates/botbanking/src/feed_model.rs"]
mod feed_model;
#[path = "../../../../../botserver/crates/botbanking/src/feed_core.rs"]
mod feed_core;
#[path = "../../../../../botserver/crates/botbanking/src/feed_provider.rs"]
mod feed_provider;
#[path = "../../../../../botserver/crates/botbanking/src/feed_runtime.rs"]
mod feed_runtime;

use feed_core::{FeedError, FeedLedger, StagedImport};
use feed_model::{FeedBalance, FeedStatus, FeedTransaction, QuarantinedRow, SourceKey};
use feed_provider::{parse_exact_minor_units, DateWindow, ProviderContext, ProviderFetchError};
use feed_runtime::{
    checkpoint_advance_allowed, retry_delay_after, AccountJobRegistry, EventCoalescer,
    EventDecision, EventError, FeedEvent, JobError, RetryPolicy,
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn tx(
    branch: &str,
    account: &str,
    external: Option<&str>,
    status: FeedStatus,
    amount_minor: i64,
    currency: &str,
    revision: u64,
) -> FeedTransaction {
    FeedTransaction {
        branch_id: branch.to_string(),
        provider_slug: "pluggy".to_string(),
        environment: "sandbox".to_string(),
        connection_id: "conn-1".to_string(),
        source_account_id: account.to_string(),
        external_id: external.map(str::to_string),
        revision,
        status,
        amount_minor,
        currency: currency.to_string(),
        booking_date: "2026-12-15".to_string(),
        value_date: Some("2026-12-15".to_string()),
        source_reference: Some("ref".to_string()),
        reversal_of: None,
        description_masked: Some("masked".to_string()),
    }
}

fn balance(account: &str, available: i64, booked: i64) -> FeedBalance {
    FeedBalance {
        branch_id: "branch-a".to_string(),
        provider_slug: "pluggy".to_string(),
        environment: "sandbox".to_string(),
        source_account_id: account.to_string(),
        currency: "BRL".to_string(),
        available_minor: Some(available),
        booked_minor: Some(booked),
        as_of: Some("2026-12-15T12:00:00Z".to_string()),
    }
}

fn stage_three_pages(staged: &mut StagedImport, final_cursor: &str) {
    staged.stage_page(
        Some("page-2".to_string()),
        vec![
            tx("branch-a", "acc-1", Some("tx-1"), FeedStatus::Posted, 60_000, "BRL", 1),
            tx("branch-a", "acc-1", Some("tx-2"), FeedStatus::Pending, -10_000, "BRL", 1),
        ],
    );
    staged.stage_page(
        Some("page-3".to_string()),
        vec![tx("branch-a", "acc-1", Some("tx-3"), FeedStatus::Posted, 25_000, "BRL", 1)],
    );
    staged.stage_final_page(
        Some(final_cursor.to_string()),
        vec![tx("branch-a", "acc-1", Some("tx-4"), FeedStatus::Posted, 15_000, "BRL", 1)],
    );
}

#[test]
fn interrupted_page_two_resumes_to_one_uninterrupted_import_and_replay_is_idempotent() {
    let mut full = FeedLedger::new("conn-1");
    let mut staged = StagedImport::begin("run-full", "conn-1", None);
    stage_three_pages(&mut staged, "cursor-full");
    staged.stage_balance(balance("acc-1", 500_000, 510_000));
    let summary = staged.commit(&mut full, true).expect("uninterrupted commit");
    assert!(summary.is_verified());
    assert_eq!(summary.added, 4);
    assert_eq!(full.transactions.len(), 4);

    let mut interrupted = FeedLedger::new("conn-1");
    let mut partial = StagedImport::begin("run-partial", "conn-1", None);
    partial.stage_page(
        Some("page-2".to_string()),
        vec![tx("branch-a", "acc-1", Some("tx-1"), FeedStatus::Posted, 60_000, "BRL", 1)],
    );
    assert_eq!(partial.commit(&mut interrupted, true), Err(FeedError::Incomplete));
    assert!(interrupted.transactions.is_empty());
    assert!(interrupted.committed_runs.is_empty());
    assert!(interrupted.checkpoint.cursor.is_none());
    assert!(interrupted.checkpoint.last_success_run.is_none());
    assert!(interrupted.balances.is_empty());

    let mut resumed = StagedImport::begin("run-resume", "conn-1", None);
    stage_three_pages(&mut resumed, "cursor-full");
    resumed.stage_balance(balance("acc-1", 500_000, 510_000));
    let resumed_summary = resumed.commit(&mut interrupted, true).expect("resumed commit");
    assert!(resumed_summary.is_verified());
    let full_rows: Vec<_> = full
        .transactions
        .iter()
        .map(|stored| (&stored.key, &stored.transaction))
        .collect();
    let resumed_rows: Vec<_> = interrupted
        .transactions
        .iter()
        .map(|stored| (&stored.key, &stored.transaction))
        .collect();
    assert_eq!(full_rows, resumed_rows);
    assert_eq!(full.checkpoint.cursor, interrupted.checkpoint.cursor);
    assert_eq!(full.checkpoint.window_end, interrupted.checkpoint.window_end);
    assert_eq!(full.balances, interrupted.balances);
    assert_eq!(
        full.balance("branch-a", "pluggy", "sandbox", "acc-1"),
        interrupted.balance("branch-a", "pluggy", "sandbox", "acc-1")
    );

    let before_replay = interrupted.clone();
    let mut replay = StagedImport::begin("run-resume", "conn-1", None);
    stage_three_pages(&mut replay, "cursor-full");
    replay.stage_balance(balance("acc-1", 500_000, 510_000));
    let replay_summary = replay.commit(&mut interrupted, true).expect("replay commit");
    assert_eq!(replay_summary.added, 0);
    assert_eq!(replay_summary.updated, 0);
    assert!(replay_summary.verified);
    assert_eq!(before_replay.transactions, interrupted.transactions);
    assert_eq!(before_replay.checkpoint, interrupted.checkpoint);
    assert_eq!(before_replay.balances, interrupted.balances);
}

#[test]
fn lifecycle_dedup_currency_and_branch_identity_follow_the_source_key() {
    let mut ledger = FeedLedger::new("conn-1");
    let mut pending_stage = StagedImport::begin("run-1", "conn-1", None);
    pending_stage.stage_final_page(
        Some("cursor-1".to_string()),
        vec![tx("branch-a", "acc-1", Some("debit-1"), FeedStatus::Pending, -10_000, "BRL", 1)],
    );
    let pending = pending_stage.commit(&mut ledger, true).expect("pending commit");
    assert_eq!(pending.added, 1);

    let posted_rows = vec![
        tx("branch-a", "acc-1", Some("debit-1"), FeedStatus::Posted, -10_000, "BRL", 2),
        tx("branch-a", "acc-1", Some("credit-1"), FeedStatus::Posted, 60_000, "BRL", 1),
        tx("branch-a", "acc-1", Some("credit-2"), FeedStatus::Posted, 60_000, "BRL", 1),
        tx("branch-a", "acc-1", Some("credit-usd"), FeedStatus::Posted, 60_000, "USD", 1),
        tx("branch-b", "acc-1", Some("credit-1"), FeedStatus::Posted, 60_000, "BRL", 1),
    ];
    let mut posted_stage = StagedImport::begin("run-2", "conn-1", ledger.checkpoint.cursor.clone());
    posted_stage.stage_final_page(Some("cursor-2".to_string()), posted_rows.clone());
    let posted = posted_stage.commit(&mut ledger, true).expect("posted commit");
    assert_eq!(posted.added, 4);
    assert_eq!(posted.updated, 1);
    assert_eq!(ledger.transactions.len(), 5);
    let debit_key = SourceKey::from_transaction(&posted_rows[0]).expect("source key");
    assert_eq!(
        ledger.find(&debit_key).map(|stored| stored.transaction.status),
        Some(FeedStatus::Posted)
    );
    let credits = ledger.eligible_receipt_credits("branch-a", "BRL");
    assert_eq!(credits.len(), 2, "two independently identified BRL 600 credits remain two");
    assert!(credits.iter().all(|stored| stored.transaction.amount_minor == 60_000));
    assert_eq!(ledger.eligible_receipt_credits("branch-a", "USD").len(), 1);
    assert_eq!(ledger.eligible_receipt_credits("branch-b", "BRL").len(), 1);
}

#[test]
fn unidentified_rows_quarantine_and_do_not_advance_checkpoint() {
    let mut ledger = FeedLedger::new("conn-1");
    let mut staged = StagedImport::begin("run-q", "conn-1", None);
    staged.stage_final_page(
        Some("cursor-q".to_string()),
        vec![
            tx("branch-a", "acc-1", Some("ok-1"), FeedStatus::Posted, 60_000, "BRL", 1),
            tx("branch-a", "acc-1", None, FeedStatus::Posted, 60_000, "BRL", 1),
        ],
    );
    let summary = staged.commit(&mut ledger, true).expect("commit with quarantine");
    assert!(!summary.is_verified());
    assert_eq!(summary.added, 1);
    assert_eq!(summary.failed, 1);
    assert_eq!(ledger.quarantine.len(), 1);
    assert!(ledger.quarantine[0].reason.contains("missing external transaction identifier"));
    assert_eq!(ledger.transactions.len(), 1);
    assert!(ledger.checkpoint.cursor.is_none());
    assert!(ledger.checkpoint.last_success_run.is_none());
    assert!(matches!(&ledger.quarantine[0], QuarantinedRow { .. }));
}

#[test]
fn unchanged_sync_duplicate_events_serialized_jobs_and_revoked_consent_are_safe() {
    let mut ledger = FeedLedger::new("conn-1");
    let rows = vec![tx(
        "branch-a", "acc-1", Some("tx-1"), FeedStatus::Posted, 60_000, "BRL", 1,
    )];
    let mut first = StagedImport::begin("run-1", "conn-1", None);
    first.stage_final_page(Some("cursor-1".to_string()), rows.clone());
    assert!(first.commit(&mut ledger, true).expect("initial").is_verified());

    let before = ledger.clone();
    let mut unchanged = StagedImport::begin("run-2", "conn-1", ledger.checkpoint.cursor.clone());
    unchanged.stage_final_page(Some("cursor-1".to_string()), rows.clone());
    let summary = unchanged.commit(&mut ledger, true).expect("unchanged");
    assert_eq!(summary.added, 0);
    assert_eq!(summary.updated, 0);
    assert_eq!(summary.skipped, 1);
    assert_eq!(before.transactions, ledger.transactions);
    assert_eq!(before.checkpoint.cursor, ledger.checkpoint.cursor);

    let before_revoked = ledger.clone();
    let mut revoked = StagedImport::begin("run-3", "conn-1", None);
    revoked.stage_final_page(Some("cursor-2".to_string()), rows);
    assert_eq!(revoked.commit(&mut ledger, false), Err(FeedError::ConsentRevoked));
    assert_eq!(before_revoked, ledger);
    assert!(!checkpoint_advance_allowed(false, true));
    assert!(checkpoint_advance_allowed(true, true));

    let event = FeedEvent {
        provider_slug: "pluggy".to_string(),
        event_id: "evt-1".to_string(),
        connection_id: "conn-1".to_string(),
        source_account_id: "acc-1".to_string(),
        signature_verified: true,
        signature_timestamp: Some(1_000),
        received_at: 1_000,
    };
    let mut coalescer = EventCoalescer::new(64);
    assert_eq!(coalescer.accept(&event, 1_000, 300, 60), Ok(EventDecision::Accepted));
    assert_eq!(coalescer.accept(&event, 1_001, 300, 60), Ok(EventDecision::Duplicate));
    let mut second = event.clone();
    second.event_id = "evt-2".to_string();
    second.received_at = 1_010;
    assert_eq!(coalescer.accept(&second, 1_010, 300, 60), Ok(EventDecision::Coalesced));
    let mut unsigned = event.clone();
    unsigned.event_id = "evt-3".to_string();
    unsigned.signature_verified = false;
    assert_eq!(coalescer.accept(&unsigned, 1_020, 300, 60), Err(EventError::Unauthenticated));
    let mut stale = event;
    stale.event_id = "evt-4".to_string();
    stale.signature_timestamp = Some(1);
    assert_eq!(coalescer.accept(&stale, 1_030, 300, 60), Err(EventError::StaleSignature));

    let mut jobs = AccountJobRegistry::default();
    assert_eq!(jobs.acquire("conn-1", "acc-1", "token-1", 100, 60), Ok(()));
    assert_eq!(
        jobs.acquire("conn-1", "acc-1", "token-2", 101, 60),
        Err(JobError::AlreadyRunning)
    );
    assert_eq!(jobs.acquire("conn-1", "acc-2", "token-2", 101, 60), Ok(()));
    assert_eq!(jobs.release("conn-1", "acc-1", "token-2"), Err(JobError::LeaseNotOwned));
    assert_eq!(jobs.release("conn-1", "acc-1", "token-1"), Ok(()));
    assert_eq!(jobs.acquire("conn-1", "acc-1", "token-2", 102, 60), Ok(()));
}

#[test]
fn confirmed_credit_corrections_keep_original_evidence_and_drop_from_receipt_review() {
    let mut ledger = FeedLedger::new("conn-1");
    let original = tx(
        "branch-a", "acc-1", Some("credit-1"), FeedStatus::Posted, 60_000, "BRL", 1,
    );
    let key = SourceKey::from_transaction(&original).expect("key");
    let mut first = StagedImport::begin("run-1", "conn-1", None);
    first.stage_final_page(Some("cursor-1".to_string()), vec![original]);
    first.commit(&mut ledger, true).expect("initial");
    assert!(ledger.mark_allocation_linked(&key));
    assert_eq!(ledger.eligible_receipt_credits("branch-a", "BRL").len(), 1);

    let corrected = tx(
        "branch-a", "acc-1", Some("credit-1"), FeedStatus::Posted, 55_000, "BRL", 2,
    );
    let mut second = StagedImport::begin("run-2", "conn-1", ledger.checkpoint.cursor.clone());
    second.stage_final_page(Some("cursor-2".to_string()), vec![corrected]);
    let summary = second.commit(&mut ledger, true).expect("correction commit");
    assert_eq!(summary.updated, 1);
    assert_eq!(summary.added, 0);
    assert_eq!(summary.correction_reviews, 1);
    let stored = ledger.find(&key).expect("row retained");
    assert!(stored.correction_review_required);
    assert!(stored.allocation_linked);
    assert_eq!(stored.transaction.amount_minor, 55_000);
    assert_eq!(stored.history.len(), 1);
    assert_eq!(stored.history[0].amount_minor, 60_000);
    assert_eq!(stored.history[0].import_run_id, "run-1");
    assert_eq!(stored.history[0].status, FeedStatus::Posted);
    assert!(ledger.eligible_receipt_credits("branch-a", "BRL").is_empty());

    let reversal = tx(
        "branch-a", "acc-1", Some("credit-1"), FeedStatus::Reversed, 55_000, "BRL", 3,
    );
    let mut third = StagedImport::begin("run-3", "conn-1", ledger.checkpoint.cursor.clone());
    third.stage_final_page(Some("cursor-3".to_string()), vec![reversal]);
    third.commit(&mut ledger, true).expect("reversal commit");
    let stored = ledger.find(&key).expect("reversed row retained");
    assert_eq!(stored.transaction.status, FeedStatus::Reversed);
    assert_eq!(stored.history.len(), 2);
    assert_eq!(stored.history[1].amount_minor, 55_000);
}

#[test]
fn provider_normalization_windows_retries_and_exact_units_are_bounded() {
    assert_eq!(parse_exact_minor_units("600.00", 2), Some(60_000));
    assert_eq!(parse_exact_minor_units("12.5", 2), Some(1_250));
    assert_eq!(parse_exact_minor_units("-12.50", 2), Some(-1_250));
    assert_eq!(parse_exact_minor_units("1.234", 2), None);
    assert_eq!(parse_exact_minor_units("abc", 2), None);

    assert!(DateWindow::new(0, 90).is_ok());
    assert!(matches!(DateWindow::new(0, 120), Err(ProviderFetchError::InvalidResponse(_))));
    let window = DateWindow::next_overlapping(100, 105, 3, 20).expect("window");
    assert_eq!(window.start_day, 97);
    assert_eq!(window.end_day, 105);
    let bounded = DateWindow::next_overlapping(10, 500, 3, 30).expect("bounded");
    assert!(bounded.end_day - bounded.start_day <= 30);
    assert!(bounded.start_day < 500);

    let policy = RetryPolicy::default();
    let rate_limit = ProviderFetchError::RateLimited {
        retry_after_seconds: Some(7),
    };
    assert_eq!(retry_delay_after(policy, 1, &rate_limit), Some(7));
    assert_eq!(retry_delay_after(policy, policy.max_attempts, &rate_limit), None);
    assert_eq!(retry_delay_after(policy, 1, &ProviderFetchError::Unauthorized), None);
    assert!(retry_delay_after(policy, 2, &ProviderFetchError::Transient("x".to_string())).is_some());

    let context = ProviderContext {
        org_id: "org".to_string(),
        branch_id: "branch-a".to_string(),
        bot_id: "bot".to_string(),
        owner_user_id: "owner".to_string(),
        connection_id: "conn-1".to_string(),
        provider_slug: " Pluggy ".to_string(),
        environment: " Production ".to_string(),
        credential_envelope: None,
    };
    let normalized = feed_provider::bind_transaction_to_context(
        &context,
        "acc-1",
        tx("other", "other", Some("ext-1"), FeedStatus::Posted, 60_000, "BRL", 1),
    );
    assert_eq!(normalized.branch_id, "branch-a");
    assert_eq!(normalized.provider_slug, "pluggy");
    assert_eq!(normalized.environment, "production");
    assert_eq!(normalized.connection_id, "conn-1");
    assert_eq!(normalized.source_account_id, "acc-1");

    let contract = read("botserver/crates/botbanking/src/feed_provider.rs");
    for needle in [
        "pub trait BankFeedProvider",
        "list_accounts",
        "fetch_balances",
        "fetch_transaction_page",
        "fetch_changes",
        "available_minor",
        "booked_minor",
    ] {
        assert!(contract.contains(needle), "shared provider contract missing {needle}");
    }
}
