//! #4373 — Products catalog creation, combined filters, confirmed base-price
//! overrides and price-list failure recovery. Pure Rust source assertions.

use super::common::{check, root_file, suite_file};

const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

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
    let until = match rest.find(end) {
        Some(index) => index,
        None => {
            assert!(false, "{context} lost {end:?}");
            0
        }
    };
    &rest[..until]
}

fn locale_has_key(locale: &str, key: &str) -> bool {
    let text = root_file(&format!("botlib/locales/{locale}/ui-business.ftl"));
    text.lines().any(|line| {
        line.trim_start()
            .strip_prefix(key)
            .map(|rest| rest.trim_start().starts_with('='))
            .unwrap_or(false)
    })
}

#[test]
fn qa_4373_new_product_serializes_typed_json_and_validates_required_fields() {
    let form = suite_file("products/partials/product-form.html");
    for needle in [
        "data-products-create-form=\"true\"",
        "hx-post=\"/api/products/items\"",
        "hx-ext=\"json-enc\"",
        "hx-on::config-request=\"window.productsPrepareCreateRequest&&productsPrepareCreateRequest(event)\"",
        "hx-on::after-request=\"window.productsHandleCreateResponse&&productsHandleCreateResponse(event)\"",
        "id=\"product-name\" name=\"name\" class=\"form-input\" required pattern=\".*\\S.*\"",
        "id=\"product-price\" name=\"price\" class=\"form-input\" required",
        "min=\"0\" step=\"0.01\"",
        "<option value=\"hardware\" data-i18n=\"products-cat-hardware\">Hardware</option>",
        "<option value=\"active\" data-i18n=\"products-status-active\">Active</option>",
        "window.productsPrepareCreateRequest = function (event)",
        "params.price = rawPrice === \"\" ? null : Number(rawPrice);",
        "if (cost === null || typeof cost === \"number\") params.cost = cost;",
        "params.status = String(params.status || \"active\");",
        "delete params.taxable;",
        "products-created-success",
        "products-create-failed",
        "if (typeof window.refreshProductsView === \"function\")",
        "window.htmx.ajax(\"GET\", \"/api/ui/products/items\"",
        "refreshStat(\"total-products\")",
        "refreshStat(\"active\")",
    ] {
        check(form.contains(needle), &format!("product form lost {needle:?}"));
    }
    let handler = block(
        &form,
        "window.productsHandleCreateResponse = function",
        "})();",
        "product create response handler",
    );
    let success = position(handler, "if (successful) {", "create success branch");
    let close = position(handler, "window.closeProductsModal()", "create success close");
    let failure = position(handler, "products-create-failed", "create failure branch");
    check(success < close && close < failure, "create form only closes after success");
    check(
        handler.contains("xhr.status >= 200 && xhr.status < 400"),
        "create form treats only 2xx/3xx responses as successful",
    );
    check(
        handler.find("window.showProductsToast(message || fallback, \"error\")").is_some(),
        "create failure keeps the form open and reports an error toast",
    );
    for locale in LOCALES {
        for key in ["products-created-success", "products-create-failed"] {
            check(
                locale_has_key(locale, key),
                &format!("{key} missing from {locale} ui-business.ftl"),
            );
        }
    }
}

#[test]
fn qa_4373_catalog_filters_combine_and_clear_all_restrictions() {
    let html = suite_file("products/products.html");
    for needle in [
        r#"src="/suite/products/products-app.js"#,
        r#"name="category""#,
        r#"name="status""#,
    ] {
        check(html.contains(needle), &format!("catalog markup lost {needle:?}"));
    }
    let app = suite_file("products/products-app.js");
    let filter = block(&app, "function loadProductFilter()", "entry.showToast", "catalog filter");
    for needle in [
        "var params = new URLSearchParams();",
        r#"if (category.value && category.value !== "all") params.set("category", category.value);"#,
        r#"if (status.value && status.value !== "all") params.set("status", status.value);"#,
        "var qs = params.toString();",
        r#"window.htmx.ajax("GET", "/api/ui/products/items" + (qs ? "?" + qs : "")"#,
        r##"target: grid || "#products-grid""##,
    ] {
        check(filter.contains(needle), &format!("catalog filter lost {needle:?}"));
    }
    let change = block(&app, r#"listen(root, "change","#, "});", "catalog change listener");
    check(
        change.contains("if (!eventOwned(event)) return;")
            && change.contains(r#"if (!select.matches('.list-filters select[name="category"], .list-filters select[name="status"]')) return;"#)
            && change.contains("loadProductFilter();"),
        "both owned filter controls reload the catalog",
    );
    let server = root_file("botserver/crates/botproducts/src/handle_products_items.rs");
    for needle in [
        "if !category.is_empty() && category != \"all\" {",
        "db_query = db_query.filter(products::category.eq(category));",
        "if let Some(is_active) = parse_active_status(status) {",
        "db_query = db_query.filter(products::is_active.eq(is_active));",
        r#"data-id=\"{id}\" data-name=\"{name_attr}\" data-sku=\"{sku_attr}\" data-price=\"{price_raw}\""#,
        r#"data-category=\"{cat_attr}\""#,
        r#"data-compare-product=\"{id}\""#,
    ] {
        check(server.contains(needle), &format!("catalog server lost {needle:?}"));
    }
    let compare = suite_file("products/products-compare.js");
    for needle in [
        "return scopeQuery('.product-card[data-id=\"' + id + '\"]');",
        "sku: card.dataset.sku || \"\",",
        "category: card.dataset.category || \"\",",
        "price: card.dataset.price || \"0\",",
        "[\"products-sku\", \"SKU\", product.sku || \"—\"]",
    ] {
        check(compare.contains(needle), &format!("filtered compare selection lost {needle:?}"));
    }
}

#[test]
fn qa_4373_override_is_previewed_confirmed_and_only_then_written() {
    let compare = suite_file("products/products-compare.js");
    let apply = block(
        &compare,
        "async function applyOverride()",
        "function refreshCatalog()",
        "override handler",
    );
    let preview = position(&apply, "if (edit.pendingPrice !== value)", "preview gate");
    let put = position(&apply, "method: \"PUT\"", "override write");
    check(preview < put, "override preview runs before any write");
    for needle in [
        "edit.pendingPrice = value;",
        "apply.textContent = t(\"products-compare-confirm\", \"Confirm override\");",
        "setStatus(t(\"products-compare-confirm-preview\",",
        "\"/api/products/items/\" + encodeURIComponent(id)",
        "body: JSON.stringify({ price: value })",
        "card.dataset.price = price;",
        "state.product.price = price;",
        "products-compare-saved",
        "refreshCatalog();",
    ] {
        check(apply.contains(needle), &format!("override handler lost {needle:?}"));
    }
    let close = block(
        &compare,
        "function closeReview()",
        "async function applyOverride()",
        "override close handler",
    );
    check(
        close.contains("resetConfirmation();") && !close.contains("fetch("),
        "closing the review clears the pending draft without writing",
    );
    let refresh = block(
        &compare,
        "function refreshCatalog()",
        "function openChat()",
        "catalog refresh",
    );
    check(
        refresh.contains("typeof window.refreshProductsView === \"function\"")
            && refresh.contains("window.htmx.ajax(\"GET\", \"/api/ui/products/items\""),
        "post-save refresh preserves the active catalog filter with an unfiltered fallback",
    );
    let failed = block(
        &apply,
        "} catch (error) {",
        "} finally {",
        "override failure branch",
    );
    check(
        failed.contains("products-compare-save-failed")
            && !failed.contains("input.value = \"\""),
        "failed override keeps the draft and reports the error",
    );
}

#[test]
fn qa_4373_price_list_failure_keeps_base_price_and_retry_is_non_writing() {
    let compare = suite_file("products/products-compare.js");
    let load = block(
        &compare,
        "function loadLists()",
        "async function retryLists()",
        "price list loader",
    );
    for needle in [
        "fetch(\"/api/products/price-lists\"",
        "state.lists = [];",
        "state.listsFailed = true;",
        "state.listsLoaded = !state.listsFailed;",
    ] {
        check(load.contains(needle), &format!("price list loader lost {needle:?}"));
    }
    check(
        block(&compare, "function renderListError()", "function loadLists()", "list error")
            .contains("node.hidden = !(state.listsFailed && !state.listsLoaded);"),
        "list failure region is shown only while lists are unavailable",
    );
    let retry = block(
        &compare,
        "async function retryLists()",
        "function cardFor(id)",
        "price list retry",
    );
    check(
        retry.contains("if (!isLive() || !state.product || state.listsLoaded || state.listsRequest) return;")
            && retry.contains("const pending = loadLists();")
            && retry.contains("await pending;")
            && retry.contains("if (!isLive() || !state.product) return;")
            && retry.contains("render();")
            && !retry.contains("fetch(")
            && !retry.contains("PUT")
            && !retry.contains("state.product ="),
        "retry reloads lists without changing the selected item or writing",
    );
    let effective = block(&compare, "function effective(base, list, date)", "function overlapText(", "effective price");
    check(
        effective.contains("if (!list) {") && effective.contains("price: base, available: true"),
        "missing price lists fall back to the base price",
    );
    let html = suite_file("products/products.html");
    for needle in [
        "id=\"products-compare-list-error\" hidden",
        "data-i18n=\"products-compare-lists-failed\"",
        "id=\"products-compare-retry\"",
        "data-retry-price-lists=\"1\"",
        "data-i18n=\"products-compare-lists-retry\"",
        "role=\"status\" aria-live=\"polite\"",
    ] {
        check(html.contains(needle), &format!("price list failure UI lost {needle:?}"));
    }
    for locale in LOCALES {
        for key in [
            "products-compare-lists-failed",
            "products-compare-lists-retry",
            "products-compare-confirm",
        ] {
            check(
                locale_has_key(locale, key),
                &format!("{key} missing from {locale} ui-business.ftl"),
            );
        }
    }
}
