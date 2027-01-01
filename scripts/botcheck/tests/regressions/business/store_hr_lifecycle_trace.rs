//! Offline Rust botcheck for the #4438 Store/HR remainder: POS lifecycle trace
//! with honest financial boundaries and the sale-through-hiring authorization
//! trace fixture. Source/fixture-only checks: no Node, server or browser.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => panic!("read {}: {error}", path.display()),
    }
}

fn require(haystack: &str, needle: &str, label: &str) {
    assert!(haystack.contains(needle), "missing {label}: {needle}");
}

#[test]
fn pos_lifecycle_records_local_actions_without_faking_posting() {
    let lifecycle = read("botserver/crates/botpos/src/lifecycle.rs");
    let routes = read("botserver/crates/botpos/src/routes.rs");
    let storage = read("botserver/crates/botpos/src/storage.rs");
    let migration = read("botserver/migrations/7.2.6-pos-lifecycle/up.sql");
    for needle in [
        "method_recorded_not_settled",
        "not_posted_billing_review_required",
        "not_integrated_no_fiscal_document",
        "local_only_not_posted_to_billing",
        "summary_only_no_bank_or_fiscal_posting",
        "pos_order_returns",
        "pos_order_reversals",
        "pos_shifts",
        "amount_paid",
        "shift_id",
    ] {
        require(&lifecycle, needle, "lifecycle source");
    }
    for route in [
        "/api/pos/orders/:id/lifecycle",
        "/api/pos/orders/:id/returns",
        "/api/pos/orders/:id/reversals",
        "/api/pos/shifts/close",
    ] {
        require(&routes, route, "POS lifecycle route");
    }
    for table in ["pos_order_returns", "pos_order_reversals", "pos_shifts"] {
        require(&storage, table, "lazy schema");
        require(&migration, table, "migration");
    }
    for forbidden in [
        "INSERT INTO banking_transactions",
        "UPDATE billing_invoices SET amount_paid",
        "unwrap()",
        "panic!",
        "#[allow",
    ] {
        assert!(
            !lifecycle.contains(forbidden),
            "lifecycle must not fake posting or use unsafe shortcut: {forbidden}"
        );
    }
}

#[test]
fn store_hr_authorization_trace_fixture_and_docs_stay_aligned() {
    let fixture = read("botui/ui/suite/tests/support/store_hr_authorization_trace_fixture.json");
    for needle in [
        "method_recorded_not_settled",
        "not_integrated_no_fiscal_document",
        "summary_only_no_bank_or_fiscal_posting",
        "hr.stage.advance",
        "directory_viewer",
        "Sample Product Analyst",
        "Complete onboarding checklist",
    ] {
        require(&fixture, needle, "Store/HR trace fixture");
    }
    let access = read("botserver/crates/bothr/src/access.rs");
    require(&access, "fn directory_permissions", "HR access helper");
    require(&access, "Err(StatusCode::FORBIDDEN)", "HR denial");
    require(&access, "/api/hr/onboarding", "HR onboarding authorization test");
    let routes = read("botserver/crates/bothr/src/routes.rs");
    require(
        &routes,
        ".route_layer(axum::middleware::from_fn(crate::access::require_hr_access))",
        "HR middleware",
    );
    let retail_doc = read("botbook/src/07-user-interface/apps/retail.md");
    let pos_doc = read("botbook/src/07-user-interface/apps/pos.md");
    let hr_doc = read("botbook/src/07-user-interface/apps/hr.md");
    require(&retail_doc, "POS and settlement boundary", "Retail docs");
    require(&pos_doc, "/api/pos/orders/:id/lifecycle", "POS docs");
    require(&hr_doc, "require_hr_access", "HR docs");
    let uat = read("UAT.md");
    require(
        &uat,
        "Store / HR lifecycle and authorization live UAT",
        "live UAT steps",
    );
}
