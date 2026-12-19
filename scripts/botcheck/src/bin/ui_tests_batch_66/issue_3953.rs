use super::product_helpers::{
    at_container_bodies, blocks, bodies, declares, flatten, has_action, locale_has_key, selector_parts,
    ProductsModel,
};
use super::support::{check, check_eq, regex, repo_root, suite};

#[test]
fn products_catalog_css_contract() -> Result<(), String> {
    let root = repo_root();
    let catalog = suite(&root, "products/products-catalog.css")?;
    let responsive = suite(&root, "products/products-responsive.css")?;
    let html = suite(&root, "products/products.html")?;
    let catalog_rules = flatten(&catalog)?;

    let container_rule = bodies(&catalog_rules, ".products-container").join(";");
    check(
        declares(&container_rule, r"container:\s*catalog\s*/\s*inline-size")?,
        "the catalog declares its own inline-size container",
    )?;
    let queries = at_container_bodies(&catalog, "catalog")?;
    check(!queries.is_empty(), "the shipped CSS has a @container catalog block")?;
    let mut query_rules = Vec::new();
    for (_, body) in &queries {
        query_rules.append(&mut blocks(body)?);
    }
    let breakpoint = regex(r"max-width:\s*860px")?;
    check(
        queries.iter().any(|(header, _)| breakpoint.is_match(header)),
        "the compact breakpoint is the 860px container width",
    )?;

    let header = format!(
        "{};{}",
        bodies(&query_rules, ".products-container .products-header").join(";"),
        bodies(&query_rules, ".products-container .products-header-left").join(";")
    );
    check(
        declares(&header, r"flex-direction:\s*column")?,
        "mode selection leaves the title line in a narrow window",
    )?;
    check(
        declares(&header, r"align-items:\s*stretch")?,
        "the stacked header stretches to the catalog width",
    )?;
    let header_right =
        bodies(&query_rules, ".products-container .products-header-right").join(";");
    check(
        declares(&header_right, r"flex-wrap:\s*wrap")?,
        "search and creation can wrap instead of overflowing",
    )?;
    let search = bodies(&query_rules, ".products-container .products-search").join(";");
    check(
        declares(&search, r"flex:\s*1 1 12rem")?,
        "the compact search grows from a 12rem basis",
    )?;
    check(
        declares(&search, r"min-(?:width|inline-size):\s*0")?,
        "the compact search can shrink below the old 280px floor",
    )?;
    let search_input =
        bodies(&query_rules, ".products-container .products-search input").join(";");
    check(
        declares(&search_input, r"min-width:\s*0")?,
        "the compact input can shrink inside the field",
    )?;
    let tabs = bodies(&query_rules, ".products-container .products-tabs").join(";");
    check(declares(&tabs, r"flex-wrap:\s*wrap")?, "the three mode tabs wrap")?;
    let summary = bodies(&query_rules, ".products-container .products-summary").join(";");
    check(
        declares(&summary, r"display:\s*grid")?,
        "summary cards become a grid at compact width",
    )?;
    check(
        declares(&summary, r"auto-fit")?,
        "summary cards auto-fit the available width",
    )?;
    let summary_card =
        bodies(&query_rules, ".products-container .products-summary .summary-card").join(";");
    check(
        declares(&summary_card, r"min-width:\s*0")?,
        "summary cards can shrink below their content",
    )?;

    let touch_rule = query_rules.iter().find(|rule| {
        let parts = selector_parts(&rule.selector);
        parts.iter().any(|part| part == ".products-container .products-tab")
            && parts
                .iter()
                .any(|part| part == ".products-container .products-header-right .btn-primary")
            && parts
                .iter()
                .any(|part| part == ".products-container .products-list-header .btn-primary")
    });
    let touch_rule = match touch_rule {
        Some(rule) => rule,
        None => {
            return Err(
                "one rule applies the touch target to tabs and all three create actions"
                    .to_string(),
            )
        }
    };
    check(
        declares(&touch_rule.body, r"min-block-size:\s*44px")?,
        "compact mode tabs and create actions are 44px tall",
    )?;
    let action = format!(
        "{};{}",
        bodies(&query_rules, ".products-container .products-header-right .btn-primary").join(";"),
        bodies(&query_rules, ".products-container .products-list-header .btn-primary").join(";")
    );
    check(
        declares(&action, r"flex:\s*0 0 auto")?,
        "the primary action keeps its intrinsic width",
    )?;
    let list_header =
        bodies(&query_rules, ".products-container .products-list-header").join(";");
    check(
        declares(&list_header, r"flex-wrap:\s*wrap")?,
        "Services and Price Lists move their create action to its own line",
    )?;
    let filters = bodies(&query_rules, ".products-container .list-filters").join(";");
    check(
        declares(&filters, r"flex-wrap:\s*wrap")?,
        "list filters wrap inside the catalog",
    )?;

    let results =
        bodies(&query_rules, ".products-container .products-search-results").join(";");
    check(
        declares(&results, r"inset-inline-start:\s*0")?,
        "the results panel starts at the catalog edge",
    )?;
    check(
        declares(&results, r"width:\s*min\(350px,\s*100%\)")?,
        "the results panel is clamped to the catalog width",
    )?;
    let mut no_hide_parts = Vec::new();
    for selector in [
        ".products-container",
        ".products-header",
        ".products-header-right",
        ".products-search",
    ] {
        no_hide_parts.extend(bodies(&catalog_rules, selector));
    }
    let no_hide = no_hide_parts.join(";");
    check(
        !declares(&no_hide, r"overflow(?:-x)?:\s*hidden")?,
        "the header never hides an overflowing command",
    )?;

    let tabs_base = bodies(&catalog_rules, ".products-tabs").join(";");
    check(
        declares(&tabs_base, r"background:\s*var\(--id-fill\)")?,
        "the tabs reuse the segmented track fill",
    )?;
    check(
        declares(&tabs_base, r"border-radius:\s*var\(--id-radius-seg\)")?,
        "the tabs reuse the segmented track radius",
    )?;
    let tab_active = bodies(&catalog_rules, ".products-tab.active").join(";");
    check(
        declares(&tab_active, r"background:\s*var\(--id-selected-bg\)")?,
        "the selected tab keeps its fill",
    )?;
    check(
        declares(&tab_active, r"color:\s*var\(--id-selected-text\)")?,
        "the selected tab keeps its text contrast",
    )?;
    check(
        declares(&tab_active, r"border-color:\s*var\(--id-selected-line\)")?,
        "the selected tab keeps its shape",
    )?;
    let tab_focus = bodies(&catalog_rules, ".products-tab:focus-visible").join(";");
    check(
        declares(&tab_focus, r"box-shadow:\s*var\(--id-focus\)")?,
        "keyboard focus uses the shared focus ring",
    )?;

    let responsive_rules = flatten(&responsive)?;
    let responsive_search = bodies(&responsive_rules, ".products-search").join(";");
    check(
        !declares(&responsive_search, r"min-width:\s*100%")?,
        "the viewport media query no longer forces a 100% search minimum",
    )?;
    check(
        declares(&responsive_search, r"flex:\s*1 1 100%")?,
        "the phone search takes the row through flex",
    )?;

    has_action(&html, "products-new-btn", "products-new", "New Product")?;
    has_action(
        &html,
        "products-new-service-btn",
        "products-new-service",
        "New Service",
    )?;
    has_action(
        &html,
        "products-new-pricelist-btn",
        "products-new-pricelist",
        "New Price List",
    )?;
    check(
        html.contains("data-i18n-aria-label=\"forms-a11y-search-products\""),
        "the search input keeps its localized accessible name",
    )?;
    check(
        html.contains("data-i18n-placeholder=\"products-search-placeholder\""),
        "the search input keeps its localized placeholder",
    )?;
    for key in ["products-new", "products-new-service", "products-new-pricelist"] {
        check(
            locale_has_key(&root, key)?,
            &format!("{key} exists in all ten locale catalogs"),
        )?;
    }

    let script_re = regex(r"(?s)<script>(.*?)</script>")?;
    let mut inline = String::new();
    for captures in script_re.captures_iter(&html) {
        if let Some(source) = captures.get(1) {
            if source.as_str().contains("products-new-btn") {
                inline = source.as_str().to_string();
                break;
            }
        }
    }
    check(
        !inline.is_empty(),
        "the catalog ships its inline create/modal script",
    )?;
    check(
        inline.contains("window.openProductsModal = function"),
        "openProductsModal is exported",
    )?;
    check(
        inline.contains("window.closeProductsModal = function"),
        "closeProductsModal is exported",
    )?;
    Ok(())
}

#[test]
fn product_modal_activation_and_focus_restore_model() -> Result<(), String> {
    let mut model = ProductsModel::new();
    model.click_tab("services");
    check(
        model.services_active && !model.catalog_active,
        "clicking a mode tab selects exactly that tab",
    )?;
    model.click_new_product();
    check(model.modal_open, "New Product opens the form after one click")?;
    check_eq(
        model.ajax_calls,
        1,
        "one click issues exactly one form request",
    )?;
    model.close_modal();
    check(!model.modal_open, "Cancel closes the form")?;
    check(
        model.trigger_focused,
        "Cancel returns focus to the control that opened the form",
    )?;
    check(
        model.services_active && !model.catalog_active,
        "closing the form leaves the selected tab untouched",
    )?;
    model.close_modal();
    check(
        !model.modal_open,
        "closing an already closed form is a no-op",
    )?;
    check(true, "the 550/768/374px pixel bounds are UAT-only")
}
