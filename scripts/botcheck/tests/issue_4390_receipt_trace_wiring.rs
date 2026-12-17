//! Offline Rust botcheck wiring/locale checks for #4390.

use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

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
fn receipt_trace_migration_audit_and_surfaces_are_wired() {
    let up = read("botserver/migrations/6.10.5-receipt-tracing/up.sql");
    for needle in [
        "billing_receipt_traces",
        "operation_id",
        "event_time",
        "actor",
        "source",
        "reason",
        "before_amount",
        "after_amount",
        "consent_connection_id",
        "import_run_id",
        "source_transaction_id",
        "reviewer_id",
        "reviewer_decision",
        "payment_id",
        "invoice_id",
        "erp_entry_id",
        "reversal_of_payment_id",
        "UNIQUE INDEX IF NOT EXISTS uq_billing_receipt_traces_operation",
        "billing_receipt_traces_append_only",
        "RAISE EXCEPTION 'billing_receipt_traces is append-only'",
    ] {
        contains(&up, needle, "receipt trace migration");
    }
    absent(&up, "INSERT INTO erp_financial", "no synthetic ERP entries in migration");
    let down = read("botserver/migrations/6.10.5-receipt-tracing/down.sql");
    contains(&down, "DROP TABLE IF EXISTS billing_receipt_traces", "trace rollback");
    contains(&down, "Confirmed billing payments", "rollback preserves financial records");

    let schema = read("botschema/src/billing/integrity.rs");
    contains(&schema, "billing_receipt_traces (id)", "trace table schema");
    let schema_reexport = read("botserver/crates/botbilling/src/schema.rs");
    contains(&schema_reexport, "billing_receipt_traces", "trace table re-export");

    let trace = read("botserver/crates/botbilling/src/receipt_trace.rs");
    for needle in [
        "ReceiptReferences",
        "ReceiptAuditEvent",
        "ReceiptAuditTrail",
        "ReceiptAmountState",
        "sanitize_reason",
        "operation_id",
        "ON CONFLICT (branch_id, operation_id) DO NOTHING",
        "Received",
        "Applied",
        "Outstanding",
        "Unresolved",
        "Reversed",
        "reversal_of_payment_id",
        "token",
        "secret",
    ] {
        contains(&trace, needle, "receipt trace module");
    }

    let confirm = read("botserver/crates/botbilling/src/credit_review/confirm.rs");
    contains(&confirm, "append_trace", "confirmation appends trace");
    contains(&confirm, "transaction::<Value, DecisionError, _>", "trace is in the confirmation transaction");
    contains(&confirm, "credit-review:{idempotency_key}", "confirmation operation id is idempotent");
    contains(&confirm, "unposted_unmapped", "confirmation reports unmapped ERP state");
    contains(&confirm, "queries::credit_trace_links", "confirmation uses source credit trace links");
    contains(&confirm, "import_run_id: import_run_id.as_deref()", "confirmation records source import run");
    absent(&confirm, "import_run_id: None", "confirmation never drops the import run");
    let decision = read("botserver/crates/botbilling/src/credit_review/decisions.rs");
    contains(&decision, "receipt.dismissed", "dismissal is audited");
    contains(&decision, "receipt.correction_resolved", "correction decision is audited");
    contains(&decision, "queries::credit_trace_links", "review decisions use source credit trace links");
    contains(&decision, "import_run_id: import_run_id.as_deref()", "review decisions record source import run");
    absent(&decision, "import_run_id: None", "review decisions never drop the import run");
    let model = read("botserver/crates/botbilling/src/credit_review/model.rs");
    contains(&model, "pub connection_id: Option<Uuid>", "credit row loads source connection");
    contains(&model, "pub import_run_id: Option<String>", "credit row loads source import run");
    let queries = read("botserver/crates/botbilling/src/credit_review/queries.rs");
    contains(&queries, "t.connection_id, t.import_run_id", "credit query selects source links");
    contains(&queries, "resolve_credit_trace_links", "credit links prefer source over latest consent");

    let payment_writes = read("botserver/crates/botbilling/src/api/record_payment.rs");
    contains(&payment_writes, "receipt.recorded", "manual payment is traced");
    contains(&payment_writes, "get_payment_trace", "payment trace endpoint exists");
    contains(&payment_writes, "unposted_unmapped", "payment trace reports unposted ERP");
    contains(&payment_writes, "\"import_run_id\": row.import_run_id", "payment trace exposes import run");
    contains(&payment_writes, "\"consent_connection_id\": row.consent_connection_id", "payment trace exposes consented connection");
    absent(&payment_writes, "import_run_id: None", "manual trace never hardcodes a missing import run");
    let trace_view = read("botserver/crates/botbilling/src/receipt_trace_view.rs");
    contains(&trace_view, "import_run_id: Option<String>", "trace view loads import run");
    contains(&trace_view, "consent_connection_id: Option<Uuid>", "trace view loads consented connection");
    contains(&trace_view, "account_masked: Option<String>", "trace view loads masked account");
    let routes = read("botserver/crates/botbilling/src/api/accept_quote.rs");
    contains(&routes, "/api/billing/payments/:id/trace", "payment trace route is mounted");
    contains(&routes, "reverse_payment_with_trace", "reversal route appends trace");
    let reversal = read("botserver/crates/botbilling/src/api/reverse_payment_trace.rs");
    contains(&reversal, "receipt.reversed", "reversal writes a trace event");
    contains(&reversal, "reversal_of_payment_id", "reversal links to its original payment");
    contains(&reversal, "import_run_id, account_masked", "reversal inherits source trace links");
    contains(&reversal, "prior.as_ref().and_then(|row| row.import_run_id.as_deref())", "reversal keeps the original import run");
    absent(&reversal, "import_run_id: None", "reversal never drops the import run");

    let journey = read("botserver/crates/botbilling/src/receipt_journey.rs");
    for needle in [
        "resolve_credit_trace_links",
        "sanitize_trace_reference",
        "sanitize_trace_reason",
        "classify_journey_stage",
        "journey_covers_reference_stages",
        "\"import_failed\"",
        "\"reconnect\"",
        "\"retry\"",
        "\"rollback\"",
    ] {
        contains(&journey, needle, "receipt journey module");
    }
    let lib = read("botserver/crates/botbilling/src/lib.rs");
    contains(&lib, "pub mod receipt_journey;", "receipt journey module is wired");

    let reports = read("botserver/crates/botanalytics/src/reports/billing_payments.rs");
    contains(&reports, "billing_receipt_traces", "analytics includes receipt trace");
    contains(&reports, "billing-receipt-received", "analytics labels received amount");
    contains(&reports, "billing-receipt-applied", "analytics labels applied amount");
    contains(&reports, "billing-receipt-outstanding", "analytics labels outstanding amount");
    contains(&reports, "billing-receipt-unresolved", "analytics labels unresolved amount");
    contains(&reports, "billing-receipt-reversed", "analytics labels reversed amount");
    contains(&reports, "data-reversal-of-payment-id", "analytics trace links reversals");
    contains(&reports, "billing_payment_reversals", "analytics reads linked reversals");
    contains(&reports, "billing_credit_discrepancies", "analytics reads unresolved corrections");
    contains(&reports, "UPPER(currency)", "analytics keeps original currency");
    contains(&reports, "billing-receipt-erp-unposted", "analytics reports unposted ERP");
    contains(&reports, "/api/reports/billing/receipts", "receipt report route");
    absent(&reports, "banking_transactions", "analytics never derives revenue from bank deposits");
    absent(&reports, "SUM(amount), 0) AS value FROM billing_payments\n         WHERE branch_id = $1 AND paid_at IS NOT NULL", "cross-currency ungrouped sum is gone");

    let erp = read("botserver/crates/boterp/src/handlers.rs");
    contains(&erp, "load_receipt_traces", "ERP loads receipt traces");
    contains(&erp, "billing_receipt_traces", "ERP reads the trace table");
    contains(&erp, "ErpProjectionState::UnpostedUnmapped", "ERP keeps unmapped explicit");
    contains(&erp, "projection_state", "ERP exposes projection state");
    contains(&erp, "synthetic_entries", "ERP reports no synthetic entries");
    contains(&erp, "get_receipts", "ERP receipts route handler");
    absent(&erp, "INSERT INTO erp_financial", "ERP never invents financial entries");
    let erp_routes = read("botserver/crates/boterp/src/routes.rs");
    contains(&erp_routes, "/api/erp/receipts", "ERP receipts route mounted");

    let lifecycle = read("botserver/crates/botintegrations/src/handlers_lifecycle.rs");
    contains(&lifecycle, "append_receipt_trace_events", "connection history includes receipt traces");
    let history = read("botserver/crates/botintegrations/src/receipt_history.rs");
    contains(&history, "billing_receipt_traces", "history reads trace table");
    contains(&history, "consent_connection_id = $4", "history is connection scoped");
    contains(&history, "sanitize_metadata", "history sanitizes trace metadata");
    let metadata = read("botserver/crates/botintegrations/src/metadata.rs");
    for key in ["receipt_id", "payment_id", "invoice_id", "operation_id", "projection_state"] {
        contains(&metadata, key, "metadata allowlist key");
    }

    let inventory = read("botserver/src/core/bot/endpoint_inventory.rs");
    contains(&inventory, "/api/billing/payments/:id/trace", "payment trace inventoried");
    let erp_inventory = read("botserver/src/core/bot/endpoint_inventory_editor_email.rs");
    contains(&erp_inventory, "/api/erp/receipts", "ERP receipts inventoried");
    let report_inventory = read("botserver/src/core/bot/endpoint_inventory_minutes/access_and_reporting.rs");
    contains(&report_inventory, "/api/reports/billing/receipts", "receipt report inventoried");

    let partial = read("botui/ui/suite/analytics/partials/reports-billing.html");
    contains(&partial, "/api/reports/billing/receipts", "analytics receipt trace card");
    contains(&partial, "billing-receipt-trace-title", "analytics receipt title key");
    contains(&partial, "billing-receipt-received", "analytics received key");
    contains(&partial, "billing-receipt-applied", "analytics applied key");
    contains(&partial, "billing-receipt-outstanding", "analytics outstanding key");
    contains(&partial, "billing-receipt-unresolved", "analytics unresolved key");
    contains(&partial, "billing-receipt-reversed", "analytics reversed key");
    contains(&partial, "role=\"status\"", "analytics trace status region");
    contains(&partial, "aria-live=\"polite\"", "analytics trace live region");
    let balance = read("botui/ui/suite/billing/billing-balance.js");
    contains(&balance, "billing-receipt-received", "balance uses received word");
    contains(&balance, "billing-receipt-outstanding", "balance uses outstanding word");
    contains(&balance, "billing-receipt-reversed", "balance uses reversed word");
    let credits = read("botui/ui/suite/billing/billing-credits.js");
    contains(&credits, "billing-receipt-erp-unposted", "credit review shows unposted ERP");
    contains(&credits, "billing-receipt-unresolved", "credit review shows unresolved word");
}

#[test]
fn receipt_trace_keys_cover_all_ten_locales() {
    let keys = [
        "billing-receipt-trace-title =",
        "billing-receipt-received =",
        "billing-receipt-applied =",
        "billing-receipt-outstanding =",
        "billing-receipt-unresolved =",
        "billing-receipt-reversed =",
        "billing-receipt-erp-unposted =",
        "billing-receipt-erp-posted =",
        "billing-receipt-erp-projection =",
        "billing-receipt-trace-empty =",
        "billing-receipt-event-time =",
        "billing-receipt-event =",
        "billing-receipt-source =",
        "billing-receipt-actor =",
        "billing-receipt-amount =",
        "billing-receipt-before-after =",
        "billing-receipt-reason =",
        "billing-receipt-summary =",
        "billing-receipt-trace-failed =",
        "billing-receipt-source-bank =",
        "billing-receipt-source-manual =",
        "billing-receipt-audit-badge =",
        "billing-receipt-summary-empty =",
    ];
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/ui-business.ftl"));
        for key in keys {
            contains(&catalog, key, &format!("{locale} receipt trace key"));
        }
    }
}
