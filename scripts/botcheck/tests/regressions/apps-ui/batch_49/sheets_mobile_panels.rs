//! Port of `botui/ui/suite/tests/issue_3795_sheets_mobile_panels_offline.js`.

use super::css::{parse_css_rules, px_value, Rule};
use super::dom::{query_value, Dom};
use super::support::{read, read_suite, regex, require_match, require_text, suite_path};
use std::path::PathBuf;

struct Fixture {
    dom: Dom,
    main: usize,
    sidebar: usize,
    toggle: usize,
    close: usize,
    files_content: usize,
    panels_content: usize,
    files_tab: usize,
    panels_tab: usize,
    tabs: usize,
    files_body: usize,
    panel_buttons: Vec<usize>,
}

fn linked_stylesheets(html: &str) -> Vec<String> {
    let tag_re = regex(r"(?i)<link\b[^>]*>");
    let rel_re = regex(r#"(?i)\brel\s*=\s*["']?stylesheet"#);
    let href_re = regex(r#"(?i)\bhref\s*=\s*["']([^"']+)["']"#);
    let mut out = Vec::new();
    for tag in tag_re.find_iter(html) {
        let text = tag.as_str();
        if !rel_re.is_match(text) {
            continue;
        }
        if let Some(caps) = href_re.captures(text) {
            if let Some(href) = caps.get(1) {
                let clean = href.as_str().split('?').next().unwrap_or("");
                out.push(clean.to_string());
            }
        }
    }
    out
}

fn resolve_suite_href(href: &str) -> Option<PathBuf> {
    if let Some(rest) = href.strip_prefix("/suite/") {
        Some(suite_path(rest))
    } else if let Some(rest) = href.strip_prefix("./") {
        Some(suite_path(rest))
    } else {
        None
    }
}

fn build_fixture(panel_count: usize) -> Fixture {
    let mut dom = Dom::new();
    let body = dom.add("body", "", &[], None, &[]);
    let app = dom.add("div", "sheet-app", &["gb-app", "sheet-app"], Some(body), &[]);
    let toolbar = dom.add("div", "", &["sheet-toolbar"], Some(app), &[("role", "toolbar")]);
    let toolbar_left = dom.add("div", "", &["toolbar-left"], Some(toolbar), &[]);
    let toggle = dom.add(
        "button",
        "sheetSidebarToggle",
        &["btn-icon", "gb-mobile-sidebar-toggle"],
        Some(toolbar_left),
        &[("aria-controls", "sheet-sidebar"), ("aria-expanded", "false")],
    );
    let main = dom.add("div", "", &["sheet-main"], Some(app), &[]);
    dom.add(
        "div",
        "sheetSidebarBackdrop",
        &["sheet-backdrop"],
        Some(main),
        &[("aria-hidden", "true")],
    );
    let sidebar = dom.add(
        "aside",
        "sheet-sidebar",
        &["sheet-sidebar"],
        Some(main),
        &[(
            "style",
            "width:240px;background:var(--sheet-bg);border-right:1px solid var(--sheet-border);display:flex;flex-direction:column;",
        )],
    );
    let tabs = dom.add(
        "div",
        "",
        &["sidebar-tabs"],
        Some(sidebar),
        &[("style", "display:flex;border-bottom:1px solid var(--sheet-border);")],
    );
    let close = dom.add(
        "button",
        "sheetSidebarClose",
        &["btn-icon", "gb-mobile-sidebar-toggle", "gb-mobile-sidebar-close"],
        Some(tabs),
        &[],
    );
    let files_tab = dom.add(
        "button",
        "",
        &["sidebar-tab", "active"],
        Some(tabs),
        &[("data-sidebar-tab", "files")],
    );
    let panels_tab = dom.add(
        "button",
        "",
        &["sidebar-tab"],
        Some(tabs),
        &[("data-sidebar-tab", "panels")],
    );
    let files_content = dom.add(
        "div",
        "sidebar-files",
        &["sidebar-content"],
        Some(sidebar),
        &[("data-sidebar-content", "files")],
    );
    let files_body = dom.add(
        "div",
        "",
        &["ss-sidebar", "ss-sidebar-body"],
        Some(files_content),
        &[(
            "style",
            "padding:8px;display:flex;flex-direction:column;gap:8px;max-height:calc(100vh - 200px);overflow-y:auto;",
        )],
    );
    let panels_content = dom.add(
        "div",
        "sidebar-panels",
        &["sidebar-content"],
        Some(sidebar),
        &[
            ("data-sidebar-content", "panels"),
            (
                "style",
                "display:none;flex-direction:column;padding:8px;gap:6px;",
            ),
        ],
    );
    let mut panel_buttons = Vec::new();
    for _ in 0..panel_count {
        panel_buttons.push(dom.add(
            "button",
            "",
            &["sidebar-panel-btn"],
            Some(panels_content),
            &[],
        ));
    }
    dom.add(
        "div",
        "sheet-content",
        &["sheet-content"],
        Some(main),
        &[],
    );
    Fixture {
        dom,
        main,
        sidebar,
        toggle,
        close,
        files_content,
        panels_content,
        files_tab,
        panels_tab,
        tabs,
        files_body,
        panel_buttons,
    }
}

fn rendered(
    fixture: &Fixture,
    rules: &[Rule],
    node: usize,
    width: f64,
    height: f64,
    coarse: bool,
) -> bool {
    let mut current = Some(node);
    while let Some(index) = current {
        if query_value(rules, &fixture.dom, index, "display", width, height, coarse).as_deref()
            == Some("none")
        {
            return false;
        }
        let visibility =
            query_value(rules, &fixture.dom, index, "visibility", width, height, coarse);
        if matches!(visibility.as_deref(), Some("hidden") | Some("collapse")) {
            return false;
        }
        current = fixture.dom.nodes.get(index).and_then(|item| item.parent);
    }
    true
}

fn px(
    fixture: &Fixture,
    rules: &[Rule],
    node: usize,
    prop: &str,
    width: f64,
    height: f64,
    coarse: bool,
) -> Option<f64> {
    query_value(rules, &fixture.dom, node, prop, width, height, coarse)
        .and_then(|value| px_value(&value, width))
}

fn toggle_drawer(fixture: &mut Fixture, open: &mut bool, aria: &mut bool) {
    *open = !*open;
    *aria = *open;
    let main = fixture.main;
    fixture.dom.set_class(main, "sidebar-open", *open);
}

#[test]
fn shipped_markup_and_stylesheet_order_keep_the_sidebar_owner() {
    let html = read("botui/ui/suite/sheet/sheet.html");
    let stylesheets = linked_stylesheets(&html);
    let context_index = stylesheets
        .iter()
        .position(|href| href == "/suite/sheet/css/04_context_menus.css");
    let a11y_index = stylesheets
        .iter()
        .position(|href| href == "/suite/sheet/css/08_a11y.css");
    assert!(context_index.is_some() && a11y_index.is_some());
    assert!(
        context_index.unwrap_or(usize::MAX) < a11y_index.unwrap_or(0),
        "a11y stylesheet loads after the drawer contract"
    );
    require_match(&html, r#"(?is)<aside\b[^>]*id="sheet-sidebar"[\s\S]*?</aside>"#, "sidebar aside");
    let toggle = regex(r#"(?is)<button\b[^>]*id="sheetSidebarToggle"[\s\S]*?</button>"#);
    let toggle_match = toggle.find(&html).map(|item| item.as_str()).unwrap_or("");
    assert!(toggle_match.contains("aria-controls=\"sheet-sidebar\""));
    require_match(&html, r#"(?i)<div\b[^>]*class="[^"]*sheet-backdrop[^"]*"[^>]*>"#, "backdrop");
    require_text(&html, "data-sidebar-tab=\"files\"", "Files tab");
    require_text(&html, "data-sidebar-tab=\"panels\"", "Panels tab");
    require_text(&html, ">Files<", "Files label");
    require_text(&html, ">Panels<", "Panels label");
    let panel_count = html.matches("class=\"sidebar-panel-btn\"").count();
    assert!(
        panel_count >= 9,
        "at least the nine panel shortcuts stay in the Panels pane (found {panel_count})"
    );
}

#[test]
fn closed_drawer_keeps_sidebar_or_toggle_reachable_at_phone_and_regression_widths() {
    let html = read("botui/ui/suite/sheet/sheet.html");
    let panel_count = html.matches("class=\"sidebar-panel-btn\"").count();
    let mut fixture = build_fixture(panel_count);
    let mut rules = Vec::new();
    for href in linked_stylesheets(&html) {
        let path = match resolve_suite_href(&href) {
            Some(value) => value,
            None => continue,
        };
        if let Ok(css) = std::fs::read_to_string(&path) {
            rules.extend(parse_css_rules(&css));
        }
    }
    for width in [360.0, 390.0] {
        fixture.dom.set_class(fixture.main, "sidebar-open", false);
        let closed_toggle = rendered(&fixture, &rules, fixture.toggle, width, 900.0, true);
        let closed_sidebar = rendered(&fixture, &rules, fixture.sidebar, width, 900.0, true);
        assert!(
            closed_toggle || closed_sidebar,
            "at {width}px Files/Panels are never removed together with the toggle"
        );
        assert!(closed_toggle, "at {width}px the toggle is the visible way in");
        let toggle_w = px(&fixture, &rules, fixture.toggle, "width", width, 900.0, true)
            .unwrap_or(0.0);
        let toggle_h = px(&fixture, &rules, fixture.toggle, "height", width, 900.0, true)
            .unwrap_or(0.0);
        assert!(toggle_w >= 44.0 && toggle_h >= 44.0, "toggle is a 44x44 target at {width}px");
        let close_w = px(&fixture, &rules, fixture.close, "width", width, 900.0, true)
            .unwrap_or(0.0);
        let close_h = px(&fixture, &rules, fixture.close, "height", width, 900.0, true)
            .unwrap_or(0.0);
        assert!(close_w >= 44.0 && close_h >= 44.0, "close is a 44x44 target at {width}px");
    }
    for width in [761.0, 768.0, 800.0, 820.0, 821.0] {
        fixture.dom.set_class(fixture.main, "sidebar-open", false);
        let closed_toggle = rendered(&fixture, &rules, fixture.toggle, width, 900.0, true);
        let closed_sidebar = rendered(&fixture, &rules, fixture.sidebar, width, 900.0, true);
        assert!(closed_toggle || closed_sidebar);
        assert!(closed_sidebar, "at {width}px the persistent sidebar stays visible");
        let width_value = query_value(
            &rules,
            &fixture.dom,
            fixture.sidebar,
            "width",
            width,
            900.0,
            true,
        )
        .unwrap_or_default();
        let width_px = px_value(&width_value, width).unwrap_or(0.0);
        assert!(width_px >= 140.0, "persistent sidebar keeps usable width at {width}px");
    }
}

#[test]
fn mobile_drawer_toggle_and_geometry_at_360_and_390() {
    let html = read("botui/ui/suite/sheet/sheet.html");
    let panel_count = html.matches("class=\"sidebar-panel-btn\"").count();
    let mut fixture = build_fixture(panel_count);
    let mut rules = Vec::new();
    for href in linked_stylesheets(&html) {
        let path = match resolve_suite_href(&href) {
            Some(value) => value,
            None => continue,
        };
        if let Ok(css) = std::fs::read_to_string(&path) {
            rules.extend(parse_css_rules(&css));
        }
    }
    let mut open = false;
    let mut aria = false;
    assert!(!rendered(&fixture, &rules, fixture.sidebar, 360.0, 800.0, true));
    toggle_drawer(&mut fixture, &mut open, &mut aria);
    assert!(open && aria);
    assert!(rendered(&fixture, &rules, fixture.sidebar, 360.0, 800.0, true));
    assert!(rendered(&fixture, &rules, fixture.files_tab, 360.0, 800.0, true));
    assert!(rendered(&fixture, &rules, fixture.panels_tab, 360.0, 800.0, true));
    for tab in [fixture.files_tab, fixture.panels_tab] {
        let value = query_value(&rules, &fixture.dom, tab, "min-height", 360.0, 800.0, true)
            .unwrap_or_default();
        assert_eq!(value, "44px", "Files/Panels tabs are 44px targets");
    }
    assert_eq!(fixture.panel_buttons.len(), panel_count);
    for button in &fixture.panel_buttons {
        let value = query_value(&rules, &fixture.dom, *button, "min-height", 360.0, 800.0, true)
            .unwrap_or_default();
        assert_eq!(value, "44px", "panel shortcuts stay 44px targets");
    }
    for width in [360.0, 390.0] {
        fixture.dom.set_class(fixture.main, "sidebar-open", true);
        let sidebar_width =
            px(&fixture, &rules, fixture.sidebar, "width", width, 800.0, true).unwrap_or(0.0);
        let toggle_width =
            px(&fixture, &rules, fixture.toggle, "width", width, 800.0, true).unwrap_or(0.0);
        assert!(
            sidebar_width > 0.0
                && sidebar_width <= width
                && width - sidebar_width >= toggle_width,
            "drawer fits viewport and leaves room for toggle at {width}px"
        );
        let position =
            query_value(&rules, &fixture.dom, fixture.sidebar, "position", width, 800.0, true)
                .unwrap_or_default();
        assert_eq!(position, "absolute");
        let toolbar_height = 52.0;
        let toggle_top = (toolbar_height - toggle_width) / 2.0;
        assert!(toggle_top + toggle_width <= toolbar_height);
        let close_width =
            px(&fixture, &rules, fixture.close, "width", width, 800.0, true).unwrap_or(0.0);
        let tab_width = (sidebar_width - close_width) / 2.0;
        assert!(tab_width >= 44.0, "two 44px tabs fit beside close at {width}px");
    }
    let sidebar_overflow =
        query_value(&rules, &fixture.dom, fixture.sidebar, "overflow", 360.0, 800.0, true)
            .or_else(|| {
                query_value(
                    &rules,
                    &fixture.dom,
                    fixture.sidebar,
                    "overflow-y",
                    360.0,
                    800.0,
                    true,
                )
            })
            .unwrap_or_default();
    assert!(sidebar_overflow.contains("hidden"));
    for pane in [fixture.files_content, fixture.panels_content] {
        let overflow =
            query_value(&rules, &fixture.dom, pane, "overflow-y", 360.0, 800.0, true)
                .unwrap_or_default();
        assert!(overflow == "auto" || overflow == "scroll");
    }
    let flex = query_value(&rules, &fixture.dom, fixture.tabs, "flex", 360.0, 800.0, true)
        .unwrap_or_default();
    assert!(flex.starts_with("0 0 auto"));
    let body_max = query_value(&rules, &fixture.dom, fixture.files_body, "max-height", 360.0, 800.0, true)
        .unwrap_or_default();
    let body_overflow =
        query_value(&rules, &fixture.dom, fixture.files_body, "overflow-y", 360.0, 800.0, true)
            .unwrap_or_default();
    assert!(body_max.contains("none"));
    assert!(body_overflow.contains("visible"));

    toggle_drawer(&mut fixture, &mut open, &mut aria);
    assert!(!open && !aria);
    assert!(rendered(&fixture, &rules, fixture.toggle, 360.0, 800.0, true));
    assert!(!rendered(&fixture, &rules, fixture.sidebar, 360.0, 800.0, true));
    toggle_drawer(&mut fixture, &mut open, &mut aria);
    assert!(open && aria);
    assert!(rendered(&fixture, &rules, fixture.files_tab, 360.0, 800.0, true));
    assert!(rendered(&fixture, &rules, fixture.panels_tab, 360.0, 800.0, true));
}

#[test]
fn shipped_drawer_css_and_mobile_script_contract_matches() {
    let drawer = read_suite("sheet/css/04_context_menus.css");
    require_text(&drawer, "#sheet-app .sheet-sidebar {", "id-qualified drawer");
    require_text(&drawer, "display: flex !important;", "drawer display wins a11y");
    require_text(&drawer, "width: min(86vw, 320px) !important;", "drawer width");
    require_text(&drawer, "#sheet-app .sheet-sidebar { overflow: hidden; }", "single scroll owner");
    require_text(&drawer, "overflow-y: auto;", "pane scroll owner");
    require_text(&drawer, "max-height: none !important;", "nested scroller neutralised");
    require_text(&drawer, ".sidebar-tab, .sidebar-panel-btn { min-height: 44px;", "44px tabs and panels");
    require_text(&drawer, "width: 44px;\n        height: 44px;", "44px toggle");

    let a11y = read_suite("sheet/css/08_a11y.css");
    require_text(&a11y, "width: 180px !important;", "761-820 persistent width");
    require_match(&a11y, r"#3795", "a11y notes the drawer owner");

    let mobile = read_suite("sheet/sheet-inline/05_mobile.js");
    require_text(&mobile, "main.classList.toggle(\"sidebar-open\", open);", "drawer class toggle");
    require_text(&mobile, "setAttribute(\"aria-expanded\", open ? \"true\" : \"false\")", "aria-expanded");
    require_text(&mobile, "toggle.addEventListener(\"click\"", "toggle click");
    require_text(&mobile, "close.addEventListener(\"click\"", "close click");
    require_text(&mobile, "backdrop.addEventListener(\"click\"", "backdrop click");
    require_text(&mobile, "e.key === \"Escape\"", "escape closes");
}
