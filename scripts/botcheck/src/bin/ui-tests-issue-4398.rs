//! Offline regression checks for #4398: service type/rate persistence,
//! type filtering and localized service rows.
//!
//! Run: cargo test --manifest-path scripts/botcheck/Cargo.toml --bin ui-tests-issue-4398

use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

const LOCALES: &[&str] = &["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

const UI_KEYS: &[&str] = &[
    "products-service-saved",
    "products-service-save-failed",
    "products-service-recurring-note",
    "products-rate-hourly-suffix",
];

const ERROR_KEYS: &[&str] = &[
    "error-service-name-required",
    "error-service-invalid-type",
    "error-service-conflicting-rates",
    "error-service-invalid-rate",
    "error-service-invalid-hours",
    "error-service-invalid-billing-cycle",
    "error-service-invalid-trial-days",
];

fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        let parent = current.parent().map(Path::to_path_buf);
        match parent {
            Some(path) => current = path,
            None => return PathBuf::from("."),
        }
    }
}

fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "{}: {error}", path.display());
            String::new()
        }
    }
}

fn require(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

fn reject(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: unexpected {needle:?}");
}

fn require_match(text: &str, pattern: &str, label: &str) {
    match Regex::new(pattern) {
        Ok(rx) => assert!(rx.is_match(text), "{label}: missing /{pattern}/"),
        Err(error) => assert!(false, "bad regex {pattern}: {error}"),
    }
}

fn require_before(text: &str, first: &str, second: &str, label: &str) {
    let first_at = match text.find(first) {
        Some(index) => index,
        None => {
            assert!(false, "{label}: missing {first:?}");
            return;
        }
    };
    let second_at = match text.find(second) {
        Some(index) => index,
        None => {
            assert!(false, "{label}: missing {second:?}");
            return;
        }
    };
    assert!(first_at < second_at, "{label}: expected {first:?} before {second:?}");
}

fn locale_has(locale: &str, file: &str, key: &str) -> bool {
    let source = read(&format!("botlib/locales/{locale}/{file}"));
    for line in source.lines() {
        if let Some((name, value)) = line.split_once('=') {
            if name.trim() == key && !value.trim().is_empty() {
                return true;
            }
        }
    }
    false
}

#[test]
fn edge_4398_form_sends_one_numeric_rate_and_keeps_errors() {
    let form = read("botui/ui/suite/products/partials/service-form.html");
    require(&form, "data-service-form=\"true\"", "#4398 form scope");
    require(
        &form,
        "hx-on::config-request=\"window.productsPrepareServiceRequest(event)\"",
        "#4398 request shaping hook",
    );
    require(
        &form,
        "hx-on::after-request=\"window.productsHandleServiceResponse(event)\"",
        "#4398 response hook",
    );
    require(&form, "data-products-form-error", "#4398 inline form error");
    require_match(
        &form,
        r##"function\s+findServiceForm\s*\([^)]*\)\s*\{[^}]*closest\(\s*["']form\[data-service-form\]["']\s*\)"##,
        "#4398 scoped form lookup",
    );
    require_match(
        &form,
        r"function\s+updatePricingFields[\s\S]{0,1800}form\.querySelector\(",
        "#4398 pricing updates scoped to form",
    );
    reject(
        &form,
        "document.querySelector('select[name=\"unit\"]')",
        "#4398 global unit lookup",
    );
    require(&form, "delete params.billing_type;", "#4398 drops legacy key");
    require(
        &form,
        "detail.headers[\"X-Locale\"] = locale;",
        "#4398 request carries current locale",
    );
    require(
        &form,
        "delete params.hourly_rate;\n        delete params.fixed_price;",
        "#4398 clears stale rate keys",
    );
    require(&form, "params.service_type = serviceType;", "#4398 selected type");
    require(&form, "params.hourly_rate = amount;", "#4398 hourly payload");
    require(&form, "params.fixed_price = amount;", "#4398 fixed payload");
    require(&form, "if (priceInput) priceInput.name = \"price\";", "#4398 resets rate input before pruning");
    require(&form, "priceInput.name = \"hourly_rate\";", "#4398 hourly input name");
    require(&form, "priceInput.name = \"fixed_price\";", "#4398 fixed input name");
    require(
        &form,
        "if (typeof event.preventDefault === \"function\") event.preventDefault();",
        "#4398 blocks invalid submit",
    );
    require(&form, "error-service-price-required", "#4398 blank rate rejected");
    require(&form, "error-service-invalid-rate", "#4398 invalid rate rejected");
    require(
        &form,
        "if (serviceType === \"recurring\") {\n            delete params.min_hours;",
        "#4398 recurring controls isolated",
    );
    require(&form, "products-service-recurring-note", "#4398 recurring limitation note");
}

#[test]
fn edge_4398_success_refreshes_filtered_table_and_count() {
    let form = read("botui/ui/suite/products/partials/service-form.html");
    let success_block = match form.find("if (detail && detail.successful) {") {
        Some(index) => &form[index..],
        None => {
            assert!(false, "#4398 missing success branch");
            return;
        }
    };
    let failure_block = match success_block.find("var parsed = parseErrorMessage") {
        Some(index) => &success_block[index..],
        None => {
            assert!(false, "#4398 missing failure branch");
            return;
        }
    };
    let success = &success_block[..success_block.len() - failure_block.len()];
    require(
        success,
        "closeProductsModal",
        "#4398 success closes the form",
    );
    require(success, "refreshServices();", "#4398 success refreshes");
    reject(success, "showFormError", "#4398 success clears errors instead");
    require(
        failure_block,
        "showFormError(form, parsed.message, parsed.field);",
        "#4398 rejected save keeps form editable",
    );
    reject(
        failure_block,
        "closeProductsModal",
        "#4398 rejected save keeps modal open",
    );
    reject(
        failure_block,
        "refreshServices",
        "#4398 rejected save does not refresh",
    );
    require(
        &form,
        "var typeSelect = document.querySelector('#products-services-view select[name=\"type\"]');",
        "#4398 refresh reads active type filter",
    );
    require(
        &form,
        "if (typeSelect && typeSelect.value && typeSelect.value !== \"all\") {",
        "#4398 All is unrestricted",
    );
    require(
        &form,
        "params.set(\"type\", typeSelect.value);",
        "#4398 refresh preserves active type",
    );
    require(
        &form,
        "hx-get=\"/api/ui/products/stats/total-services\"]",
        "#4398 refresh updates service count",
    );
}

#[test]
fn edge_4398_backend_rejects_missing_invalid_and_conflicting_rates() {
    let lib = read("botserver/crates/botproducts/src/lib.rs");
    let rules = read("botserver/crates/botproducts/src/service_rules.rs");
    let stock = read("botserver/crates/botproducts/src/adjust_stock.rs");
    require(&lib, "alias = \"billing_type\"", "#4398 form alias");
    require(&lib, "pub billing_cycle: Option<String>", "#4398 recurring control");
    require(&lib, "pub trial_days: Option<i32>", "#4398 trial control");
    require(&lib, "pub min_hours: Option<f64>", "#4398 min hours");
    require(&lib, "pub max_hours: Option<f64>", "#4398 max hours");
    require(&lib, "pub taxable: Option<String>", "#4398 taxable control");

    require(&rules, "SERVICE_TYPE_HOURLY | SERVICE_TYPE_FIXED | SERVICE_TYPE_RECURRING", "#4398 known types");
    require(&rules, "error-service-invalid-type", "#4398 invalid type error");
    require(&rules, "error-service-conflicting-rates", "#4398 conflict error");
    require(&rules, "error-service-price-required", "#4398 missing rate error");
    require(&rules, "error-service-invalid-rate", "#4398 invalid rate error");
    require(&rules, "!amount.is_finite() || amount < 0.0", "#4398 zero valid, negative rejected");
    require(
        &rules,
        "if provided > 1 {",
        "#4398 multiple rate fields rejected",
    );
    require(&rules, "Ok((Some(rate), None))", "#4398 hourly only hourly rate");
    require(&rules, "Ok((None, Some(rate)))", "#4398 fixed only fixed price");
    require(&rules, "map.insert(\"unit\".to_string()", "#4398 unit persisted");
    require(&rules, "map.insert(\"billing_cycle\".to_string()", "#4398 cycle persisted");
    require(&rules, "map.insert(\"trial_days\".to_string()", "#4398 trial persisted");
    require(&rules, "map.insert(\"min_hours\".to_string()", "#4398 min persisted");
    require(&rules, "map.insert(\"max_hours\".to_string()", "#4398 max persisted");
    require(&rules, "map.insert(\"taxable\".to_string()", "#4398 taxable persisted");
    require(&rules, "error-service-invalid-trial-days", "#4398 trial validation");
    require(&rules, "error-service-invalid-billing-cycle", "#4398 cycle validation");
    require(&rules, "error-service-invalid-hours", "#4398 hours validation");

    let create_start = match stock.find("pub async fn create_service(") {
        Some(index) => index,
        None => {
            assert!(false, "#4398 missing create_service");
            return;
        }
    };
    let update_start = match stock.find("pub async fn update_service(") {
        Some(index) => index,
        None => {
            assert!(false, "#4398 missing update_service");
            return;
        }
    };
    let create = &stock[create_start..update_start];
    require(&create, "resolve_service_type(&locale, req.service_type.as_deref())?", "#4398 create validates type");
    require(&create, "resolve_create_rates(", "#4398 create validates rate");
    require_before(&create, "resolve_create_rates(", "diesel::insert_into(services::table)", "#4398 validates before insert");
    reject(&create, "unwrap_or_else(|| \"hourly\".to_string())", "#4398 no silent hourly default");
    reject(&create, "error-service-invalid-type\", \"hourly\"", "#4398 no hardcoded hourly fallback");
    require(&stock, "resolve_update_rates(", "#4398 update validates rate");
    let update = &stock[update_start..];
    require(&update, "service_type.as_deref(),", "#4398 update passes selected type");
    require(&update, "resolve_update_rates(", "#4398 update rejects conflicting rates");
}

#[test]
fn edge_4398_services_filter_runs_before_sort_limit_and_renders_localized() {
    let items = read("botserver/crates/botproducts/src/handle_products_items.rs");
    let service_start = match items.find("pub(super) async fn handle_products_services(") {
        Some(index) => index,
        None => {
            assert!(false, "#4398 missing services table handler");
            return;
        }
    };
    let services = &items[service_start..];
    let filter_start = match services.find("if let Some(ref raw_type) = query.service_type {") {
        Some(index) => index,
        None => {
            assert!(false, "#4398 missing type filter");
            return;
        }
    };
    let order_start = match services.find("db_query = db_query.order(services::created_at.desc());") {
        Some(index) => index,
        None => {
            assert!(false, "#4398 missing service order");
            return;
        }
    };
    let limit_start = match services.find("let limit = query.limit.unwrap_or(50);") {
        Some(index) => index,
        None => {
            assert!(false, "#4398 missing service limit");
            return;
        }
    };
    assert!(filter_start < order_start && order_start < limit_start, "#4398 filter before sort/limit");
    require(&services, "let service_type = raw_type.trim().to_ascii_lowercase();", "#4398 normalized type");
    require(&services, "!service_type.is_empty() && service_type != \"all\"", "#4398 All unrestricted");
    require(&services, "services::service_type.eq(service_type)", "#4398 parameterized filter");

    require(&services, "\"hourly\" => hourly.as_ref(),", "#4398 hourly uses saved hourly rate");
    require(&services, "\"fixed\" | \"recurring\" => fixed.as_ref(),", "#4398 fixed uses saved fixed price");
    require(&services, "products-rate-hourly-suffix", "#4398 localized hourly suffix");
    require(&services, "products-unit-hour", "#4398 localized hour unit");
    require(&services, "products-unit-project", "#4398 localized project unit");
    require(&services, "products-unit-month", "#4398 localized month unit");
    require(&services, "products-type-hourly", "#4398 localized hourly type");
    require(&services, "products-type-fixed", "#4398 localized fixed type");
    require(&services, "products-type-recurring", "#4398 localized recurring type");

    let products = read("botui/ui/suite/products/products.html");
    require(&products, "name=\"type\"", "#4398 type filter control");
    require(
        &products,
        "hx-get=\"/api/ui/products/services\" hx-trigger=\"change\" hx-target=\"#services-table-body\" hx-include=\"this\"",
        "#4398 filter refreshes services table",
    );
    require(&products, "<option value=\"all\"", "#4398 All option");
}

#[test]
fn edge_4398_all_locales_have_new_strings() {
    for locale in LOCALES {
        for key in UI_KEYS {
            assert!(
                locale_has(locale, "ui-business.ftl", key),
                "#4398 {locale} missing ui-business key {key}"
            );
        }
        for key in ERROR_KEYS {
            assert!(
                locale_has(locale, "errors.ftl", key),
                "#4398 {locale} missing errors key {key}"
            );
        }
    }
}

fn main() {
    println!("ui-tests-issue-4398 is compiled as #[cfg(test)] tests; run cargo test --bin ui-tests-issue-4398");
}
