//! Port of botui/ui/suite/tests/webtest-route-contract/20_criteria.js.

use super::route_harness::{walk, CATALOG_MOD, CI_WORKFLOW, FIND_API};
use super::support::{exists, line_count, read, require_text};

const CATALOG_TEST: &str =
    "botserver/src/core/bot/endpoint_inventory/endpoint_inventory_tests.rs";
const SERVER: &str = "botserver/src/main_module/server/run_axum_server.rs";
// The legacy Python guard was ported to the botcheck Rust tool; its checks and
// self-test contract are preserved there.
const GUARD: &str = "scripts/botcheck/src/bin/check-route-contract.rs";
const ROUTE_SUITE_DIR: &str = "botui/ui/suite/tests/webtest-route-contract";
const ROUTE_SUITE_ENTRY: &str = "botui/ui/suite/tests/webtest-route-contract.js";

#[test]
fn rust_contract_tests_exist_without_building_the_real_router() {
    let tests = read(CATALOG_TEST);
    let catalog = read(CATALOG_MOD);
    let server = read(SERVER);
    require_text(
        &tests,
        "fn documented_source_files_still_exist()",
        "source-pointer test missing",
    );
    require_text(
        &tests,
        "fn no_duplicate_method_and_path()",
        "duplicate catalog test missing",
    );
    require_text(&catalog, "mod route_contract_tests", "api_catalog status tests missing");
    require_text(
        &server,
        "pub async fn run_axum_server(",
        "real router builder missing",
    );
    assert!(
        !tests.contains("Router::new()") && !catalog.contains("Router::new()"),
        "a Router builder unexpectedly appears in the static contract tests"
    );
}

#[test]
fn guard_implements_missing_duplicate_and_style_checks() {
    let guard = read(GUARD);
    require_text(&guard, "no matching router registration", "missing-route check missing");
    require_text(&guard, "duplicate handler for", "duplicate-handler check missing");
    require_text(&guard, "param-style mismatch", "param-style check missing");
    require_text(&guard, "KNOWN_MISSING", "missing allowlist missing");
    require_text(&guard, "KNOWN_STYLE", "style allowlist missing");
    require_text(&guard, "KNOWN_DUPLICATES", "duplicate allowlist missing");
    require_text(&guard, "self-test: all 7 checks passed", "guard self-test missing");
}

#[test]
fn declared_gaps_are_filtered_from_api_find() {
    let find = read(FIND_API);
    require_text(
        &find,
        "EndpointStatus::NotImplemented",
        "501 status filter missing from discovery",
    );
    require_text(&find, "ep.is_available()", "availability filter missing from catalog");
    require_text(
        &find,
        "endpoint_status(c.method, &c.path)",
        "derived-command 501 filter missing",
    );
}

#[test]
fn ci_runs_route_guards_and_filtered_route_contract_tests() {
    let ci = read(CI_WORKFLOW);
    require_text(
        &ci,
        "--bin check-route-contract --self-test",
        "route contract guard self-test absent from CI",
    );
    require_text(
        &ci,
        "--bin check-route-contract",
        "route contract guard absent from CI",
    );
    require_text(
        &ci,
        "--bin check-sales-route-contract --self-test",
        "sales guard self-test absent from CI",
    );
    require_text(
        &ci,
        "--bin check-sales-route-contract --check",
        "sales guard absent from CI",
    );
    require_text(
        &ci,
        "run: cargo test -p botserver --bin botserver route_contract",
        "filtered route_contract command absent from CI",
    );
    require_text(
        &ci,
        "run: cargo test -p botserver --bin botserver",
        "binary test job absent from CI",
    );
}

#[test]
fn catalog_status_field_is_consumed_by_the_manifest_builder() {
    let catalog = read(CATALOG_MOD);
    let find = read(FIND_API);
    require_text(&catalog, "pub enum EndpointStatus", "status enum missing");
    require_text(
        &catalog,
        "pub struct CatalogEndpoint",
        "catalog entry wrapper missing",
    );
    require_text(&catalog, "fn from_endpoint(", "catalog status derivation missing");
    require_text(&catalog, "endpoint_status(", "endpoint status resolver missing");
    require_text(&find, "\"status\": ep.status", "manifest status field missing");
}

#[test]
fn route_contract_harness_is_read_only_and_small() {
    assert!(
        !exists(&format!("{ROUTE_SUITE_DIR}/baseline.json")),
        "harness owns a baseline file"
    );
    let mut files = vec![ROUTE_SUITE_ENTRY.to_string()];
    files.extend(walk(ROUTE_SUITE_DIR, ".js"));
    assert_eq!(files.len(), 6, "owned file count");
    let write_api = format!("write{}", "FileSync");
    let append_api = format!("append{}", "FileSync");
    for rel in &files {
        let text = read(rel);
        assert!(
            line_count(&text) < 450,
            "file over 450 lines: {rel}"
        );
        assert!(
            !text.contains(&write_api) && !text.contains(&append_api),
            "harness writes a file: {rel}"
        );
    }
}

#[test]
fn scanner_source_avoids_gbt_concatenation_and_i18n_attribute_selectors() {
    let gbt = format!("gb{}", "T(");
    let attr = format!("data-i18n{}", "=");
    let selector = format!("{attr}\"");
    for rel in walk(ROUTE_SUITE_DIR, ".js") {
        let text = read(&rel);
        assert!(
            !text.contains(&gbt),
            "gbT call in harness source: {rel}"
        );
        assert!(
            !text.contains(&selector),
            "literal i18n attribute selector in harness source: {rel}"
        );
    }
}
