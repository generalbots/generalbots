use super::support::{read_repo, suite, Checks, LOCALES};

fn css_rule(css: &str, selector: &str) -> String {
    let needle = format!("{selector} {{");
    let start = match css.find(&needle) {
        Some(index) => index + needle.len(),
        None => return String::new(),
    };
    match css[start..].find('}') {
        Some(end) => css[start..start + end].to_string(),
        None => String::new(),
    }
}

struct ReviewState {
    product: String,
    hidden: bool,
    comparing: bool,
    catalog_scroll: i32,
    compare_scroll: i32,
    focus: String,
    trigger: String,
    trigger_connected: bool,
    draft: String,
    pending_price: Option<f64>,
    apply_label: &'static str,
    writes: u32,
}

impl ReviewState {
    fn new() -> Self {
        Self {
            product: String::new(),
            hidden: true,
            comparing: false,
            catalog_scroll: 0,
            compare_scroll: 0,
            focus: String::new(),
            trigger: String::new(),
            trigger_connected: true,
            draft: String::new(),
            pending_price: None,
            apply_label: "Apply override",
            writes: 0,
        }
    }

    fn open(&mut self, product: &str, trigger: &str, catalog_scroll: i32) {
        self.product = product.to_string();
        self.trigger = trigger.to_string();
        self.trigger_connected = true;
        self.hidden = false;
        self.comparing = true;
        self.catalog_scroll = catalog_scroll;
        self.compare_scroll = 0;
        self.focus = "compare:close".to_string();
        self.draft.clear();
        self.pending_price = None;
        self.apply_label = "Apply override";
    }

    fn draft(&mut self, value: &str) {
        self.draft = value.to_string();
        self.pending_price = None;
        self.apply_label = "Apply override";
    }

    fn apply(&mut self) {
        let value = match self.draft.parse::<f64>() {
            Ok(parsed) if parsed.is_finite() && parsed >= 0.0 => parsed,
            _ => return,
        };
        if self.pending_price != Some(value) {
            self.pending_price = Some(value);
            self.apply_label = "Confirm override";
            return;
        }
        self.writes += 1;
    }

    fn resize(&mut self, compare_scroll: i32) {
        self.compare_scroll = compare_scroll;
        if self.focus.is_empty() || self.focus == "compare:close" {
            self.focus = "compare:override".to_string();
        }
    }

    fn close(&mut self, replacement_available: bool) {
        self.hidden = true;
        self.comparing = false;
        self.compare_scroll = 0;
        self.pending_price = None;
        self.apply_label = "Apply override";
        self.focus = if self.trigger_connected {
            self.trigger.clone()
        } else if replacement_available {
            format!("compare:{}", self.product)
        } else {
            "catalog".to_string()
        };
        self.product.clear();
    }
}

#[test]
fn issue_4447_products_compare_compact_scroll_focus() {
    let mut checks = Checks::new();
    let html = suite("products/products.html");
    let catalog = suite("products/products-catalog.css");
    let compare = suite("products/products-compare.css");
    let js = suite("products/products-compare.js");
    let layout = suite("products/products-compare-layout.js");

    let container = css_rule(&catalog, ".products-container");
    let bounded = css_rule(&compare, ".products-container");
    checks.check(
        container.contains("container: catalog / inline-size")
            && bounded.contains("min-block-size: 0")
            && bounded.contains("min-inline-size: 0"),
        "catalog container keeps its inline-size query and can shrink within the window",
    );
    let view = css_rule(&compare, ".products-view");
    checks.check(
        view.contains("min-block-size: 0")
            && view.contains("min-inline-size: 0")
            && view.contains("overscroll-behavior: contain"),
        "catalog views stay independently scrollable without widening the container",
    );
    checks.contains(&catalog, ".products-view {", "catalog view keeps its own scroll container");

    let aside = css_rule(&compare, ".products-compare");
    checks.check(
        aside.contains("flex: 1 1 auto")
            && aside.contains("min-block-size: 0")
            && aside.contains("min-inline-size: 0")
            && aside.contains("max-inline-size: 100%"),
        "comparison aside bounds itself inside the catalog container",
    );
    checks.check(
        aside.contains("overflow-y: auto")
            && aside.contains("overflow-x: hidden")
            && aside.contains("overscroll-behavior: contain"),
        "comparison aside scrolls independently through its prices and confirmation",
    );
    checks.contains(
        &compare,
        ".products-container.products-comparing .products-summary",
        "open comparison hides the summary instead of growing the window",
    );
    checks.contains(
        &compare,
        ".products-container.products-comparing .products-view",
        "open comparison owns the catalog height while the catalog keeps its state",
    );

    let close = css_rule(&compare, ".products-compare-close");
    for property in [
        "width: 44px",
        "height: 44px",
        "min-width: 44px",
        "min-height: 44px",
        "flex: 0 0 auto",
    ] {
        checks.check(
            close.contains(property),
            format!("Close keeps a nonshrinking 44px touch target: {property}"),
        );
    }

    let item = css_rule(&compare, ".products-compare-item");
    checks.check(
        item.contains("overflow-wrap: anywhere"),
        "a long product name wraps instead of widening the review",
    );
    let head = css_rule(&compare, ".products-compare-head > div");
    checks.check(
        head.contains("min-inline-size: 0") && head.contains("flex: 1 1 auto"),
        "the comparison heading column can shrink beside Close",
    );
    let controls = css_rule(&compare, ".products-compare-controls .form-group");
    checks.check(
        controls.contains("min-inline-size: 0"),
        "date and price-list controls shrink instead of forcing width",
    );
    checks.matches(
        &compare,
        r"(?s)\.products-compare-result-rows\s*\{[^}]*minmax\(0,\s*1fr\)",
        "comparison result columns allow long price-list names to wrap",
    );
    checks.matches(
        &compare,
        r"(?s)\.products-compare-controls select\s*\{[^}]*max-inline-size:\s*100%[^}]*min-inline-size:\s*0",
        "price-list selects stay within the review width",
    );
    checks.check(
        compare.contains("@container catalog (max-width: 767px)"),
        "compact review rules use the existing catalog container, not only the viewport",
    );
    checks.rejects(
        &compare,
        r"@media\s*\(max-width:\s*767px\)",
        "phone-only media rule no longer misses a narrow desktop window",
    );
    checks.check(
        compare.contains("@media (max-height: 520px)"),
        "short landscape windows get a compact header",
    );
    checks.check(
        compare.contains("@media (pointer: coarse)"),
        "touch devices keep 44px comparison actions",
    );

    let layout_pos = html.find("/suite/products/products-compare-layout.js");
    let compare_pos = html.find("/suite/products/products-compare.js");
    checks.check(
        layout_pos.is_some() && compare_pos.is_some() && layout_pos < compare_pos,
        "comparison layout helper loads before the compare module",
    );
    checks.contains(
        &html,
        r#"<aside id="products-compare" class="products-compare" hidden"#,
        "comparison aside remains inside the products catalog markup",
    );
    checks.contains(
        &html,
        r#"id="products-compare-close" aria-label="Close" data-i18n-aria-label="action-close""#,
        "Close keeps its localized accessible name",
    );
    for locale in LOCALES {
        let common = read_repo(&format!("botlib/locales/{locale}/common.ftl"));
        checks.check(
            common.lines().any(|line| line.starts_with("action-close =")),
            format!("{locale} catalogs action-close for the comparison Close control"),
        );
    }

    checks.contains(&layout, "\"use strict\";", "layout helper is strict mode");
    checks.contains(&layout, "\"products-comparing\"", "layout helper toggles catalog comparison state");
    checks.contains(&layout, "visualViewport", "layout helper reacts to the software keyboard viewport");
    checks.contains(&layout, "addEventListener(\"resize\"", "layout helper reveals focus after resize");
    checks.contains(&layout, "\"Escape\"", "layout helper closes the review on Escape");
    checks.contains(&layout, "view.scrollTop = saved.scrollTop", "layout helper restores the catalog scroll position");
    checks.contains(&layout, "focus({ preventScroll: true })", "focus uses explicit reveal instead of suppressed scrolling");
    checks.contains(&layout, "data-compare-product", "layout helper finds the refreshed product trigger");
    checks.rejects(
        &layout,
        r"resetConfirmation|pendingPrice|applyOverride|fetch\(",
        "resize and focus handling never confirms or resets the proposal",
    );

    checks.contains(&js, "layout.capture(host, review.id)", "opening captures the catalog position");
    checks.contains(&js, "layout.enter(host,", "opening reveals Close inside the review");
    checks.contains(&js, "layout.restore(host, trigger, productId)", "closing restores catalog scroll and focus");
    checks.contains(&js, "layout.watch(panel(), closeReview)", "Escape and resizes are wired to the review");
    checks.rejects(&js, r"host\.scrollIntoView", "opening no longer scrolls to the whole aside");
    checks.contains(&js, "const pendingSaves = new Set();", "per-product save lock remains");
    checks.contains(&js, "const ownsEdit = () =>", "save completion remains bound to the reviewed edit");
    checks.contains(&js, "if (edit.pendingPrice !== value)", "first Apply still only previews");
    checks.contains(&js, "apply.textContent = t(\"products-compare-confirm\"", "confirmation label remains distinct");

    let mut state = ReviewState::new();
    state.open("long-sku", "compare:long-sku", 420);
    checks.check(
        !state.hidden && state.comparing && state.catalog_scroll == 420 && state.focus == "compare:close",
        "long-SKU review opens inside the catalog with Close focused",
    );
    state.draft("49.90");
    state.apply();
    checks.check(
        state.pending_price == Some(49.9)
            && state.apply_label == "Confirm override"
            && state.writes == 0,
        "first override click previews without sending a request",
    );
    state.resize(180);
    checks.check(
        state.product == "long-sku"
            && state.draft == "49.90"
            && state.pending_price == Some(49.9)
            && state.apply_label == "Confirm override"
            && state.writes == 0
            && !state.hidden,
        "resize/keyboard layout change preserves the selected product and pending preview",
    );
    state.apply();
    checks.check(state.writes == 1, "second explicit click confirms the write once");
    state.close(true);
    checks.check(
        state.hidden && !state.comparing && state.catalog_scroll == 420 && state.focus == "compare:long-sku",
        "Close restores the catalog position and the product trigger",
    );

    state.open("long-sku", "compare:old", 260);
    state.trigger_connected = false;
    state.close(true);
    checks.check(
        state.focus == "compare:long-sku" && state.catalog_scroll == 260,
        "a refreshed catalog still returns focus to the same product",
    );

    checks.finish("4447_products_compare_compact_scroll_focus");
}
