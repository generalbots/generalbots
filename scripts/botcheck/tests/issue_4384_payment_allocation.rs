//! Offline Rust botcheck regression for #4384: payment allocation must be
//! scoped, atomic, idempotent and reversible with linked audit evidence.
//! Reads shipped source only; no server, database, browser, Node or Python.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    let path = root().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

fn absent(haystack: &str, needle: &str, label: &str) {
    assert!(!haystack.contains(needle), "unexpected {label}: {needle}");
}

#[test]
fn posting_scope_and_permission_are_resolved_before_the_invoice_read() {
    let handler = read("botserver/crates/botbilling/src/api/record_payment.rs");
    let reverse_handler = read("botserver/crates/botbilling/src/api/reverse_payment.rs");
    let scope = read("botserver/crates/botbilling/src/payment_posting/scope.rs");
    let manual = read("botserver/crates/botbilling/src/payment_posting/manual.rs");
    let confirm = read("botserver/crates/botbilling/src/credit_review/confirm.rs");
    assert!(
        handler.find("resolve_posting_context").is_some(),
        "manual handler resolves posting context"
    );
    assert!(
        handler.find("resolve_posting_context") < handler.find("record_manual_payment"),
        "scope/permission resolution happens before posting"
    );
    contains(&handler, "record_manual_payment", "manual posting service is called");
    contains(&reverse_handler, "ReversePaymentRequest", "reversal request type is wired");
    contains(&scope, "credential_token", "verified credential presence is checked");
    contains(&scope, "branch_from_claim", "server-minted branch claim is authoritative");
    contains(&scope, "ambiguous workspace owner", "ambiguous owners are rejected");
    contains(&scope, "billing payment posting requires a verified workspace scope", "missing scope fails closed");
    contains(&scope, "guest identities cannot post billing payments", "guest identities are denied");
    contains(&scope, "the caller does not have permission to post billing payments", "posting permission is enforced");
    contains(&confirm, "resolve_posting_context", "bank-confirmed allocations use the same posting scope");
    contains(&confirm, "commit_new_payment_allocation", "bank-confirmed allocations use the shared allocator");
    contains(&confirm, "link_existing_allocation", "existing evidence links use the shared allocator");
    contains(&confirm, "transaction::<Value, DecisionError, _>", "credit review stays transactional");
    contains(&manual, "FOR UPDATE", "invoice row is locked inside the transaction");
    absent(&handler, "return Ok(Json(existing));", "legacy reference lookup no longer returns blindly");
    absent(&handler, "values(&payment)", "manual handler no longer writes outside the posting service");
}

#[test]
fn manual_posting_is_atomic_idempotent_and_rejects_invalid_payloads() {
    let manual = read("botserver/crates/botbilling/src/payment_posting/manual.rs");
    let mod_file = read("botserver/crates/botbilling/src/payment_posting/mod.rs");
    let allocation = read("botserver/crates/botbilling/src/payment_posting/allocation.rs");
    let models = read("botserver/crates/botbilling/src/api_models.rs");

    contains(&manual, "conn.transaction::<BillingPayment, PostingError, _>", "payment posting is one transaction");
    contains(&manual, "billing_payment_operations", "operation key receipt is persisted");
    contains(&manual, "operation_key was already used for a different payment", "operation key reuse conflicts");
    contains(&manual, "payment reference was already used for a different payment", "reused external reference conflicts");
    contains(&manual, "existing.invoice_id == req.invoice_id", "reference replay must match the invoice");
    contains(&manual, "existing.amount == amount_bd", "reference replay must match the amount");
    contains(&manual, "same_currency(&existing.currency, &payment_currency)", "reference replay must match the currency");
    contains(&manual, "payment_status_is_settled", "reversed payments are not treated as settled");
    contains(&manual, "request_fingerprint", "request fingerprint detects changed reuse");
    contains(&manual, "commit_new_payment_allocation", "allocated payment uses shared posting service");
    contains(&manual, "currency does not match the invoice", "foreign currency is rejected");
    contains(&manual, "validate_invoice_for_posting", "void/ineligible invoices are rejected before insert");
    contains(&mod_file, "must be greater than zero", "zero and negative amounts are rejected");
    contains(&mod_file, "at most two decimal places", "non-exact amounts are rejected");
    contains(&allocation, "insert_allocation_row", "allocation audit is written in the same transaction");
    contains(&allocation, "old_amount_paid", "allocation stores old paid balance");
    contains(&allocation, "new_amount_due", "allocation stores new due balance");
    contains(&allocation, "invoice_status_allows_posting", "voided invoices are refused");
    contains(&allocation, "CurrencyMismatch", "currency mismatch is explicit");
    contains(&allocation, "Overpayment", "excess allocation is declined");
    contains(&allocation, "billing_invoices::updated_at.eq(invoice.updated_at)", "conditional revision check protects the commit");
    contains(&models, "pub operation_key: Option<String>", "manual request exposes the stable operation key");
    contains(&models, "pub expected_invoice_revision: Option<String>", "manual request accepts the stale revision");
    contains(&models, "pub currency: Option<String>", "manual request accepts the currency to validate");
    contains(&models, "alias = \"idempotency_key\"", "operation key accepts the idempotency alias");
    contains(&models, "alias = \"method\"", "payment form method field is accepted");
    contains(&models, "alias = \"reference\"", "payment form reference field is accepted");
}

#[test]
fn stuck_markers_are_not_left_in_the_posting_module() {
    let manual = read("botserver/crates/botbilling/src/payment_posting/manual.rs");
    absent(&manual, "CPU", "no placeholder markers");
    absent(&manual, "unwrap()", "no production unwrap");
    absent(&manual, ".expect(", "no production expect");
    absent(&manual, "panic!", "no production panic");
    let allocation = read("botserver/crates/botbilling/src/payment_posting/allocation.rs");
    absent(&allocation, "unwrap()", "no allocator unwrap");
    absent(&allocation, ".expect(", "no allocator expect");
    let reversal = read("botserver/crates/botbilling/src/payment_posting/reversal.rs");
    absent(&reversal, "unwrap()", "no reversal unwrap");
    absent(&reversal, ".expect(", "no reversal expect");
}

#[test]
fn linked_reversal_restores_balance_without_erasing_audit() {
    let reversal = read("botserver/crates/botbilling/src/payment_posting/reversal.rs");
    let routes = read("botserver/crates/botbilling/src/api/accept_quote.rs");
    let handler = read("botserver/crates/botbilling/src/api/reverse_payment.rs");
    contains(&reversal, "billing_payment_reversals", "reversal record is linked");
    contains(&reversal, "billing_payments::status.eq(\"reversed\")", "original payment is marked reversed");
    contains(&reversal, "billing_payments::refunded_at.eq(Some(now))", "reversed payment keeps refund evidence");
    contains(&reversal, "refund_amount", "refund amount is recorded");
    contains(&reversal, "UPDATE billing_payment_allocations SET status = 'reversed'", "allocation audit is preserved");
    contains(&reversal, "billing_invoices::amount_paid.eq(new_paid)", "invoice paid amount is restored");
    contains(&reversal, "billing_invoices::amount_due.eq(new_due)", "invoice due amount is restored");
    contains(&reversal, "operation_key was already used for a different reversal", "reversal retry is idempotent");
    contains(&reversal, "FOR UPDATE", "payment and invoice rows are locked");
    contains(&reversal, "partial reversals are not supported", "partial reversal fails closed");
    contains(&routes, "\"/api/billing/payments/:id/reverse\"", "reversal route is mounted");
    contains(&routes, "post(reverse_payment_with_trace)", "reversal uses POST");
    contains(&handler, "reverse_payment", "reversal handler is exported");
    contains(&handler, "resolve_posting_context", "reversal uses posting scope");
}

#[test]
fn migration_audits_duplicates_and_rolls_back_new_evidence_only() {
    let up = read("botserver/migrations/6.10.7-billing-payment-posting/up.sql");
    let down = read("botserver/migrations/6.10.7-billing-payment-posting/down.sql");
    let botschema = read("botschema/src/billing/integrity.rs");
    let schema = read("botserver/crates/botbilling/src/schema.rs");
    for needle in [
        "billing_payment_operations",
        "billing_payment_duplicate_audit",
        "payment_reference",
        "HAVING COUNT(*) > 1",
        "DO $$",
        "CREATE UNIQUE INDEX IF NOT EXISTS uq_billing_payments_reference_normalized",
        "uq_billing_payment_allocations_source",
        "uq_billing_payment_reversals_key",
    ] {
        contains(&up, needle, "payment posting migration evidence");
    }
    contains(&down, "DROP TABLE IF EXISTS billing_payment_operations", "operations roll back");
    contains(&down, "DROP TABLE IF EXISTS billing_payment_duplicate_audit", "audit roll back");
    contains(&down, "DROP INDEX IF EXISTS uq_billing_payments_reference_normalized", "reference index rolls back");
    absent(&down, "DROP TABLE billing_payments", "rollback preserves payments");
    absent(&down, "DROP TABLE billing_invoices", "rollback preserves invoices");
    contains(&botschema, "billing_payment_operations (branch_id, operation_key)", "botschema owns operations table");
    contains(&botschema, "billing_payment_duplicate_audit", "botschema owns duplicate audit table");
    contains(&schema, "billing_payment_operations", "botbilling re-exports the operations table");
    contains(&schema, "billing_payment_duplicate_audit", "botbilling re-exports the audit table");
}

#[test]
fn balance_panel_handles_stale_retries_reversal_and_all_locales() {
    let balance = read("botui/ui/suite/billing/billing-balance.js");
    let reversal = read("botui/ui/suite/billing/billing-reversal.js");
    let chat = read("botui/ui/suite/billing/billing-balance-chat.js");
    let html = read("botui/ui/suite/billing/billing.html");
    let form = read("botui/ui/suite/billing/partials/payment-form.html");
    let css = read("botui/ui/suite/billing/billing-balance.css");
    assert!(balance.lines().count() <= 450, "billing-balance.js stays below 450 lines");
    contains(&balance, "operation_key: state.operationKey", "balance panel sends the stable operation key");
    contains(&balance, "expected_invoice_revision: state.revision", "balance panel sends the revision");
    contains(&balance, "currency: state.invoice.currency", "balance panel sends the currency");
    contains(&balance, "response.status === 409", "stale or conflicting writes refresh the balance");
    contains(&balance, "Refreshed balance: {balance}", "stale message shows the refreshed amount");
    contains(&balance, "billing-reverse-payment", "payment history offers reversal");
    contains(&balance, "lines.id = \"billing-balance-lines\";", "existing line review marker preserved");
    contains(&balance, "state.items = Array.isArray(body.items) ? body.items : [];", "existing saved draft marker preserved");
    contains(&reversal, "/reverse", "reversal calls the linked reversal endpoint");
    contains(&reversal, "operation_key: keyFor(paymentId)", "reversal reuses its operation key on retry");
    contains(&reversal, "billing-reverse-stale", "reversal shows refreshed balance on stale write");
    contains(&reversal, "refreshedBalance()", "reversal reads the refreshed balance");
    contains(&chat, "window.GBEntityChat.attach(host", "chat handoff stays on the shared helper");
    contains(&html, "/suite/billing/billing-reversal.js", "reversal module is loaded");
    contains(&html, "/suite/billing/billing-balance-chat.js", "chat module is loaded");
    contains(&form, "name=\"operation_key\"", "payment form carries the operation key");
    contains(&form, "crypto.randomUUID", "payment form generates a stable key per form");
    contains(&css, "box-shadow: var(--id-focus)", "reversal button uses the focus token");
    contains(&css, "var(--id-", "styling uses identity tokens");
    let locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
    let keys = [
        "billing-allocate-stale =",
        "billing-reverse-payment =",
        "billing-reverse-confirm =",
        "billing-reverse-working =",
        "billing-reverse-reason =",
        "billing-reverse-done =",
        "billing-reverse-stale =",
        "billing-reverse-failed =",
    ];
    for locale in locales {
        let catalog = read(&format!("botlib/locales/{locale}/ui-business.ftl"));
        for key in keys {
            contains(&catalog, key, "payment allocation locale key");
        }
        contains(&catalog, "{balance}", "stale locale key carries the refreshed amount placeholder");
    }
    let en = read("botlib/locales/en/ui-business.ftl");
    contains(&en, "Refreshed balance: {balance}", "stale key carries the refreshed amount placeholder");
}
