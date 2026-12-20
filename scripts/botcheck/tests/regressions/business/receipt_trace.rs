//! Offline Rust botcheck regression for #4390.
//!
//! Verifies that confirmed billing payments are the only collection source,
//! imported bank deposits/pending/dismissed candidates contribute nothing,
//! replay cannot duplicate a payment, currencies/branches stay separate,
//! month-end dates and linked reversals stay explainable, and ERP mappings
//! stay explicitly unposted unless a supported entry already exists.

#[path = "../../../../../botserver/crates/botbilling/src/receipt_core.rs"]
mod billing_receipt_core;

#[path = "../../../../../botserver/crates/botanalytics/src/reports/receipt_core.rs"]
mod analytics_receipt_core;

#[path = "../../../../../botserver/crates/boterp/src/receipt_mapping.rs"]
mod erp_receipt_mapping;

#[test]
fn confirmed_credit_settles_once_and_replay_does_not_duplicate_payment() {
    use billing_receipt_core::*;

    let mut invoice = Invoice {
        id: "inv-1".to_string(),
        invoice_number: Some("INV-000001".to_string()),
        branch_id: "branch-a".to_string(),
        currency: "BRL".to_string(),
        total_minor: 100_000,
        paid_minor: 0,
        due_minor: 100_000,
        status: "open".to_string(),
        reference: None,
        revision: 1,
    };
    let mut credit_600 = Credit {
        id: "credit-600".to_string(),
        branch_id: "branch-a".to_string(),
        account_masked: "Banco ••••1234".to_string(),
        booking_date: "2026-01-31".to_string(),
        amount_minor: 60_000,
        currency: "BRL".to_string(),
        status: CreditStatus::Posted,
        allocated_minor: 0,
        linked_payment_id: None,
        safe_payer_reference: Some("ACME".to_string()),
        source_reference: Some("INV-000001".to_string()),
        revision: 1,
    };
    let mut credit_400 = Credit {
        id: "credit-400".to_string(),
        booking_date: "2026-02-01".to_string(),
        amount_minor: 40_000,
        source_reference: Some("INV-000001".to_string()),
        ..credit_600.clone()
    };
    let suggestions = suggest_credits(&invoice, &[credit_600.clone()], &[]);
    assert_eq!(suggestions.len(), 1);
    assert!(suggestions[0].suggested);

    let mut state = ReviewState::default();
    let request = ReviewRequest {
        credit_id: credit_600.id.clone(),
        invoice_id: invoice.id.clone(),
        action: ReviewAction::Confirm,
        reviewer_id: "finance@example.test".to_string(),
        reason: "Matched invoice reference".to_string(),
        expected_invoice_revision: 1,
        expected_credit_revision: 1,
        idempotency_key: "confirm-600".to_string(),
        now: 1_767_225_600,
    };
    let first = decide(&mut state, &mut invoice, &mut credit_600, &[], &request)
        .expect("first confirmation");
    assert_eq!(invoice.paid_minor, 60_000);
    assert_eq!(invoice.due_minor, 40_000);
    assert_eq!(invoice.status, "partial");
    let replay = decide(&mut state, &mut invoice, &mut credit_600, &[], &request)
        .expect("replayed confirmation");
    assert!(matches!(replay, DecisionOutcome::Confirmed { .. }));
    assert_eq!(state.allocations.len(), 1);
    assert_eq!(invoice.paid_minor, 60_000);
    assert_eq!(invoice.due_minor, 40_000);
    assert!(matches!(first, DecisionOutcome::Confirmed { .. }));

    let second_request = ReviewRequest {
        credit_id: credit_400.id.clone(),
        idempotency_key: "confirm-400".to_string(),
        expected_invoice_revision: 2,
        expected_credit_revision: 1,
        ..request.clone()
    };
    let second = decide(&mut state, &mut invoice, &mut credit_400, &[], &second_request)
        .expect("second distinct credit");
    assert!(matches!(second, DecisionOutcome::Confirmed { .. }));
    assert_eq!(invoice.due_minor, 0);
    assert_eq!(invoice.status, "paid");
    assert_eq!(state.allocations.len(), 2);
}

#[test]
fn linking_existing_payment_adds_evidence_without_changing_balance() {
    use billing_receipt_core::*;

    let invoice = Invoice {
        id: "inv-link".to_string(),
        invoice_number: Some("INV-2".to_string()),
        branch_id: "branch-a".to_string(),
        currency: "BRL".to_string(),
        total_minor: 100_000,
        paid_minor: 60_000,
        due_minor: 40_000,
        status: "partial".to_string(),
        reference: None,
        revision: 2,
    };
    let credit = Credit {
        id: "credit-link".to_string(),
        branch_id: "branch-a".to_string(),
        account_masked: "Banco ••••1234".to_string(),
        booking_date: "2026-01-31".to_string(),
        amount_minor: 60_000,
        currency: "BRL".to_string(),
        status: CreditStatus::Posted,
        allocated_minor: 0,
        linked_payment_id: None,
        safe_payer_reference: Some("ACME".to_string()),
        source_reference: Some("PIX-REF-1".to_string()),
        revision: 1,
    };
    let existing = vec![ExistingPayment {
        id: "payment-existing".to_string(),
        branch_id: "branch-a".to_string(),
        currency: "BRL".to_string(),
        amount_minor: 60_000,
        payment_reference: Some("PIX-REF-1".to_string()),
    }];
    let preview = preview_allocation(&invoice, &credit, 60_000, &existing)
        .expect("existing payment evidence");
    assert!(matches!(
        preview.effect,
        ConfirmationEffect::LinkExistingEvidence { .. }
    ));
    assert_eq!(preview.before_due_minor, 40_000);
    assert_eq!(preview.after_due_minor, 40_000);
    assert_eq!(invoice.paid_minor, 60_000);
}

#[test]
fn reporting_separates_bank_deposits_currencies_branches_and_reversal_links() {
    use analytics_receipt_core::*;

    let facts = vec![
        ReportingFact {
            id: "evt-payment-600".to_string(),
            org_id: "org-a".to_string(),
            branch_id: "branch-a".to_string(),
            currency: "brl".to_string(),
            amount_minor: 60_000,
            kind: FactKind::ConfirmedPayment,
            payment_id: Some("payment-600".to_string()),
            reversal_of_payment_id: None,
            booking_date: Some("2026-01-31".to_string()),
            payment_date: Some("2026-01-31".to_string()),
            invoice_date: Some("2026-01-20".to_string()),
        },
        ReportingFact {
            id: "evt-replay-600".to_string(),
            org_id: "org-a".to_string(),
            branch_id: "branch-a".to_string(),
            currency: "BRL".to_string(),
            amount_minor: 60_000,
            kind: FactKind::ConfirmedPayment,
            payment_id: Some("payment-600".to_string()),
            reversal_of_payment_id: None,
            booking_date: Some("2026-01-31".to_string()),
            payment_date: Some("2026-01-31".to_string()),
            invoice_date: Some("2026-01-20".to_string()),
        },
        ReportingFact {
            id: "bank-deposit-600".to_string(),
            org_id: "org-a".to_string(),
            branch_id: "branch-a".to_string(),
            currency: "BRL".to_string(),
            amount_minor: 60_000,
            kind: FactKind::BankDeposit,
            payment_id: None,
            reversal_of_payment_id: None,
            booking_date: Some("2026-01-31".to_string()),
            payment_date: None,
            invoice_date: None,
        },
        ReportingFact {
            id: "pending-credit".to_string(),
            org_id: "org-a".to_string(),
            branch_id: "branch-a".to_string(),
            currency: "BRL".to_string(),
            amount_minor: 60_000,
            kind: FactKind::PendingCredit,
            payment_id: None,
            reversal_of_payment_id: None,
            booking_date: Some("2026-01-31".to_string()),
            payment_date: None,
            invoice_date: None,
        },
        ReportingFact {
            id: "dismissed-candidate".to_string(),
            org_id: "org-a".to_string(),
            branch_id: "branch-a".to_string(),
            currency: "BRL".to_string(),
            amount_minor: 60_000,
            kind: FactKind::DismissedCandidate,
            payment_id: None,
            reversal_of_payment_id: None,
            booking_date: Some("2026-01-31".to_string()),
            payment_date: None,
            invoice_date: None,
        },
        ReportingFact {
            id: "reversal-600".to_string(),
            org_id: "org-a".to_string(),
            branch_id: "branch-a".to_string(),
            currency: "BRL".to_string(),
            amount_minor: 60_000,
            kind: FactKind::Reversal,
            payment_id: None,
            reversal_of_payment_id: Some("payment-600".to_string()),
            booking_date: Some("2026-02-01".to_string()),
            payment_date: Some("2026-02-01".to_string()),
            invoice_date: None,
        },
        ReportingFact {
            id: "invoice-open-400".to_string(),
            org_id: "org-a".to_string(),
            branch_id: "branch-a".to_string(),
            currency: "BRL".to_string(),
            amount_minor: 40_000,
            kind: FactKind::OutstandingInvoice,
            payment_id: None,
            reversal_of_payment_id: None,
            booking_date: None,
            payment_date: None,
            invoice_date: Some("2026-01-20".to_string()),
        },
        ReportingFact {
            id: "discrepancy-100".to_string(),
            org_id: "org-a".to_string(),
            branch_id: "branch-a".to_string(),
            currency: "BRL".to_string(),
            amount_minor: 10_000,
            kind: FactKind::UnresolvedDiscrepancy,
            payment_id: None,
            reversal_of_payment_id: None,
            booking_date: None,
            payment_date: None,
            invoice_date: None,
        },
        ReportingFact {
            id: "usd-payment".to_string(),
            org_id: "org-a".to_string(),
            branch_id: "branch-a".to_string(),
            currency: "USD".to_string(),
            amount_minor: 25_000,
            kind: FactKind::ConfirmedPayment,
            payment_id: Some("payment-usd".to_string()),
            reversal_of_payment_id: None,
            booking_date: Some("2026-01-31".to_string()),
            payment_date: Some("2026-01-31".to_string()),
            invoice_date: None,
        },
        ReportingFact {
            id: "other-branch-payment".to_string(),
            org_id: "org-a".to_string(),
            branch_id: "branch-b".to_string(),
            currency: "BRL".to_string(),
            amount_minor: 99_000,
            kind: FactKind::ConfirmedPayment,
            payment_id: Some("payment-b".to_string()),
            reversal_of_payment_id: None,
            booking_date: Some("2026-01-31".to_string()),
            payment_date: Some("2026-01-31".to_string()),
            invoice_date: None,
        },
    ];
    let summaries = summarize_facts(&facts).expect("summaries");
    assert_eq!(summaries.len(), 3);
    let brl_a = summaries
        .iter()
        .find(|item| item.branch_id == "branch-a" && item.currency == "BRL")
        .expect("BRL branch A summary");
    assert_eq!(brl_a.received_minor, 60_000);
    assert_eq!(brl_a.reversed_minor, 60_000);
    assert_eq!(brl_a.applied_minor, 0);
    assert_eq!(brl_a.outstanding_minor, 40_000);
    assert_eq!(brl_a.unresolved_minor, 10_000);
    assert_eq!(brl_a.bank_deposit_minor, 60_000);
    assert_eq!(brl_a.confirmed_payment_count, 1);
    assert_eq!(brl_a.earliest_booking_date.as_deref(), Some("2026-01-31"));
    assert_eq!(brl_a.latest_booking_date.as_deref(), Some("2026-02-01"));
    assert_eq!(
        brl_a.reversal_links,
        vec![("reversal-600".to_string(), "payment-600".to_string())]
    );
    let usd = summaries
        .iter()
        .find(|item| item.branch_id == "branch-a" && item.currency == "USD")
        .expect("USD summary");
    assert_eq!(usd.received_minor, 25_000);
    assert_eq!(usd.applied_minor, 25_000);
    assert_eq!(collected_for(&summaries, "branch-a", "BRL"), 0);
    assert_eq!(collected_for(&summaries, "branch-a", "USD"), 25_000);
    assert_eq!(collected_for(&summaries, "branch-b", "BRL"), 99_000);
}

#[test]
fn erp_mapping_is_explicit_and_unmapped_receipts_stay_unposted() {
    use erp_receipt_mapping::*;

    let mut trace = ReceiptTrace {
        org_id: "org-a".to_string(),
        branch_id: "branch-a".to_string(),
        receipt_id: "payment-1".to_string(),
        payment_id: Some("payment-1".to_string()),
        invoice_id: Some("invoice-1".to_string()),
        source_entry_id: Some("credit-1".to_string()),
        import_run_id: Some("run-1".to_string()),
        consent_connection_id: Some("connection-1".to_string()),
        account_masked: Some("Banco ••••1234".to_string()),
        reviewer_id: Some("finance@example.test".to_string()),
        reviewer_decision: Some("confirmed".to_string()),
        reviewed_at: Some(1_767_225_600),
        amount_minor: 60_000,
        currency: "BRL".to_string(),
        booking_date: Some("2026-01-31".to_string()),
        payment_date: Some("2026-02-01".to_string()),
        invoice_date: Some("2026-01-20".to_string()),
        reversal_of_payment_id: None,
        erp_entry_id: None,
        mapping: None,
    };
    assert_eq!(trace.projection_state(), ErpProjectionState::UnpostedUnmapped);
    assert!(trace.is_unposted());
    assert_eq!(trace.projection_state().as_str(), "unposted_unmapped");
    assert!(validate_trace(&trace).is_ok());

    trace.mapping = Some(ErpMapping {
        account_code: "1.2.3".to_string(),
        journal_id: "journal-1".to_string(),
        posting_path: "erp_financial".to_string(),
    });
    assert_eq!(trace.projection_state().as_str(), "pending_posting");

    trace.erp_entry_id = Some("entry-1".to_string());
    assert_eq!(trace.projection_state().as_str(), "already_posted");
    trace.reversal_of_payment_id = Some("payment-0".to_string());
    assert_eq!(trace.projection_state().as_str(), "reversed");

    let mut invalid = trace.clone();
    invalid.branch_id = String::new();
    assert_eq!(validate_trace(&invalid), Err(MappingError::MissingWorkspace));
    invalid = trace.clone();
    invalid.amount_minor = 0;
    assert_eq!(validate_trace(&invalid), Err(MappingError::MissingAmount));

    assert_eq!(
        sanitize_trace_reason(Some("token=abc123 account 1234567890")),
        Some("[redacted]".to_string())
    );
    assert_eq!(
        sanitize_trace_reason(Some("Reviewer confirmed account 1234567890")),
        Some("Reviewer confirmed account ••••90".to_string())
    );
}
