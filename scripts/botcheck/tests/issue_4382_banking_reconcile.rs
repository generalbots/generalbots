//! Offline Rust botcheck regression for issue #4382.
//!
//! Verifies the shipped sources keep reconciliation totals derived from
//! persisted, validated links, read real statement rows inside the account's
//! reporting window, guard manual confirmation idempotently and render the
//! source reference/review reason in all ten locale catalogs.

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

fn section<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let start_at = source.find(start).unwrap_or_else(|| panic!("missing section start {start}"));
    let rest = &source[start_at..];
    let end_at = rest.find(end).unwrap_or_else(|| panic!("missing section end {end}"));
    &rest[..end_at]
}

#[test]
fn reconcile_run_reads_real_statement_rows_in_the_reporting_window() {
    let store = read("botserver/crates/botbanking/src/reconcile_store.rs");
    for needle in [
        "reporting_window",
        "FROM banking_accounts",
        "timezone",
        "FROM banking_transactions",
        "AND ($2::uuid IS NULL OR account_id = $2)",
        "AND ($3::text IS NULL OR UPPER(TRIM(currency)) = $3)",
        "AND ($4::timestamptz IS NULL OR booked_at >= $4)",
        "AND ($5::timestamptz IS NULL OR booked_at < $5)",
        "LOWER(TRIM(side)) IN ('bank', 'platform')",
        "status_is_eligible",
        "TRUE, FALSE, 'verified'",
        "verified: true",
        "synthetic: false",
        "confirmed_amount, suggested_amount, unmatched_amount, error_reason",
        "summarize_verified",
        "suggest_matches",
    ] {
        contains(&store, needle, "verified reconciliation storage");
    }
    let evidence = read("botserver/crates/botbanking/src/reconcile_evidence.rs");
    for needle in [
        "reporting_window",
        "Start-inclusive",
        "end-exclusive",
        "validate_match_pair",
        "summarize_verified",
        "suggest_matches",
        "wrong_scope",
        "wrong_side",
        "currency_mismatch",
        "ineligible_status",
        "reference_mismatch",
        "counterparty_mismatch",
        "exact_reference",
        "review_equal_amount",
        "suggested_rows",
        "invalid_reporting_timezone",
    ] {
        contains(&evidence, needle, "validated reconciliation evidence");
    }
}

#[test]
fn reconcile_handler_counts_validated_links_and_records_failures() {
    let handlers = read("botserver/crates/botbanking/src/handlers.rs");
    absent(&handlers, "0.92", "fixed percentage reconciliation count");
    for needle in [
        "banking_reconcile_matches",
        "banking_reconcile_results",
        "validate_match_pair",
        "status = 'failed'",
        "error_reason",
        "finish_reconcile_failure",
        "pub verified: bool",
    ] {
        contains(&handlers, needle, "verified reconciliation handler");
    }
    let pairs = section(&handlers, "pub async fn list_reconcile_pairs", "pub async fn list_manual_matches");
    contains(&pairs, "load_entries", "pairs view reads real transactions");
    contains(&pairs, "\"transaction_id\": row.id", "pairs expose underlying transaction ids");
    contains(&pairs, "external_reference", "pairs expose source reference");
    contains(&pairs, "suggested_amount", "pairs distinguish suggested amounts");
    contains(&pairs, "confirmed_amount", "pairs distinguish confirmed amounts");
    contains(&pairs, "unmatched_amount", "pairs distinguish unmatched amounts");
    absent(&pairs, "banking_reconcile_results", "summary rows are never returned as candidates");
    absent(&pairs, "Reconciliation {}", "old synthetic summary items are gone");
}

#[test]
fn manual_confirmation_revalidates_and_is_idempotent_under_concurrency() {
    let handlers = read("botserver/crates/botbanking/src/handlers.rs");
    let manual = section(&handlers, "pub async fn manual_match", "pub async fn sync_platform");
    for needle in [
        "conn.transaction",
        "FROM banking_transactions",
        "WHERE id IN ($1, $2)",
        "FOR UPDATE",
        "wrong_scope",
        "wrong_side",
        "validate_match_pair",
        "already-consumed",
        "FROM banking_reconcile_matches",
        "ON CONFLICT DO NOTHING",
        "'confirmed'",
        "match_recorded",
    ] {
        contains(&manual, needle, "validated manual confirmation");
    }
    absent(&manual, "billing_invoices", "invoice balances are never touched");
    absent(&manual, "billing_payments", "invoice payments stay separate from platform links");
    let migration = read("botserver/migrations/6.10.3-banking-billing-integrity/up.sql");
    for column in [
        "verified BOOLEAN",
        "synthetic BOOLEAN",
        "run_kind VARCHAR(30)",
        "window_start TIMESTAMPTZ",
        "window_end TIMESTAMPTZ",
        "confirmed_amount NUMERIC",
        "suggested_amount NUMERIC",
        "unmatched_amount NUMERIC",
        "error_reason TEXT",
        "uq_banking_reconcile_matches_bank",
        "uq_banking_reconcile_matches_platform",
    ] {
        contains(&migration, column, "reconciliation integrity migration");
    }
    let down = read("botserver/migrations/6.10.3-banking-billing-integrity/down.sql");
    contains(&down, "DROP INDEX IF EXISTS uq_banking_reconcile_matches_platform", "rollback drops match guard");
}

#[test]
fn comparison_rows_show_reference_and_review_reason_in_all_locales() {
    let pairs = read("botui/ui/suite/banking/modules/03_platforms_reconcile.js");
    let compare = read("botui/ui/suite/banking/modules/06_reconcile_compare.js");
    let css = read("botui/ui/suite/banking/banking.css");
    let html = read("botui/ui/suite/banking/banking.html");
    for needle in [
        "reconcileCounts",
        "external_reference",
        "match_reason",
        "review_required",
        "banking-compare-reference",
        "banking-compare-reason",
        "banking-review-required",
    ] {
        contains(&pairs, needle, "pairs view shows source reference and review reason");
    }
    for needle in [
        "external_reference",
        "review_required",
        "banking-compare-reference",
        "banking-compare-reason",
        "banking-review-required",
        "banking-reason-exact-reference",
        "banking-reason-review-equal-amount",
        "banking-compare-already-matched",
        "banking-compare-missing",
    ] {
        contains(&compare, needle, "comparison surface shows source reference and reason");
    }
    contains(&css, ".reconcile-compare-head button:focus-visible", "compare buttons have keyboard focus");
    contains(&css, "box-shadow:var(--id-focus)", "keyboard focus uses the identity token");
    contains(&html, "id=\"reconcile-compare-status\" role=\"status\" aria-live=\"polite\"", "updates are announced");
    let keys = [
        "banking-compare-reference =",
        "banking-compare-reason =",
        "banking-review-required =",
        "banking-compare-confirmed-state =",
        "banking-reason-exact-reference =",
        "banking-reason-review-equal-amount =",
        "banking-reason-multiple-candidates =",
        "banking-compare-already-matched =",
        "banking-compare-missing =",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = read(&format!("botlib/locales/{locale}/ui-app-workflows.ftl"));
        for key in keys {
            contains(&catalog, &format!("\n{key} "), "banking reconciliation locale key");
        }
    }
}
