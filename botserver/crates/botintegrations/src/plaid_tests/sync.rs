//! Sync, pending/posted correction and narrower-grant behavioral tests (#4391).

use botbanking::feed_core::FeedLedger;
use botbanking::feed_model::{FeedStatus, SourceKey};
use botbanking::plaid::{PlaidError, PlaidSyncState, READ_ONLY_SCOPES};
use botbanking::plaid_sync::sync_plaid_transactions;

use crate::banking_core::{
    BankingConsent, BankingError, ConsentGrant, ConsentStatus, WorkspaceBinding,
};
use crate::providers::plaid::plaid_sync_contexts;

use super::{fixture, normalized_accounts, page_for_cursor};

fn assert_same_import(actual: &FeedLedger, clean: &FeedLedger, run: &str) {
    // A successful retry has its own provenance, even when every row matches.
    let mut expected = clean.transactions.clone();
    for row in &mut expected {
        assert_eq!(row.first_import_run, "run-clean");
        assert_eq!(row.last_import_run, "run-clean");
        row.first_import_run = run.to_string();
        row.last_import_run = run.to_string();
    }
    assert_eq!(actual.transactions, expected);
}

#[test]
fn interruption_and_mutation_between_pages_recover_to_clean_run_and_replay_is_idempotent() {
    let accounts = normalized_accounts();
    let contexts = plaid_sync_contexts(
        &accounts,
        &[
            "acc_us_checking_1".to_string(),
            "acc_ca_checking_1".to_string(),
        ],
        "branch-1",
        "connection-1",
        "sandbox",
    )
    .expect("contexts");
    let sync_fixture = fixture("sync_pages.json");
    let pages = sync_fixture["clean"].as_array().expect("pages").clone();
    let mut clean_state = PlaidSyncState::default();
    clean_state.bind_item("item-us-1").expect("item scope");
    let mut clean = FeedLedger::new("connection-1");
    let clean_page_clone = pages.clone();
    let clean_summary = sync_plaid_transactions(
        &mut clean,
        &mut clean_state,
        &contexts,
        None,
        "run-clean",
        3,
        true,
        |cursor| Ok(page_for_cursor(&clean_page_clone, cursor)),
    )
    .expect("clean sync");
    assert!(clean_summary.is_verified());
    assert_eq!(clean.transactions.len(), 3);
    assert_eq!(clean.checkpoint.cursor.as_deref(), Some("cursor-3"));
    assert_eq!(clean_state.canonical_ids.len(), 0);

    let mut recovered = FeedLedger::new("connection-1");
    let mut recovered_state = PlaidSyncState::default();
    recovered_state.bind_item("item-us-1").expect("item scope");
    let mut mutated_once = false;
    let mutated_pages = pages.clone();
    let recovered_summary = sync_plaid_transactions(
        &mut recovered,
        &mut recovered_state,
        &contexts,
        None,
        "run-recovered",
        3,
        true,
        |cursor| {
            if cursor == Some("cursor-2") && !mutated_once {
                mutated_once = true;
                return Err(PlaidError::MutationDuringPagination);
            }
            Ok(page_for_cursor(&mutated_pages, cursor))
        },
    )
    .expect("recovered sync");
    assert!(mutated_once);
    assert!(recovered_summary.is_verified());
    assert_same_import(&recovered, &clean, "run-recovered");
    assert_eq!(recovered.checkpoint.cursor, clean.checkpoint.cursor);
    assert_eq!(recovered.checkpoint.window_end, clean.checkpoint.window_end);

    let mut interrupted = FeedLedger::new("connection-1");
    let mut interrupted_state = PlaidSyncState::default();
    interrupted_state.bind_item("item-us-1").expect("item scope");
    let interrupted_pages = pages.clone();
    let failed = sync_plaid_transactions(
        &mut interrupted,
        &mut interrupted_state,
        &contexts,
        None,
        "run-interrupted",
        3,
        true,
        |cursor| match cursor {
            None => Ok(interrupted_pages[0].clone()),
            Some("cursor-2") => Err(PlaidError::RateLimited),
            Some(other) => panic!("unexpected cursor {other}"),
        },
    );
    assert_eq!(failed, Err(PlaidError::RateLimited));
    assert!(interrupted.transactions.is_empty());
    assert!(interrupted.checkpoint.cursor.is_none());
    assert!(interrupted.checkpoint.last_success_run.is_none());
    let retry_pages = pages.clone();
    let retried = sync_plaid_transactions(
        &mut interrupted,
        &mut interrupted_state,
        &contexts,
        None,
        "run-interrupted-retry",
        3,
        true,
        |cursor| Ok(page_for_cursor(&retry_pages, cursor)),
    )
    .expect("retry after interruption");
    assert!(retried.is_verified());
    assert_same_import(&interrupted, &clean, "run-interrupted-retry");
    assert_eq!(interrupted.checkpoint.cursor, clean.checkpoint.cursor);

    let before_replay = clean.clone();
    let replay_pages = pages.clone();
    let replay = sync_plaid_transactions(
        &mut clean,
        &mut clean_state,
        &contexts,
        None,
        "run-clean",
        3,
        true,
        |cursor| Ok(page_for_cursor(&replay_pages, cursor)),
    )
    .expect("replay");
    assert_eq!(replay.added, 0);
    assert_eq!(replay.updated, 0);
    assert_eq!(clean.transactions, before_replay.transactions);
    assert_eq!(clean.checkpoint, before_replay.checkpoint);
}

#[test]
fn pending_to_posted_yields_one_credit_and_corrections_require_review_preserving_history() {
    let accounts = normalized_accounts();
    let contexts = plaid_sync_contexts(
        &accounts,
        &["acc_us_checking_1".to_string()],
        "branch-1",
        "connection-1",
        "sandbox",
    )
    .expect("contexts");
    let sync_fixture = fixture("sync_pages.json");
    let pending_pages = sync_fixture["pending"].as_array().expect("pending pages").clone();
    let posted_pages = sync_fixture["posted"].as_array().expect("posted pages").clone();
    let corrected_pages = sync_fixture["corrected"].as_array().expect("corrected pages").clone();
    let removed_pages = sync_fixture["removed"].as_array().expect("removed pages").clone();
    let mut ledger = FeedLedger::new("connection-1");
    let mut pending_state = PlaidSyncState::default();
    pending_state.bind_item("item-us-1").expect("item scope");
    sync_plaid_transactions(
        &mut ledger,
        &mut pending_state,
        &contexts,
        None,
        "run-pending",
        3,
        true,
        |_| Ok(pending_pages[0].clone()),
    )
    .expect("pending sync");
    assert_eq!(ledger.transactions.len(), 1);
    assert_eq!(ledger.transactions[0].transaction.status, FeedStatus::Pending);
    assert!(ledger.eligible_receipt_credits("branch-1", "USD").is_empty());

    sync_plaid_transactions(
        &mut ledger,
        &mut pending_state,
        &contexts,
        None,
        "run-posted",
        3,
        true,
        |_| Ok(posted_pages[0].clone()),
    )
    .expect("posted sync");
    assert_eq!(ledger.transactions.len(), 1);
    assert_eq!(ledger.transactions[0].transaction.status, FeedStatus::Posted);
    let credits = ledger.eligible_receipt_credits("branch-1", "USD");
    assert_eq!(credits.len(), 1);
    assert_eq!(credits[0].transaction.amount_minor, 2_500);
    assert_eq!(credits[0].transaction.currency, "USD");
    assert!(ledger.eligible_receipt_credits("branch-1", "CAD").is_empty());

    let key = SourceKey::from_transaction(&ledger.transactions[0].transaction).expect("source key");
    assert!(ledger.mark_allocation_linked(&key));
    sync_plaid_transactions(
        &mut ledger,
        &mut pending_state,
        &contexts,
        None,
        "run-corrected",
        3,
        true,
        |_| Ok(corrected_pages[0].clone()),
    )
    .expect("corrected sync");
    let corrected = ledger.transactions[0].clone();
    assert_eq!(corrected.transaction.status, FeedStatus::Posted);
    assert_eq!(corrected.transaction.amount_minor, 3_000);
    assert!(corrected.correction_review_required);
    assert_eq!(corrected.history.len(), 2);
    let previous_confirmed = corrected.history.last().expect("previous evidence");
    assert_eq!(previous_confirmed.amount_minor, 2_500);
    assert_eq!(previous_confirmed.status, FeedStatus::Posted);
    assert!(ledger.eligible_receipt_credits("branch-1", "USD").is_empty());

    sync_plaid_transactions(
        &mut ledger,
        &mut pending_state,
        &contexts,
        None,
        "run-removed",
        3,
        true,
        |_| Ok(removed_pages[0].clone()),
    )
    .expect("removed sync");
    let removed = ledger.transactions[0].clone();
    assert_eq!(removed.transaction.status, FeedStatus::Removed);
    assert!(removed.correction_review_required);
    assert_eq!(removed.transaction.amount_minor, 3_000);
    assert_eq!(removed.history.len(), 3);
    let previous_confirmed = removed.history.last().expect("previous evidence");
    assert_eq!(previous_confirmed.amount_minor, 3_000);
    assert_eq!(previous_confirmed.status, FeedStatus::Posted);
    assert!(ledger.eligible_receipt_credits("branch-1", "USD").is_empty());
}

#[test]
fn reauthorize_with_fewer_grants_excludes_accounts_from_future_refreshes() {
    let binding = WorkspaceBinding {
        org_id: "org-1".to_string(),
        branch_id: "branch-1".to_string(),
        bot_id: "bot-1".to_string(),
        owner_user_id: "owner-1".to_string(),
    };
    let mut consent =
        BankingConsent::new_pending("connection-1", binding.clone(), "plaid", "sandbox", 100);
    let scopes: Vec<String> = READ_ONLY_SCOPES.iter().map(|scope| scope.to_string()).collect();
    consent
        .activate(
            100,
            ConsentGrant {
                institution_id: Some("ins_controlled_us".to_string()),
                institution_name: Some("Controlled US Bank".to_string()),
                accounts: vec![
                    "acc_us_checking_1".to_string(),
                    "acc_us_checking_2".to_string(),
                ],
                scopes: scopes.clone(),
                expires_at: None,
                item_id: Some("item-us-1".to_string()),
                connector_id: None,
                consent_id: None,
            },
        )
        .expect("activate consent");
    assert_eq!(consent.status, ConsentStatus::Active);
    consent
        .reauthorize(
            200,
            ConsentGrant {
                institution_id: Some("ins_controlled_us".to_string()),
                institution_name: Some("Controlled US Bank".to_string()),
                accounts: vec!["acc_us_checking_2".to_string()],
                scopes,
                expires_at: None,
                item_id: Some("item-us-1".to_string()),
                connector_id: None,
                consent_id: None,
            },
        )
        .expect("reauthorize with fewer grants");
    assert_eq!(consent.allowed_accounts, vec!["acc_us_checking_2".to_string()]);
    let expansion = consent.reauthorize(
        250,
        ConsentGrant {
            institution_id: None,
            institution_name: None,
            accounts: vec![
                "acc_us_checking_1".to_string(),
                "acc_us_checking_2".to_string(),
            ],
            scopes: READ_ONLY_SCOPES.iter().map(|scope| scope.to_string()).collect(),
            expires_at: None,
            item_id: None,
            connector_id: None,
            consent_id: None,
        },
    );
    assert_eq!(expansion, Err(BankingError::AccountExpansionDenied));

    let accounts = normalized_accounts();
    let contexts = plaid_sync_contexts(
        &accounts,
        &consent.allowed_accounts,
        &binding.branch_id,
        "connection-1",
        "sandbox",
    )
    .expect("granted contexts");
    assert_eq!(contexts.len(), 1);
    assert_eq!(contexts[0].account.provider_account_id, "acc_us_checking_2");
    let mixed = fixture("sync_pages.json")["mixed_grants"]
        .as_array()
        .expect("mixed")
        .clone();
    let mut ledger = FeedLedger::new("connection-1");
    let mut state = PlaidSyncState::default();
    state.bind_item("item-us-1").expect("item scope");
    sync_plaid_transactions(
        &mut ledger,
        &mut state,
        &contexts,
        None,
        "run-fewer-grants",
        3,
        true,
        |_| Ok(mixed[0].clone()),
    )
    .expect("fewer grants sync");
    assert_eq!(ledger.transactions.len(), 1);
    assert_eq!(ledger.transactions[0].key.source_account_id, "acc_us_checking_2");
    assert_eq!(ledger.transactions[0].key.currency, "USD");
}
