//! Offline Rust contracts for #4400 (Products handler ownership and cleanup).
//! Reads shipped sources only; no node, python, browser or server is started.

use std::env;
use std::fs;
use std::path::PathBuf;

fn repo_file(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative)).unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn assert_contains(source: &str, needle: &str, label: &str) {
    assert!(source.contains(needle), "{label}: missing `{needle}`");
}

fn assert_not_contains(source: &str, needle: &str, label: &str) {
    assert!(!source.contains(needle), "{label}: forbidden `{needle}`");
}

#[test]
fn products_bind_handlers_to_their_window_root_with_one_disposer() {
    let html = repo_file("botui/ui/suite/products/products.html");
    assert_contains(&html, "/suite/products/products-window.js", "products fragment loads ownership helper");
    assert_contains(&html, "/suite/products/products-app.js", "products fragment loads window bindings");
    assert_contains(&html, "window.GBProductsApp.mount()", "inline controller mounts the window bindings");
    assert_not_contains(&html, "document.body.addEventListener", "fragment has no body-wide handlers");
    assert_not_contains(&html, "document.addEventListener(\"keydown\"", "fragment has no document Escape handler");
    assert_not_contains(&html, "isError = false", "fragment never turns an HTTP failure into success");

    let window = repo_file("botui/ui/suite/products/products-window.js");
    assert_contains(&window, "GBAppLifecycle.instanceId", "owner resolves the exact window instance");
    assert_contains(&window, "GBAppLifecycle.onDispose", "owner registers an instance disposer");
    assert_contains(&window, "function registerDispose", "single idempotent disposer wrapper");
    assert_contains(&window, "isLiveRoot", "completions can ignore disconnected roots");

    let app = repo_file("botui/ui/suite/products/products-app.js");
    assert_not_contains(&app, "document.body.addEventListener", "module has no body-wide handlers");
    assert_not_contains(&app, "document.addEventListener", "module binds to its mounted root");
    assert_contains(&app, "listen(root, \"htmx:responseError\"", "response errors stay on the owning root");
    assert_contains(&app, "listen(root, \"htmx:sendError\"", "send errors stay on the owning root");
    assert_contains(&app, "listen(root, \"htmx:beforeSwap\"", "swap handling stays on the owning root");
    assert_contains(&app, "requestOwned(evt)", "shared-target events verify the requesting instance");
    assert_contains(&app, "detail.isError = true;", "failures remain classified as failures");
    assert_not_contains(&app, "detail.isError = false", "failures never take the success path");
    assert_contains(&app, "listen(root, \"keydown\"", "Escape is scoped to the mounted root");
    assert_contains(&app, "clearTimeout(toastTimer)", "cleanup releases the scheduled toast");
    assert_contains(&app, "removeEventListener(item.type, item.handler, item.options)", "cleanup removes root listeners");
    assert_contains(&app, "registry.registerDispose(root, entry.dispose)", "root registers one cleanup");
    assert_contains(&app, "products-error-network-retry", "network toast uses the locale catalog");
    assert_contains(&app, "products-form-load-failed", "form load failure uses the locale catalog");
}

#[test]
fn products_compare_and_edit_clean_up_and_keep_writes() {
    let compare = repo_file("botui/ui/suite/products/products-compare.js");
    assert_contains(&compare, "listen(root, \"click\"", "compare click is root scoped");
    assert_contains(&compare, "listen(root, \"change\"", "compare change is root scoped");
    assert_contains(&compare, "listen(root, \"input\"", "compare input is root scoped");
    assert_not_contains(&compare, "document.addEventListener(\"click\"", "compare has no document click listener");
    assert_not_contains(&compare, "document.addEventListener(\"change\"", "compare has no document change listener");
    assert_not_contains(&compare, "document.addEventListener(\"input\"", "compare has no document input listener");
    assert_contains(&compare, "clearListsCache();", "cleanup releases the in-flight list read");
    assert_contains(&compare, "listsController.abort()", "aborted UI reads do not outlive the root");
    assert_contains(&compare, "layout.watch(panel(), closeReview)", "layout watcher is owned by compare");
    assert_contains(&compare, "watchCleanup", "cleanup releases the layout watcher");
    assert_contains(&compare, "helpers.registerDispose(root, dispose)", "compare registers one disposer");
    assert_contains(&compare, "const ownsEdit = () => isLive()", "completions ignore replaced roots");
    assert_contains(&compare, "method: \"PUT\"", "price override still commits with PUT");
    assert_contains(&compare, "pendingSaves.delete(id)", "committed writes release their lock");
    assert_contains(&compare, "productsPriceListsChanged", "price list refresh routes to the live compare instance");

    let layout = repo_file("botui/ui/suite/products/products-compare-layout.js");
    assert_contains(&layout, "sessions = new WeakMap()", "layout sessions belong to their own panel");
    assert_contains(&layout, "return function cleanup()", "layout watcher returns one cleanup");
    assert_contains(&layout, "removeEventListener(\"resize\"", "cleanup releases resize listeners");
    assert_contains(&layout, "root.addEventListener(\"keydown\"", "Escape is bound to the owning root");
    assert_contains(&layout, "removeEventListener(\"keydown\"", "cleanup releases the Escape listener");
    assert_contains(&layout, "ownsEvent", "shared-target Escape checks ownership");

    let edit = repo_file("botui/ui/suite/products/products-edit.js");
    assert_not_contains(&edit, "document.addEventListener(\"htmx:", "edit has no document HTMX listeners");
    assert_contains(&edit, "listen(root, \"htmx:configRequest\"", "edit config listener is root scoped");
    assert_contains(&edit, "listen(root, \"htmx:afterRequest\"", "edit response listener is root scoped");
    assert_contains(&edit, "helpers.registerDispose(root, dispose)", "edit registers one disposer");
    assert_contains(&edit, "clearFormError(form);", "a rejected edit announces one form error");
    assert_contains(&edit, "xhr.status >= 200 && xhr.status < 400", "rejected edit cannot take the success path");

    let pricelist = repo_file("botui/ui/suite/products/products-pricelist.js");
    assert_not_contains(&pricelist, "document.addEventListener(\"htmx:afterRequest\"", "pricelist has no document HTMX response listener");
    assert_not_contains(&pricelist, "document.addEventListener(\"htmx:configRequest\", prepareRequest", "pricelist config listener is no longer global");
    assert_contains(&pricelist, "listen(root, \"htmx:configRequest\"", "pricelist config listener is root scoped");
    assert_contains(&pricelist, "helpers.registerDispose(root, dispose)", "pricelist registers one disposer");
}

#[test]
fn products_error_copy_is_in_all_ten_locale_catalogs() {
    let keys = [
        "products-toast-generic =",
        "products-error-request =",
        "products-error-network =",
        "products-error-request-status =",
        "products-error-network-retry =",
        "products-form-load-failed =",
    ];
    for locale in ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"] {
        let catalog = repo_file(&format!("botlib/locales/{locale}/ui-business.ftl"));
        for key in keys {
            assert_contains(&catalog, key, &format!("{locale} catalog has {key}"));
        }
    }
}
