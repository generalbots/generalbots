//! Executable offline regression for #4388 — Pluggy Open Finance pilot and the
//! Billing credit-review child (#4389).
//!
//! Drives the sanitized sandbox business fixture through the shared
//! standard-library ingestion state machine (`feed_model`/`feed_core`) and the
//! Billing credit-review rules (`receipt_core`). It proves the partial-payment
//! journey: duplicate BRL 600 import remains one posted credit, a distinct BRL
//! 400 credit is also posted, import never posts a Billing payment, and an
//! explicit reviewer confirmation in the Billing review child allocates BRL 600
//! as a partial payment before BRL 400 settles the invoice.

use serde_json::Value;

#[path = "../../../../../botserver/crates/botbanking/src/feed_model.rs"]
mod feed_model;
#[path = "../../../../../botserver/crates/botbanking/src/feed_core.rs"]
mod feed_core;
#[path = "../../../../../botserver/crates/botbilling/src/receipt_core.rs"]
mod receipt_core;
#[path = "../business/billing_review_support/mod.rs"]
mod support;

use feed_core::FeedLedger;
use receipt_core::{
    decide, preview_allocation, suggest_credits, AllocationKind, ConfirmationEffect,
    DecisionOutcome, Invoice, ReviewAction, ReviewRequest, ReviewState,
};
use support::{
    credits_from_ledger, fixture, import_pages, integer, new_payment_count, text, MappingContext,
};

#[test]
fn pluggy_sandbox_fixture_partial_payment_journey_uses_billing_credit_review() {
    let fixture = fixture();
    let expected = fixture
        .get("expected")
        .unwrap_or_else(|| panic!("fixture is missing `expected`"));
    let consent = fixture
        .get("consent")
        .unwrap_or_else(|| panic!("fixture is missing `consent`"));
    let invoice_json = fixture
        .get("invoice")
        .unwrap_or_else(|| panic!("fixture is missing `invoice`"));
    let branch_id = text(invoice_json, "branch_id").to_string();
    let account_id = consent
        .get("allowed_accounts")
        .and_then(Value::as_array)
        .and_then(|accounts| accounts.first())
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("fixture consent must select one account"));
    let context = MappingContext {
        branch_id: branch_id.clone(),
        connection_id: text(consent, "connection_id").to_string(),
        environment: text(&fixture, "environment").to_string(),
        account_id: account_id.to_string(),
    };

    let pages = fixture
        .get("transaction_pages")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("fixture is missing `transaction_pages`"));
    let mut ledger = FeedLedger::new(&context.connection_id);
    let (_, first_summary) = import_pages(&mut ledger, pages, &context);
    assert!(first_summary.is_verified());
    assert_eq!(first_summary.added, 3, "600 posted, 999 pending, 400 posted");
    assert_eq!(first_summary.failed, 0);

    let duplicate = fixture
        .get("duplicate_notification")
        .unwrap_or_else(|| panic!("fixture is missing `duplicate_notification`"));
    let (_, duplicate_summary) =
        import_pages(&mut ledger, std::slice::from_ref(duplicate), &context);
    assert!(duplicate_summary.is_verified());
    assert_eq!(duplicate_summary.added, 0, "replayed notification adds nothing");
    assert_eq!(duplicate_summary.skipped, 1);
    assert_eq!(ledger.transactions.len(), 3);

    let posted = credits_from_ledger(&ledger, &branch_id);
    let amounts = posted.iter().map(|credit| credit.amount_minor).collect::<Vec<_>>();
    let expected_amounts = expected
        .get("posted_credit_amounts_minor")
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("fixture expected amounts missing"))
        .iter()
        .map(|value| value.as_i64().unwrap_or_else(|| panic!("amount must be integer")))
        .collect::<Vec<_>>();
    assert_eq!(amounts, expected_amounts);
    assert_eq!(amounts, vec![60_000, 40_000]);
    assert!(posted.iter().all(|credit| credit.currency == "BRL"));
    assert_eq!(
        expected
            .get("posted_credits_after_duplicate_import")
            .and_then(Value::as_u64),
        Some(posted.len() as u64)
    );
    assert_eq!(
        expected.get("billing_posting_on_import").and_then(Value::as_str),
        Some("none"),
        "import must not post Billing payments"
    );

    let mut invoice = Invoice {
        id: text(invoice_json, "id").to_string(),
        invoice_number: invoice_json
            .get("invoice_number")
            .and_then(Value::as_str)
            .map(str::to_string),
        branch_id: branch_id.clone(),
        currency: text(invoice_json, "currency").to_string(),
        total_minor: integer(invoice_json, "total_minor"),
        paid_minor: integer(invoice_json, "paid_minor"),
        due_minor: integer(invoice_json, "due_minor"),
        status: text(invoice_json, "status").to_string(),
        reference: invoice_json
            .get("reference")
            .and_then(Value::as_str)
            .map(str::to_string),
        revision: integer(invoice_json, "revision") as u64,
    };

    let suggestions = suggest_credits(&invoice, &posted, &[]);
    assert_eq!(
        expected
            .get("review_candidate_count_before_confirm")
            .and_then(Value::as_u64),
        Some(suggestions.len() as u64)
    );
    assert_eq!(suggestions.len(), 2);
    assert!(suggestions.iter().all(|candidate| candidate.suggested));
    assert!(suggestions.iter().all(|candidate| candidate.currency == "BRL"));
    assert!(
        suggestions
            .iter()
            .all(|candidate| candidate.credit_id != "credit-tx-brl-pending-999"),
        "pending credit is never a review candidate"
    );

    let mut state = ReviewState::default();
    assert!(
        state.allocations.is_empty(),
        "opening review or importing credits never posts a payment"
    );
    assert_eq!(invoice.paid_minor, 0);
    assert_eq!(invoice.due_minor, 100_000);
    assert_eq!(invoice.status, "open");

    let mut credit_600 = posted
        .iter()
        .find(|credit| credit.amount_minor == 60_000)
        .cloned()
        .unwrap_or_else(|| panic!("fixture must provide the BRL 600 credit"));
    let mut credit_400 = posted
        .iter()
        .find(|credit| credit.amount_minor == 40_000)
        .cloned()
        .unwrap_or_else(|| panic!("fixture must provide the BRL 400 credit"));

    let partial_preview = preview_allocation(&invoice, &credit_600, credit_600.amount_minor, &[])
        .unwrap_or_else(|error| panic!("partial preview failed: {error}"));
    assert_eq!(partial_preview.before_due_minor, 100_000);
    assert_eq!(partial_preview.after_due_minor, 40_000);
    assert_eq!(partial_preview.after_status, "partial");
    assert!(matches!(
        partial_preview.effect,
        ConfirmationEffect::PostNewPayment { .. }
    ));

    let first_request = ReviewRequest {
        credit_id: credit_600.id.clone(),
        invoice_id: invoice.id.clone(),
        action: ReviewAction::Confirm,
        reviewer_id: "finance@example.test".to_string(),
        reason: "Partial payment confirmed in invoice review".to_string(),
        expected_invoice_revision: invoice.revision,
        expected_credit_revision: credit_600.revision,
        idempotency_key: "confirm-tx-brl-600-001".to_string(),
        now: 1_798_761_600,
    };
    let first = decide(&mut state, &mut invoice, &mut credit_600, &[], &first_request)
        .unwrap_or_else(|error| panic!("first confirmation failed: {error}"));
    match &first {
        DecisionOutcome::Confirmed { allocation, preview } => {
            assert!(matches!(&allocation.kind, AllocationKind::NewPayment { .. }));
            assert_eq!(preview.after_due_minor, 40_000);
            assert_eq!(preview.after_status, "partial");
        }
        _ => panic!("first confirmation must produce a posting"),
    }
    assert_eq!(invoice.paid_minor, 60_000);
    assert_eq!(invoice.due_minor, 40_000);
    assert_eq!(invoice.status, "partial");
    assert_eq!(state.allocations.len(), 1);
    assert_eq!(new_payment_count(&state), 1);
    let after_first = expected
        .get("after_first_confirm")
        .unwrap_or_else(|| panic!("fixture expected after_first_confirm missing"));
    assert_eq!(integer(after_first, "paid_minor"), invoice.paid_minor);
    assert_eq!(integer(after_first, "due_minor"), invoice.due_minor);
    assert_eq!(text(after_first, "status"), invoice.status.as_str());
    assert_eq!(integer(after_first, "allocation_count") as usize, state.allocations.len());
    assert_eq!(integer(after_first, "payment_count") as usize, new_payment_count(&state));

    let replay = decide(&mut state, &mut invoice, &mut credit_600, &[], &first_request)
        .unwrap_or_else(|error| panic!("replayed confirmation failed: {error}"));
    assert!(matches!(replay, DecisionOutcome::Confirmed { .. }));
    assert_eq!(state.allocations.len(), 1);
    assert_eq!(new_payment_count(&state), 1);
    assert_eq!(invoice.paid_minor, 60_000);
    assert_eq!(invoice.due_minor, 40_000);
    assert_eq!(
        expected
            .get("replay_adds_allocations_or_payments")
            .and_then(Value::as_u64),
        Some(0)
    );

    let second_request = ReviewRequest {
        credit_id: credit_400.id.clone(),
        expected_invoice_revision: invoice.revision,
        expected_credit_revision: credit_400.revision,
        idempotency_key: "confirm-tx-brl-400-002".to_string(),
        reason: "Remaining balance confirmed in invoice review".to_string(),
        ..first_request
    };
    let second = decide(&mut state, &mut invoice, &mut credit_400, &[], &second_request)
        .unwrap_or_else(|error| panic!("second confirmation failed: {error}"));
    assert!(matches!(second, DecisionOutcome::Confirmed { .. }));
    assert_eq!(invoice.paid_minor, 100_000);
    assert_eq!(invoice.due_minor, 0);
    assert_eq!(invoice.status, "paid");
    assert_eq!(state.allocations.len(), 2);
    assert_eq!(new_payment_count(&state), 2);
    let after_second = expected
        .get("after_second_confirm")
        .unwrap_or_else(|| panic!("fixture expected after_second_confirm missing"));
    assert_eq!(integer(after_second, "paid_minor"), invoice.paid_minor);
    assert_eq!(integer(after_second, "due_minor"), invoice.due_minor);
    assert_eq!(text(after_second, "status"), invoice.status.as_str());
    assert_eq!(integer(after_second, "allocation_count") as usize, state.allocations.len());
    assert_eq!(integer(after_second, "payment_count") as usize, new_payment_count(&state));
}
