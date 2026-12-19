//! Offline Rust regression checks for #4225: typed seller/customer scope,
//! reconciliation persistence, per-installation feature switch and localized
//! ownership report UI.
//!
//! These inspect the shipped source files only; no database, browser, Node or
//! Python process is started.

use std::fs;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "missing {label}: {needle}");
}

#[test]
fn shared_commercial_context_is_wired_into_cloud_products_and_xrm() {
    let billing = read("botserver/crates/botbilling/src/commercial_resolver.rs");
    contains(&billing, "pub fn resolve_commercial_context", "shared resolver");
    contains(&billing, "saas_customer_service_bindings", "fresh binding lookup");
    contains(&billing, "saas_provider_grants", "fresh grant lookup");
    contains(&billing, "user_organizations", "fresh membership lookup");
    assert!(!billing.contains("lower(u.email) = lower("), "seller is never inferred from email");

    let cloud_scope = read("botserver/crates/botcloud/src/commercial_scope.rs");
    contains(&cloud_scope, "resolve_commercial_context", "cloud resolves shared context");
    contains(&cloud_scope, "ensure_multi_seller_gate", "seller writes pass live gate");
    let offers_api = read("botserver/crates/botcloud/src/api/saas_provider_offers.rs");
    contains(&offers_api, "ensure_multi_seller_gate", "provider offer writes pass the live gate");
    contains(&cloud_scope, "set_config($1, $2, true)", "transaction-local row policy context");
    contains(&cloud_scope, "clear_pooled_scope_state", "pooled state is cleared");
    let cloud_records = read("botserver/crates/botcloud/src/commercial_record_scope.rs");
    for token in [
        "list_scoped_record_ids",
        "count_scoped_records",
        "search_scoped_record_ids",
        "export_scoped_records",
        "bulk_archive_scoped_records",
        "detail_scoped_record",
        "mutate_scoped_record",
        "authorize_scoped_notification",
        "authorize_scoped_job_or_event",
    ] {
        contains(&cloud_records, &format!("pub fn {token}"), "scoped operation");
    }

    let products = read("botserver/crates/botproducts/src/commercial_scope.rs");
    contains(&products, "resolve_commercial_context", "Products uses shared context");
    contains(&products, "CommercialContext", "Products typed context");
    let product_handler = read("botserver/crates/botproducts/src/create_product.rs");
    contains(&product_handler, "resolve_product_context", "Products listing resolves context");

    let xrm = read("botserver/crates/botxrm/src/commercial_scope.rs");
    contains(&xrm, "resolve_commercial_context", "XRM uses shared context");
    contains(&xrm, "CommercialContext", "XRM typed context");
    contains(&xrm, "authorize_xrm_branch", "XRM branch guard");
    let xrm_scope = read("botserver/crates/botxrm/src/scope.rs");
    contains(&xrm_scope, "authorize_xrm_branch", "XRM branch scope invokes commercial guard");
}

#[test]
fn reconciliation_review_queue_and_feature_switch_routes_are_mounted() {
    let api = read("botserver/crates/botcloud/src/api/mod.rs");
    for route in [
        "/api/cloud/commercial/records/:record_type",
        "/api/cloud/commercial/records/:record_type/count",
        "/api/cloud/commercial/records/:record_type/search",
        "/api/cloud/commercial/records/:record_type/export",
        "/api/cloud/commercial/records/:record_type/bulk-archive",
        "/api/cloud/commercial/records/:record_type/jobs",
        "/api/cloud/commercial/records/:record_type/events",
        "/api/cloud/commercial/records/:record_type/notifications",
        "/api/cloud/commercial/records/:record_type/detail/:record_id",
        "/api/cloud/commercial/records/:record_type/mutate/:record_id",
        "/api/cloud/admin/installations/:installation_id/ownership-summary",
        "/api/cloud/admin/installations/:installation_id/reconciliation/dry-run",
        "/api/cloud/admin/installations/:installation_id/reconciliation/apply",
        "/api/cloud/admin/installations/:installation_id/review-queue",
        "/api/cloud/admin/installations/:installation_id/feature-switch",
        "saas_reconciliation_api",
    ] {
        contains(&api, route, "mounted commercial route");
    }
    let store = read("botserver/crates/botcloud/src/saas_reconciliation_store.rs");
    for token in [
        "INSERT INTO saas_reconciliation_runs",
        "UPDATE saas_reconciliation_runs SET status",
        "INSERT INTO saas_commercial_record_links",
        "ON CONFLICT (record_type, record_id)",
        "COALESCE(saas_commercial_record_links.legal_issuer_org_id",
        "INSERT INTO saas_reconciliation_quarantine",
        "saas_legacy_owner_mappings",
        "can_enable_multi_seller_counts",
    ] {
        contains(&store, token, "reconciliation persistence token");
    }
    let admin = read("botserver/crates/botcloud/src/saas_ownership_admin.rs");
    for token in [
        "UPDATE saas_installations SET multi_seller_enabled",
        "feature_switch_transition",
        "validate_multi_seller_constraints",
        "load_review_queue",
        "resolve_review_item",
        "upsert_legacy_owner_mapping",
    ] {
        contains(&admin, token, "ownership admin token");
    }
    let migration = read("botserver/migrations/6.10.10-commercial-scope-policies/up.sql");
    contains(&migration, "ENABLE ROW LEVEL SECURITY", "row policies enabled");
    contains(&migration, "current_setting('gb.commercial.installation_id', true)", "row policy context");
}

#[test]
fn ownership_report_ui_is_accessible_localized_and_wired() {
    let dashboard = read("botui/ui/cloud/dashboard.html");
    for token in [
        "class=\"scope-report\"",
        "data-i18n=\"cloud-ownership-check\"",
        "hx-get=\"/cloud/partials/admin/ownership-summary\"",
        "hx-target=\"#scope-counts\"",
        "hx-sync=\"this:replace\"",
        "role=\"status\" aria-live=\"polite\"",
        "/cloud/css/cloud-ownership-report.css",
        "/cloud/js/cloud-ownership-report.js",
    ] {
        contains(&dashboard, token, "dashboard ownership report");
    }
    let cloud_ui = read("botserver/crates/botcloud/src/cloud_ui.rs");
    contains(&cloud_ui, "/cloud/partials/admin/ownership-summary", "partial route mounted");
    let partial = read("botserver/crates/botcloud/src/ownership_summary.rs");
    contains(&partial, "render_ownership_summary", "partial renderer");
    contains(&partial, "is_super_admin", "partial is permission checked");
    let html = read("botui/ui/cloud/partials/admin/ownership-summary.html");
    contains(&html, "role=\"status\" aria-live=\"polite\"", "fragment live region");
    contains(&html, "data-i18n=\"cloud-ownership-providers\"", "fragment localized label");
    let css = read("botui/ui/cloud/css/cloud-ownership-report.css");
    for token in [
        "min-block-size: 44px",
        "min-inline-size: 44px",
        ":focus-visible",
        "box-shadow: var(--id-focus)",
        "var(--id-surface-solid)",
        "var(--id-line)",
        "grid-template-columns: repeat(auto-fit, minmax(min(100%, 12rem), 1fr))",
        "@media (max-width: 22.5rem)",
        "@media (prefers-reduced-motion: reduce)",
    ] {
        contains(&css, token, "ownership report CSS contract");
    }
    let js = read("botui/ui/cloud/js/cloud-ownership-report.js");
    for token in [
        "role='status'",
        "aria-live='polite'",
        "aria-busy",
        "restoreFocus",
        "cloud-ownership-refreshed",
        "initOwnershipReport",
    ] {
        contains(&js, token, "ownership report controller");
    }
    let locales = ["en", "pt-BR", "de", "es", "fr", "it", "ja", "ko", "ru", "zh-CN"];
    for locale in locales {
        let path = format!("botlib/locales/{locale}/cloud-bots.ftl");
        let catalog = read(&path);
        for key in [
            "cloud-ownership-check",
            "cloud-refresh-check",
            "cloud-ownership-counts-label",
            "cloud-ownership-providers",
            "cloud-ownership-accounts",
            "cloud-ownership-bindings",
            "cloud-ownership-links",
            "cloud-ownership-mappings",
            "cloud-ownership-quarantined",
            "cloud-ownership-multi-seller",
            "cloud-ownership-enabled",
            "cloud-ownership-disabled",
            "cloud-ownership-refreshed",
            "cloud-ownership-error",
            "cloud-ownership-forbidden",
        ] {
            contains(&catalog, &format!("{key} = "), "localized ownership key");
        }
    }
}

#[test]
fn provider_finance_role_cannot_read_customer_documents_and_botbook_documents_rollback() {
    let model = read("botserver/crates/botcloud/src/provider_workspace/model.rs");
    contains(&model, "documents: role == ProviderRole::Admin,", "finance billing role denied documents");
    assert!(!model.contains("documents: matches!(role, ProviderRole::Admin | ProviderRole::Finance)"));
    let provider_tests = read("botserver/crates/botcloud/src/provider_workspace/tests.rs");
    contains(&provider_tests, "finance_billing_role_cannot_read_customer_documents_or_conversations", "finance regression test");
    let page = read("botbook/src/10-configuration-deployment/cloud-multi-seller-scope.md");
    for token in [
        "multi_seller_enabled",
        "feature-switch",
        "review-queue",
        "legal_issuer_org_id",
        "Historic invoices retain the legal issuer",
        "44 px",
        "ten locale catalogs",
    ] {
        contains(&page, token, "BotBook page");
    }
}

#[test]
fn redacted_report_fixture_keeps_only_aggregate_counts() {
    let fixture = read("scripts/botcheck/tests/fixtures/issue_4225_redacted_report.json");
    for token in [
        "\"read_only\": true",
        "\"redacted\": true",
        "\"quarantined_rows\": 2",
        "\"amount_minor\": 5000",
        "missing_branch",
        "ambiguous_contact",
    ] {
        contains(&fixture, token, "redacted fixture aggregate");
    }
    for leaked in ["@", "customer_name", "source_id", "billing_invoices", "assignments", "quarantine\":"] {
        assert!(!fixture.contains(leaked), "redacted fixture leaked {leaked}");
    }
}
