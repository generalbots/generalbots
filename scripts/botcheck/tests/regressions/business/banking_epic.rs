//! Offline Rust botcheck regression for epic #4380.
//!
//! Covers the cross-cutting invariants that tie the Banking Integrations
//! category, read-only consent, retry-safe imports, verified reconciliation
//! evidence, explicit Billing credit review and receipt reporting together.
//! No Node, browser, database or live provider is used here.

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
fn offline_banking_and_billing_modules_are_wired_into_their_crates() {
    contains(
        &read("botserver/crates/botbanking/src/lib.rs"),
        "pub mod feed_core;",
        "banking feed ingestion module is declared",
    );
    contains(
        &read("botserver/crates/botanalytics/src/reports/mod.rs"),
        "pub mod receipt_core;",
        "analytics receipt reporting module is declared",
    );
    contains(
        &read("botserver/crates/boterp/src/lib.rs"),
        "pub mod receipt_mapping;",
        "ERP receipt mapping module is declared",
    );
    contains(
        &read("botserver/crates/botintegrations/src/lib.rs"),
        "pub mod banking_core;",
        "banking consent rules module is declared",
    );
    contains(
        &read("botserver/crates/botbilling/src/lib.rs"),
        "pub mod credit_review;",
        "billing credit review module is declared",
    );
    let inventory = read("botserver/src/core/bot/endpoint_inventory.rs");
    for route in [
        "/integration-connections/:connection_id/banking/consent",
        "/integration-connections/:connection_id/banking/renew",
        "/integration-connections/:connection_id/banking/revoke",
    ] {
        contains(&inventory, route, "banking consent route is inventoried");
    }
}

#[test]
fn banking_category_is_read_only_and_reuses_one_provider_identity() {
    let catalog = read("botserver/src/apps/integration_catalog/providers/banking.rs");
    for provider in ["wise", "pluggy", "plaid", "truelayer"] {
        contains(&catalog, &format!("\"{provider}\""), "banking provider entry");
    }
    contains(&catalog, "Category::Banking", "providers use the Banking category");
    contains(
        &catalog,
        "actions: BANKING_FEED_ACTIONS",
        "banking providers advertise only read-only feed actions",
    );
    let actions = read("botserver/src/apps/integration_catalog/actions/transactions.rs");
    contains(&actions, "BANKING_FEED_ACTIONS", "read-only feed action profile exists");
    absent(&actions, "banking_feed_actions", "no duplicate action profile");

    let finance = read("botserver/src/apps/integration_catalog/providers/finance.rs");
    absent(&finance, "\"wise\"", "Wise is not duplicated under Finance");
    contains(
        &read("botui/ui/suite/integrations/modules/01_state.js"),
        "\"banking\"",
        "client category order includes banking",
    );
    contains(
        &read("botui/ui/suite/integrations/modules/02_source_kind.js"),
        "bankingConnectionMeta",
        "connected rows expose consent and verified sync metadata",
    );
    contains(
        &read("botui/ui/suite/integrations/modules/03_details_fields.js"),
        "renderBankingSection",
        "provider detail shows read-only capabilities",
    );
}

#[test]
fn banking_ui_strings_exist_in_all_ten_locale_catalogs() {
    let keys = [
        "integrations-category-banking =",
        "integrations-banking-profile-title =",
        "integrations-banking-read-only =",
        "integrations-banking-location =",
        "integrations-banking-account-types =",
        "integrations-banking-permissions =",
        "integrations-banking-not-specified =",
        "integrations-banking-no-permissions =",
        "integrations-banking-safety-note =",
        "integrations-banking-unavailable =",
        "integrations-banking-masked-accounts =",
        "integrations-banking-consent-status =",
        "integrations-banking-last-verified =",
        "integrations-banking-never-verified =",
        "integrations-banking-no-account =",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/integrations.ftl"));
        for key in keys {
            contains(&catalog, key, "banking integrations locale key");
        }
        contains(&catalog, "{ $status }", "consent status placeholder retained");
        contains(&catalog, "{ $when }", "verified sync placeholder retained");
    }
}

#[test]
fn consent_is_workspace_bound_read_only_and_revocable() {
    let rules = read("botserver/crates/botintegrations/src/banking_core.rs");
    contains(&rules, "validate_read_only_scopes", "read-only scope validation");
    contains(&rules, "action_allowed_for_feed", "feed dispatch action guard");
    contains(&rules, "AccountExpansionDenied", "reauthorization cannot widen account grants");
    contains(&rules, "CallbackReused", "callback state is single use");
    contains(&rules, "CallbackExpired", "callback state expires");
    contains(&rules, "authorize_use", "binding and consent are checked per use");
    contains(&rules, "authorize_account", "account membership is checked per use");

    let persistence = read("botserver/crates/botintegrations/src/banking.rs");
    contains(&persistence, "banking_consents", "consent persistence table");
    contains(&persistence, "owner_user_id = $4", "consent reads are owner scoped");
    contains(&persistence, "public_consent_view", "public consent metadata is masked");
    contains(&persistence, "authorize_provider_action", "dispatch guard is enforced");

    let routes = read("botserver/crates/botintegrations/src/routes.rs");
    contains(&routes, "banking/consent", "consent route mounted");
    contains(&routes, "banking/renew", "renew route mounted");
    contains(&routes, "banking/revoke", "revoke route mounted");
}

#[test]
fn sync_results_report_only_verified_imports() {
    let decision = read("botserver/crates/botbanking/src/bank_feed.rs");
    contains(&decision, "if attempt.interrupted || !attempt.complete_response", "incomplete pages never succeed");
    contains(&decision, "if !attempt.durable_import", "durable import is required");
    contains(&decision, "NeverSynced", "never-synced state exists");
    contains(&decision, "Disconnected", "disconnected state exists");
    contains(&decision, "Unsupported", "unsupported state exists");

    let sync = read("botserver/crates/botbanking/src/accounts_pix/sync_accounts.rs");
    contains(&sync, "account_sync_decision", "account sync uses the truthful decision");
    contains(&sync, "last_verified_sync_at = $1", "verified success advances separately");
    contains(&sync, "SET last_sync_attempt_at = $1, last_sync_outcome = $2", "failed attempt leaves verified data");

    let platform = read("botserver/crates/botbanking/src/handlers.rs");
    contains(&platform, "no bank connector is configured", "platform sync reports the missing connector");
    absent(&platform, "last_sync = NOW()", "platform sync does not stamp local success");
}

#[test]
fn reconciliation_and_feed_importer_keep_verified_evidence() {
    let evidence = read("botserver/crates/botbanking/src/reconcile_evidence.rs");
    contains(&evidence, "validate_match_pair", "pairs are validated");
    contains(&evidence, "currency_mismatch", "currency must match");
    contains(&evidence, "wrong_scope", "branch must match");
    contains(&evidence, "ineligible_status", "pending rows are excluded");
    contains(&evidence, "summarize_verified", "totals come from validated links");
    let handlers = read("botserver/crates/botbanking/src/handlers.rs");
    absent(&handlers, "0.92", "fixed percentage reconciliation count is gone");
    contains(&handlers, "banking_reconcile_matches", "reconcile counts persisted links");

    let feed = read("botserver/crates/botbanking/src/feed_core.rs");
    contains(&feed, "pub fn commit(self, ledger: &mut FeedLedger, consent_active: bool)", "pages commit atomically");
    contains(&feed, "if !consent_active", "revoked consent blocks commit and checkpoint");
    contains(&feed, "ledger.committed_runs", "replayed run is idempotent");
    contains(&feed, "quarantine.push", "unidentified rows are quarantined");
    contains(&feed, "correction_review_required = true", "confirmed credit correction opens review");
    contains(&feed, "last_success_run", "checkpoint advances only on verified commit");
}

#[test]
fn credit_review_is_explicit_atomic_and_retains_corrections() {
    let rules = read("botserver/crates/botbilling/src/receipt_core.rs");
    contains(&rules, "suggest_credits", "posted credits are suggested for review");
    contains(&rules, "preview_allocation", "preview does not mutate");
    contains(&rules, "pub fn decide(", "only explicit decisions mutate");
    contains(&rules, "LinkExistingEvidence", "existing payment evidence links without a second posting");
    contains(&rules, "IdempotencyConflict", "idempotency key reuse is checked");
    contains(&rules, "record_credit_correction", "bank corrections retain original evidence");

    let confirm = read("botserver/crates/botbilling/src/credit_review/confirm.rs");
    contains(&confirm, "transaction::<Value, DecisionError, _>", "confirmation runs in one transaction");
    contains(&confirm, "stored_response", "retries return the stored response");
    contains(&confirm, "AlreadyAllocated", "same credit cannot be allocated twice");
    contains(&confirm, "billing_payment_allocations", "allocation audit is persisted");
    let queries = read("botserver/crates/botbilling/src/credit_review/queries.rs");
    contains(&queries, "FOR UPDATE", "invoice and credit rows are locked");
    let routes = read("botserver/crates/botbilling/src/api/accept_quote.rs");
    contains(
        &routes,
        "configure_credit_review_routes()",
        "credit review routes are mounted",
    );

    let ui = read("botui/ui/suite/billing/billing-credits.js");
    contains(&ui, "role", "credit review announces status");
    contains(&ui, "aria-live", "credit review live region exists");
    contains(&ui, "billing-credit-confirm", "confirm action is explicit in the UI");
}

#[test]
fn reporting_and_erp_keep_deposits_separate_from_confirmed_receipts() {
    let analytics = read("botserver/crates/botanalytics/src/reports/receipt_core.rs");
    contains(&analytics, "pub fn summarize_facts", "receipt summaries are derived from facts");
    contains(&analytics, "ConfirmedPayment", "confirmed payments are the collection source");
    contains(&analytics, "BankDeposit", "bank deposits are explicit non-revenue facts");
    contains(&analytics, "seen_payment_ids", "replayed payment facts are deduplicated");
    contains(&analytics, "applied_minor = summary.received_minor - summary.reversed_minor", "linked reversals reduce applied totals");

    let erp = read("botserver/crates/boterp/src/receipt_mapping.rs");
    contains(&erp, "UnpostedUnmapped", "unmapped receipts remain explicitly unposted");
    contains(&erp, "validate_trace", "trace validation never invents a mapping");
    contains(&erp, "projection_state", "projection state is explicit");

    let migration = read("botserver/migrations/6.10.3-banking-billing-integrity/up.sql");
    for table in [
        "billing_invoice_operations",
        "billing_payment_allocations",
        "billing_payment_reversals",
    ] {
        contains(&migration, table, "billing integrity table");
    }
    let down = read("botserver/migrations/6.10.3-banking-billing-integrity/down.sql");
    contains(&down, "DROP TABLE IF EXISTS billing_payment_allocations", "integrity migration rolls back");
    let review_up = read("botserver/migrations/6.10.4-billing-credit-review/up.sql");
    for table in ["billing_credit_reviews", "billing_credit_discrepancies"] {
        contains(&review_up, table, "credit review table");
    }
    let review_down = read("botserver/migrations/6.10.4-billing-credit-review/down.sql");
    contains(&review_down, "DROP TABLE IF EXISTS billing_credit_reviews", "credit review migration rolls back");
}
