use std::fs;
use std::path::PathBuf;

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

fn repo_file(relative: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "cannot read {}: {error}", path.display());
            String::new()
        }
    }
}

fn suite_file(relative: &str) -> String {
    repo_file(&format!("botui/ui/suite/{relative}"))
}

fn position(source: &str, needle: &str, context: &str) -> usize {
    match source.find(needle) {
        Some(index) => index,
        None => {
            assert!(false, "{context} lost {needle:?}");
            0
        }
    }
}

fn block<'a>(source: &'a str, start: &str, end: &str, context: &str) -> &'a str {
    let from = position(source, start, context);
    let rest = &source[from..];
    let until = position(rest, end, context);
    &rest[..until]
}

fn check(condition: bool, label: &str) {
    assert!(condition, "FAIL: {label}");
}

fn locale_has_key(locale: &str, key: &str) -> bool {
    let text = repo_file(&format!("botlib/locales/{locale}/ui-business.ftl"));
    text.lines().any(|line| {
        line.trim_start()
            .strip_prefix(key)
            .map(|rest| rest.trim_start().starts_with('='))
            .unwrap_or(false)
    })
}

fn locale_has_keys(key: &str) {
    for locale in LOCALES {
        check(
            locale_has_key(locale, key),
            &format!("{key} missing from {locale} ui-business.ftl"),
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Availability {
    Available,
    InactiveDate,
    CurrencyMismatch,
}

fn model_effective(
    base_cents: i64,
    discount_percent: i64,
    list_currency: &str,
    product_currency: &str,
    date: &str,
    valid_from: Option<&str>,
    valid_until: Option<&str>,
) -> (Availability, Option<i64>) {
    if list_currency != product_currency {
        return (Availability::CurrencyMismatch, None);
    }
    if let Some(from) = valid_from {
        if date < from {
            return (Availability::InactiveDate, None);
        }
    }
    if let Some(until) = valid_until {
        if date > until {
            return (Availability::InactiveDate, None);
        }
    }
    let price = base_cents - (base_cents * discount_percent) / 100;
    (Availability::Available, Some(price))
}

#[test]
fn issue_4399_form_uses_hyphenated_route_supported_discount_and_typed_json() {
    let form = suite_file("products/partials/pricelist-form.html");
    for needle in [
        "data-products-pricelist-form=\"true\"",
        "hx-post=\"/api/products/price-lists\"",
        "hx-ext=\"json-enc\"",
        "id=\"pricelist-discount-percent\" type=\"number\" name=\"discount_percent\"",
        "min=\"0\" max=\"100\" step=\"0.01\"",
        "data-i18n=\"products-pricelist-discount\"",
        "id=\"pricelist-valid-from\" type=\"date\" name=\"valid_from\"",
        "id=\"pricelist-valid-until\" type=\"date\" name=\"valid_until\"",
    ] {
        check(form.contains(needle), &format!("price-list form lost {needle:?}"));
    }
    check(
        !form.contains("hx-post=\"/api/products/pricelists\""),
        "price-list form must not POST to the GET-only HTML refresh route",
    );
    for unsupported in ["name=\"price_list_type\"", "name=\"default_markup\""] {
        check(
            !form.contains(unsupported),
            &format!("price-list form still submits unsupported {unsupported}"),
        );
    }

    let module = suite_file("products/products-pricelist.js");
    for needle in [
        "params.name = String(",
        "delete params.price_list_type;",
        "delete params.default_markup;",
        "params.discount_percent = Number.isFinite(number) ? number : raw;",
        "if (value === \"\") delete params[field];",
        "var url = \"/api/ui/products/pricelists\";",
        "url += \"?currency=\" + encodeURIComponent(currency);",
        "window.htmx.ajax(\"GET\", url,",
        "window.htmx.ajax(\"GET\", \"/api/ui/products/stats/pricelists\",",
        "window.productsPriceListsChanged()",
        "if (detail && detail.successful)",
        "window.closeProductsModal()",
        "showFormError(form, message, xhr)",
    ] {
        check(module.contains(needle), &format!("price-list module lost {needle:?}"));
    }
    let success = block(
        &module,
        "if (detail && detail.successful) {",
        "} else {",
        "price-list success branch",
    );
    let close = position(success, "window.closeProductsModal()", "success close");
    let refresh = position(success, "refreshTable();", "success refresh");
    let compare = position(success, "window.productsPriceListsChanged()", "success compare refresh");
    check(
        close < refresh && refresh < compare,
        "success closes, refreshes the filtered table/count and invalidates Compare",
    );
    let failure = block(
        &module,
        "var message = responseMessage(xhr);",
        "document.addEventListener(\"htmx:configRequest\"",
        "price-list failure branch",
    );
    check(
        failure.contains("showFormError(form, message, xhr)")
            && !failure.contains("closeProductsModal()")
            && !failure.contains("refreshTable()"),
        "failed save keeps the draft visible and does not refresh/write a phantom row",
    );
    let html = suite_file("products/products.html");
    check(
        html.contains("/suite/products/products-pricelist.js?v=1"),
        "products shell loads the price-list module",
    );

    for key in [
        "products-pricelist-discount",
        "products-pricelist-saved",
        "products-pricelist-save-failed",
    ] {
        locale_has_keys(key);
    }
}

#[test]
fn issue_4399_server_validates_dates_and_percentage_before_insert_and_rejects_unknown_fields() {
    let lib = repo_file("botserver/crates/botproducts/src/lib.rs");
    let request = block(
        &lib,
        "pub struct CreatePriceListRequest",
        "}",
        "CreatePriceListRequest",
    );
    check(
        lib.contains("#[serde(deny_unknown_fields)]\n#[derive(Debug, Deserialize)]")
            || lib.contains("#[derive(Debug, Deserialize)]\n#[serde(deny_unknown_fields)]"),
        "price-list request rejects unknown/unsupported fields",
    );
    check(
        request.contains("pub discount_percent: Option<f64>")
            && !request.contains("default_markup")
            && !request.contains("price_list_type"),
        "create request only accepts the stored discount rule",
    );

    let server = repo_file("botserver/crates/botproducts/src/list_price_lists.rs");
    for needle in [
        "fn parse_price_list_validity(",
        "NaiveDate::parse_from_str(text, \"%Y-%m-%d\")",
        "if until_date < from_date {",
        "fn parse_discount_percent(value: Option<f64>) -> Result<f64, ()> {",
        "percent.is_finite() && (0.0..=100.0).contains(&percent)",
        "let discount_percent = parse_discount_percent(req.discount_percent)",
        "discount_percent: bd(discount_percent),",
    ] {
        check(server.contains(needle), &format!("price-list server lost {needle:?}"));
    }
    let create = block(
        &server,
        "pub async fn create_price_list(",
        "diesel::insert_into(price_lists::table)",
        "create_price_list",
    );
    for validation in [
        "parse_price_list_validity(req.valid_from.as_deref(), req.valid_until.as_deref())",
        "parse_discount_percent(req.discount_percent)",
    ] {
        check(create.contains(validation), &format!("create lost {validation:?}"));
    }
    check(
        position(create, "parse_discount_percent(req.discount_percent)", "discount validation")
            < position(create, "let price_list = PriceList", "list construction"),
        "invalid rules never reach the inserted PriceList",
    );
    check(
        !create.contains("default_markup") && !create.contains("price_list_type"),
        "server never maps a markup or unsupported list type into discount_percent",
    );
}

#[test]
fn issue_4399_table_filters_by_currency_before_limiting() {
    let table = repo_file("botserver/crates/botproducts/src/handle_products_pricelists.rs");
    let handler = block(
        &table,
        "pub(super) async fn handle_products_pricelists(",
        "pub(super) async fn handle_total_products(",
        "pricelists fragment",
    );
    for needle in [
        "if let Some(ref currency) = query.currency {",
        "let normalized = currency.trim().to_ascii_uppercase();",
        "if !normalized.is_empty() && normalized != \"ALL\" {",
        "db_query = db_query.filter(price_lists::currency.eq(normalized));",
    ] {
        check(handler.contains(needle), &format!("pricelist table lost {needle:?}"));
    }
    let filter = position(
        handler,
        "db_query = db_query.filter(price_lists::currency.eq(normalized));",
        "currency filter",
    );
    let limit = position(handler, "db_query = db_query.limit(limit);", "limit");
    check(filter < limit, "currency filtering happens before pagination/limit");
}

#[test]
fn issue_4399_compare_uses_same_currency_inclusive_dates_and_explains_unavailable() {
    let compare = suite_file("products/products-compare.js");
    for needle in [
        "function sameCurrency(left, right) {",
        "function applicableLists() {",
        "return state.lists.filter((list) => sameCurrency(list.currency, currency));",
        "const productCurrency = state.product ? state.product.currency : \"\";",
        "if (productCurrency && !sameCurrency(list.currency, productCurrency)) {",
        "reason: \"currency\"",
        "return (!from || date >= from) && (!to || date <= to);",
        "price: round2(base * (1 - discount / 100)),",
        "source: t(\"products-compare-source-currency\", \"Not available in this currency\")",
        "products-compare-currency-note",
        "products-compare-selection-unavailable",
        "products-compare-unavailable",
        "applicableLists().forEach((list) => {",
        "function clearListsCache() {",
        "state.listsLoaded = false;",
        "state.listsFailed = false;",
        "state.listsRequest = null;",
        "window.productsPriceListsChanged =",
        "refreshPriceLists()",
        "function clearPreview() {",
        "clearPreview();",
        "renderOverridePreview();",
    ] {
        check(compare.contains(needle), &format!("compare script lost {needle:?}"));
    }
    let render = block(&compare, "function render() {", "function renderOverridePreview()", "render");
    check(
        render.contains("const a = effective(base, listA, date);")
            && render.contains("const b = effective(base, listB, date);")
            && render.contains("if (a.available && b.available) {")
            && render.contains("money(difference, state.product.currency)")
            && !render.contains("renderOverridePreview()"),
        "compare only calculates a difference for available same-currency lists and does not repopulate stale previews",
    );
    check(
        !compare.contains("exchange") && !compare.contains("convertCurrency"),
        "Compare performs no currency conversion",
    );
    let apply = block(
        &compare,
        "async function applyOverride()",
        "function refreshCatalog()",
        "override handler",
    );
    check(
        position(apply, "if (edit.pendingPrice !== value)", "preview gate")
            < position(apply, "method: \"PUT\"", "base-price write"),
        "base-price writes still require the explicit confirmation step",
    );
    let mut change_handler = "";
    for start in [
        "document.addEventListener(\"change\", function (event) {",
        "listen(root, \"change\", function (event) {",
    ] {
        if compare.contains(start) {
            let mut end = "document.addEventListener(\"input\", function (event) {";
            if !compare.contains(end) {
                end = "listen(root, \"input\", function (event) {";
            }
            change_handler = block(&compare, start, end, "compare change handler");
            break;
        }
    }
    check(
        !change_handler.is_empty()
            && change_handler.contains("resetConfirmation();")
            && change_handler.contains("render();"),
        "item/list/date changes clear confirmation and obsolete overrides previews",
    );

    for key in [
        "products-compare-source-currency",
        "products-compare-unavailable",
        "products-compare-currency-note",
        "products-compare-unavailable-note",
        "products-compare-selection-unavailable",
    ] {
        locale_has_keys(key);
    }

    // Acceptance arithmetic: USD 100 with a stored 10% USD discount is USD 90
    // on each inclusive boundary, inactive outside, and an EUR rule never
    // yields a USD discount.
    check(
        model_effective(10_000, 10, "USD", "USD", "2026-01-01", Some("2026-01-01"), Some("2026-01-31"))
            == (Availability::Available, Some(9_000)),
        "start boundary is inclusive and yields USD 90",
    );
    check(
        model_effective(10_000, 10, "USD", "USD", "2026-01-31", Some("2026-01-01"), Some("2026-01-31"))
            == (Availability::Available, Some(9_000)),
        "end boundary is inclusive and yields USD 90",
    );
    check(
        model_effective(10_000, 10, "USD", "USD", "2025-12-31", Some("2026-01-01"), Some("2026-01-31"))
            == (Availability::InactiveDate, None),
        "before the start date is unavailable",
    );
    check(
        model_effective(10_000, 10, "USD", "USD", "2026-02-01", Some("2026-01-01"), Some("2026-01-31"))
            == (Availability::InactiveDate, None),
        "after the end date is unavailable",
    );
    check(
        model_effective(10_000, 10, "EUR", "USD", "2026-01-15", Some("2026-01-01"), Some("2026-01-31"))
            == (Availability::CurrencyMismatch, None),
        "an EUR rule cannot produce a USD discount or converted difference",
    );
}
