use chrono::{TimeZone, Utc};
use serde_json::Value;
use uuid::Uuid;

use super::export::{render_csv, render_ledger_pdf};
use super::ledger::{QueueCounts, ReconciliationReport};
use super::model::{SellerLedgerEntry, SellerLedgerKind};
use super::presenters::report_json;

fn id(n: u8) -> Uuid {
    Uuid::from_bytes([n; 16])
}

fn entry(kind: SellerLedgerKind, reference: &str) -> SellerLedgerEntry {
    SellerLedgerEntry {
        org_id: id(101),
        branch_id: id(1),
        currency: "USD".to_string(),
        kind,
        amount_minor: 1_250,
        matched: true,
        occurred_at: Utc
            .with_ymd_and_hms(2026, 1, 10, 12, 0, 0)
            .single()
            .unwrap_or_else(Utc::now),
        reference: reference.to_string(),
    }
}

fn report() -> ReconciliationReport {
    ReconciliationReport {
        org_id: id(101),
        branch_id: id(1),
        from: None,
        to: None,
        currency_filter: None,
        currencies: Vec::new(),
        entries: vec![
            entry(SellerLedgerKind::Invoice, "INV-1"),
            entry(SellerLedgerKind::Payment, "PAY-1"),
            entry(SellerLedgerKind::ReturnedPayment, "PAY-REFUND-1"),
        ],
        queue_counts: QueueCounts::default(),
        generated_at: Utc
            .with_ymd_and_hms(2026, 1, 11, 12, 0, 0)
            .single()
            .unwrap_or_else(Utc::now),
    }
}

#[test]
fn reconciliation_ledger_views_redact_prompt_secret_and_customer_data() {
    let payload = report_json(&report(), true);
    let serialized = serde_json::to_string(&payload).unwrap_or_default();
    for forbidden in [
        "prompt",
        "response",
        "attachment",
        "api_key",
        "secret",
        "password",
        "authorization",
        "card_number",
        "cvv",
        "bank_account",
    ] {
        assert!(
            !serialized.to_ascii_lowercase().contains(forbidden),
            "reconciliation report leaked forbidden field {forbidden}"
        );
    }
    let entries = payload
        .get("entries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    assert_eq!(entries.len(), 3);
    for entry in entries {
        let mut keys: Vec<String> = entry
            .as_object()
            .map(|object| object.keys().cloned().collect())
            .unwrap_or_default();
        keys.sort();
        assert_eq!(
            keys,
            vec![
                "amount",
                "amount_minor",
                "branch_id",
                "currency",
                "kind",
                "matched",
                "occurred_at",
                "org_id",
                "reference",
            ]
        );
    }

    let csv = render_csv(&report());
    let pdf = String::from_utf8_lossy(&render_ledger_pdf(&report())).to_string();
    for output in [&csv, &pdf] {
        for forbidden in ["prompt", "response", "secret", "password", "api_key"] {
            assert!(!output.to_ascii_lowercase().contains(forbidden));
        }
    }
}

#[test]
fn seller_ledger_queries_bind_the_authenticated_branch() {
    let source = include_str!("ledger.rs");
    for table in ["billing_invoices", "billing_payments", "billing_reconciliation_postings"] {
        let needle = format!("FROM {table} WHERE branch_id = $1");
        assert!(
            source.contains(&needle),
            "ledger query for {table} is not scoped to the authenticated seller branch"
        );
    }
    assert!(source.contains(".bind::<diesel::sql_types::Uuid, _>(branch_id)"));
}
