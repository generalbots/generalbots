//! Rust botcheck regression for #4440 — trace a named POS sale to the XRM
//! customer/account, the existing XRM order, the Billing invoice lines and the
//! recorded receipt, while a walk-in stays unassigned.

use super::common::{assert_locale_keys, read_repo};

const LOCALE_KEYS: [&str; 18] = [
    "pos-customer",
    "pos-account",
    "pos-walk-in",
    "pos-no-account",
    "pos-customer-selected",
    "pos-account-selected",
    "pos-customer-stale",
    "pos-handoff-step-xrm-order",
    "pos-handoff-step-invoice",
    "pos-handoff-step-receipt",
    "pos-handoff-step-unknown",
    "pos-handoff-walk-in",
    "pos-handoff-completed",
    "pos-handoff-pending",
    "pos-handoff-retry",
    "pos-handoff-retry-failed",
    "pos-settlement-method-recorded",
    "pos-lifecycle-limits",
];

#[test]
fn issue_4440_pos_handoff_sources_and_locales() -> Result<(), String> {
    let handoff = read_repo("botserver/crates/botpos/src/handoff.rs")?;
    let store = read_repo("botserver/crates/botpos/src/handoff_store.rs")?;
    let link = read_repo("botserver/crates/botpos/src/handoff_link.rs")?;
    let handlers = read_repo("botserver/crates/botpos/src/handlers.rs")?;
    let checkout = read_repo("botserver/crates/botpos/src/checkout.rs")?;
    let storage = read_repo("botserver/crates/botpos/src/storage.rs")?;
    let routes = read_repo("botserver/crates/botpos/src/routes.rs")?;
    let migration = read_repo("botserver/migrations/6.10.5-pos-order-handoff/up.sql")?;
    let rollback = read_repo("botserver/migrations/6.10.5-pos-order-handoff/down.sql")?;
    let js = read_repo("botui/ui/suite/pos/pos-customer.js")?;
    let html = read_repo("botui/ui/suite/pos/pos.html")?;
    let pos_js = read_repo("botui/ui/suite/pos/pos.js")?;
    let recovery = read_repo("botui/ui/suite/pos/pos-recovery.js")?;

    for source in [&handoff, &store, &link] {
        assert!(!source.contains("unwrap()"), "production handoff has no unwrap");
        assert!(
            !source.contains(concat!(".", "expect(")),
            "production handoff has no expect"
        );
        assert!(
            !source.contains(concat!("#[", "allow")),
            "production handoff has no lint allow"
        );
    }
    for needle in [
        "sales_orders",
        "billing_invoices",
        "billing_invoice_items",
        "sales_billing_links",
        "billing_payments",
        "'recorded'",
        "handoff_status = 'pending'",
        "handoff_pending_step = $3",
        "WHERE id = $1 AND branch_id = $2",
        "pos:",
    ] {
        assert!(link.contains(needle), "handoff_link carries {needle:?}");
    }
    for needle in [
        "WHERE id = $1 AND branch_id = $2 LIMIT 1",
        "xrm_contacts",
        "xrm_accounts",
        "Customer records are unavailable",
        "Account records are unavailable",
    ] {
        assert!(store.contains(needle), "handoff_store carries {needle:?}");
    }
    for forbidden in ["INSERT INTO xrm_contacts", "INSERT INTO xrm_accounts"] {
        assert!(
            !store.contains(forbidden) && !link.contains(forbidden),
            "POS must never create a customer/account ({forbidden})"
        );
    }
    assert!(
        link.contains("if existing.contact_id.is_none() && existing.account_id.is_none()")
            && link.contains("handoff_status = 'walk_in'"),
        "walk-in sale keeps links unassigned and is not invoiced"
    );
    assert!(
        !link.contains("UPDATE billing_invoices SET amount_paid"),
        "a recorded POS method does not claim a confirmed settlement"
    );
    assert!(
        handoff.contains("LIFECYCLE_LIMITATIONS")
            && handoff.contains("\"returns\"")
            && handoff.contains("\"reversals\"")
            && handoff.contains("\"shift_close\""),
        "unsupported return/reversal/shift-close paths stay recorded"
    );
    assert!(
        routes.contains("/api/pos/orders/:id/handoff"),
        "pending handoff has an idempotent retry route"
    );
    for needle in [
        "pub currency: String",
        "pub contact_id: Option<Uuid>",
        "pub account_id: Option<Uuid>",
        "pub settlement_status: String",
        "pub handoff_status: String",
        "pub handoff_pending_step: Option<String>",
        "pub xrm_order_id: Option<Uuid>",
        "pub invoice_id: Option<Uuid>",
        "pub payment_id: Option<Uuid>",
        "pub payment_reference: Option<String>",
        "client_reference already used for a different order",
    ] {
        assert!(handlers.contains(needle), "handlers carries {needle:?}");
    }
    for needle in [
        "settlement_status",
        "handoff_status",
        "payment_reference",
        "handoff_pending_step",
        "currency",
        "contact_id",
        "account_id",
        "xrm_order_id",
        "invoice_id",
        "payment_id",
    ] {
        assert!(storage.contains(needle), "lazy storage upgrades {needle}");
        assert!(migration.contains(needle), "migration adds {needle}");
        assert!(rollback.contains(needle), "rollback removes {needle}");
    }
    assert!(
        checkout.contains("handoff_status") && checkout.contains("method_recorded"),
        "checkout stores method-recorded settlement separately from handoff status"
    );
    for needle in [
        "order.contact_id = this.state.contactId || null",
        "order.account_id = this.state.accountId || null",
        "currency = this.state.currency",
        "pos-handoff-walk-in",
        "pos-handoff-completed",
        "pos-handoff-pending",
        "pos-handoff-retry",
        "retryHandoff",
        "/handoff",
    ] {
        assert!(js.contains(needle), "pos-customer.js carries {needle:?}");
    }
    assert!(
        html.contains("id=\"pos-customer\"")
            && html.contains("id=\"pos-account\"")
            && html.contains("pos-customer.js"),
        "POS exposes the customer/account selectors and module"
    );
    assert!(
        pos_js.contains("this.markSold(saved && saved.id ? saved.id : '', saved);")
            && recovery.contains("this.markSold(match.id, match);"),
        "receipt rendering receives the linked order response"
    );
    assert_locale_keys("botlib/locales/{locale}/ui-app-workflows.ftl", &LOCALE_KEYS)?;
    Ok(())
}
