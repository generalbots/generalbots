//! Offline regression for #4389: imported credits stay in review until an
//! authorized reviewer explicitly selects one, even when amounts match.

#[path = "../../../../../botserver/crates/botbilling/src/receipt_core.rs"]
mod receipt_core;

use receipt_core::{suggest_credits, Credit, CreditStatus, Invoice};

fn invoice() -> Invoice {
    Invoice {
        id: "invoice-4389".into(),
        invoice_number: Some("INV-4389".into()),
        branch_id: "branch-a".into(),
        currency: "BRL".into(),
        total_minor: 100_000,
        paid_minor: 0,
        due_minor: 100_000,
        status: "open".into(),
        reference: None,
        revision: 7,
    }
}

fn credit(id: &str, payer: &str) -> Credit {
    Credit {
        id: id.into(),
        branch_id: "branch-a".into(),
        account_masked: "Banco ••••1234".into(),
        booking_date: "2026-12-14".into(),
        amount_minor: 100_000,
        currency: "BRL".into(),
        status: CreditStatus::Posted,
        allocated_minor: 0,
        linked_payment_id: None,
        safe_payer_reference: Some(payer.into()),
        source_reference: None,
        revision: 1,
    }
}

#[test]
fn equal_amounts_from_different_payers_are_not_auto_selected() {
    let candidates = suggest_credits(
        &invoice(),
        &[credit("credit-a", "Payer A"), credit("credit-b", "Payer B")],
        &[],
    );

    assert_eq!(candidates.len(), 2);
    assert!(candidates.iter().all(|candidate| !candidate.suggested));
    assert!(candidates.iter().all(|candidate| {
        candidate
            .reasons
            .iter()
            .any(|reason| reason.as_str() == "ambiguous_duplicate")
    }));
}

#[test]
fn review_candidates_are_scoped_to_posted_same_branch_currency() {
    let mut foreign_branch = credit("foreign-branch", "Payer C");
    foreign_branch.branch_id = "branch-b".into();
    let mut foreign_currency = credit("foreign-currency", "Payer D");
    foreign_currency.currency = "USD".into();
    let mut pending = credit("pending", "Payer E");
    pending.status = CreditStatus::Pending;

    let candidates = suggest_credits(
        &invoice(),
        &[foreign_branch, foreign_currency, pending],
        &[],
    );
    assert!(candidates.is_empty(), "ineligible credits must not enter review");
}
