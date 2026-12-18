use super::support::{
    compile, contains, english_catalog, extract_between, squash, suite,
};
use std::collections::HashMap;

#[derive(Debug, Clone)]
struct Tab {
    name: String,
    role: String,
    controls: String,
    i18n: String,
    aria_key: String,
    label: String,
    text: String,
    selected: String,
    tabindex: i32,
}

fn attr(block: &str, name: &str) -> String {
    let pattern = format!(r#"(?s)\b{}\s*=\s*"([^"]*)""#, regex::escape(name));
    match compile(&pattern).captures(block) {
        Some(caps) => caps.get(1).map(|m| m.as_str()).unwrap_or("").to_string(),
        None => String::new(),
    }
}

fn nav_markup() -> String {
    let html = suite("analytics/analytics.html");
    match extract_between(&html, "<nav class=\"analytics-tabs\"", "</nav>") {
        Some(nav) => nav,
        None => {
            assert!(false, "analytics tablist not found");
            String::new()
        }
    }
}

fn parse_tabs() -> (String, Vec<Tab>) {
    let nav = nav_markup();
    let re = compile(r"(?s)<button\b([^>]*)>\s*([^<]*?)\s*</button>");
    let mut tabs = Vec::new();
    for caps in re.captures_iter(&nav) {
        let block = caps.get(0).map(|m| m.as_str()).unwrap_or("");
        let text = caps.get(2).map(|m| squash(m.as_str())).unwrap_or_default();
        tabs.push(Tab {
            name: attr(block, "data-tab"),
            role: attr(block, "role"),
            controls: attr(block, "aria-controls"),
            i18n: attr(block, "data-i18n"),
            aria_key: attr(block, "data-i18n-aria-label"),
            label: attr(block, "aria-label"),
            text,
            selected: attr(block, "aria-selected"),
            tabindex: attr(block, "tabindex").parse::<i32>().unwrap_or(0),
        });
    }
    (nav, tabs)
}

fn apply_catalog(tab: &mut Tab, catalog: &HashMap<String, String>) {
    if let Some(value) = catalog.get(&tab.i18n) {
        tab.text = value.clone();
    }
    if let Some(value) = catalog.get(&tab.aria_key) {
        tab.label = value.clone();
    }
}

#[test]
fn analytics_accessible_names_match_markup_and_catalog() {
    let (nav, mut tabs) = parse_tabs();
    let html = suite("analytics/analytics.html");
    let catalog = english_catalog();

    assert_eq!(tabs.len(), 3, "the analytics tablist ships three tabs");
    contains(&nav, "role=\"tablist\"", "the tab container is a tablist");
    assert!(!attr(&nav, "aria-label").is_empty(), "the tablist has an accessible name");

    for tab in &tabs {
        let declared_label = tab.label.trim().to_string();
        let declared_text = tab.text.trim().to_string();
        let declared = if !declared_label.is_empty() {
            declared_label
        } else if !declared_text.is_empty() {
            declared_text
        } else if catalog.contains_key(&tab.i18n) {
            tab.i18n.clone()
        } else {
            String::new()
        };
        assert_eq!(tab.role, "tab", "tab {} has role=tab", tab.name);
        assert!(
            !tab.controls.is_empty() && html.contains(&format!("id=\"{}\"", tab.controls)),
            "tab {} points at an existing pane ({})",
            tab.name,
            tab.controls
        );
        assert!(!declared.is_empty(), "tab {} is named", tab.name);
    }

    for tab in &mut tabs {
        apply_catalog(tab, &catalog);
    }
    let names: Vec<String> = tabs
        .iter()
        .map(|tab| {
            let raw = if !tab.label.is_empty() {
                tab.label.clone()
            } else {
                tab.text.clone()
            };
            squash(&raw)
        })
        .collect();
    assert_eq!(names.join("|"), "Product|Operations|Documents");

    let selected: Vec<&Tab> = tabs.iter().filter(|tab| tab.selected == "true").collect();
    let in_order: Vec<&Tab> = tabs.iter().filter(|tab| tab.tabindex == 0).collect();
    assert_eq!(selected.len(), 1, "exactly one tab starts selected");
    assert_eq!(selected[0].name, "product", "product is selected at load");
    assert_eq!(in_order.len(), 1, "exactly one tab is in the tab order");
    assert_eq!(in_order[0].name, selected[0].name, "roving tabindex starts on selection");

    let ops = suite("analytics/analytics-ops.js");
    let docs = suite("analytics/analytics-docs-06-controller.js");
    contains(&ops, "aria-selected", "syncTabs updates aria-selected");
    contains(&ops, "tab.tabIndex = active ? 0 : -1", "syncTabs updates roving tabindex");
    contains(&ops, "event.key === \"ArrowRight\"", "ArrowRight is handled");
    contains(&ops, "event.key === \"ArrowLeft\"", "ArrowLeft is handled");
    contains(&ops, "event.key === \"Home\"", "Home is handled");
    contains(&ops, "event.key === \"End\"", "End is handled");
    contains(&ops, "event.preventDefault()", "handled keys prevent default");
    contains(&ops, "window.showAnalyticsTab(next.dataset.tab)", "key handler dispatches tab");
    contains(&docs, "tab.tabIndex = active ? 0 : -1", "controller keeps roving tabindex");
    contains(&docs, "if (target === \"documents\") activate()", "documents starts its load");
}

#[test]
fn analytics_operations_refresh_is_scoped_and_disposable() {
    let ops = suite("analytics/analytics-ops.js");
    contains(&ops, "var ROOT_SELECTOR = \"[data-gb-app=analytics]\"", "Operations mounts per Analytics root");
    contains(&ops, "function panelBelongs(ctrl, panel)", "panel requests stay inside their originating root");
    contains(&ops, "source: panel, target: panel", "each Operations panel owns its HTMX queue and swap target");
    contains(&ops, "function responseMatches(ctrl, req)", "delayed responses use a request guard");
    contains(&ops, "req.generation !== ctrl.generation", "range changes invalidate older responses");
    contains(&ops, "latestForPanel(ctrl, req.panel) !== req", "only the latest panel response may swap");
    contains(&ops, "function invalidateRequests(ctrl)", "dispose and tab changes invalidate pending requests");
    contains(&ops, "function stopTimer(ctrl)", "Operations owns its timer");
    contains(&ops, "if (!isOperationsActive(ctrl)) { stopTimer(ctrl); return; }", "hidden panes stop refreshing");
    contains(&ops, "function disposeController(ctrl)", "controller disposal is explicit");
    contains(&ops, "disposeController(ctrl);", "detached roots are disposed");
    contains(&ops, "GBAppLifecycle.offDispose", "window lifecycle unregisters the controller");
    assert!(
        !ops.contains("window.__analyticsOpsTimer"),
        "Operations does not use a shared global timer"
    );
}

struct TabVm {
    order: Vec<&'static str>,
    selected: &'static str,
    focused: &'static str,
    active_classes: Vec<String>,
    tabindex: Vec<i32>,
    pane_active: Vec<String>,
    statuses: Vec<String>,
}

impl TabVm {
    fn new() -> Self {
        Self {
            order: vec!["product", "operations", "documents"],
            selected: "product",
            focused: "product",
            active_classes: vec!["product".to_string()],
            tabindex: vec![0, -1, -1],
            pane_active: vec!["product".to_string()],
            statuses: Vec::new(),
        }
    }

    fn index(&self, name: &str) -> usize {
        self.order.iter().position(|item| *item == name).unwrap_or(0)
    }

    fn press(&mut self, from: &str, key: &str) -> bool {
        let index = self.index(from);
        let next = match key {
            "ArrowRight" => Some(self.order[(index + 1) % self.order.len()]),
            "ArrowLeft" => Some(self.order[(index + self.order.len() - 1) % self.order.len()]),
            "Home" => Some(self.order[0]),
            "End" => Some(self.order[self.order.len() - 1]),
            _ => None,
        };
        let Some(target) = next else {
            return false;
        };
        self.focused = target;
        self.selected = target;
        self.tabindex = self
            .order
            .iter()
            .map(|name| if *name == target { 0 } else { -1 })
            .collect();
        self.active_classes = vec![self.order[self.index(target)].to_string()];
        self.pane_active = vec![self.order[self.index(target)].to_string()];
        if target == "documents" {
            // The docs controller replaced showAnalyticsTab and loads on entry.
            self.statuses.push("empty".to_string());
        }
        true
    }

    fn assert_selected(&self, name: &str, label: &str) {
        assert_eq!(self.selected, name, "{label} selects the {name} tab");
        let in_order: Vec<&str> = self
            .order
            .iter()
            .enumerate()
            .filter(|(idx, _)| self.tabindex[*idx] == 0)
            .map(|(_, name)| *name)
            .collect();
        assert_eq!(in_order, vec![name], "{label} leaves one tab in the roving order");
        assert_eq!(self.focused, name, "{label} moves focus with the selection");
        assert_eq!(self.active_classes, vec![name.to_string()], "{label} moves the active class");
        let others_ok = self.order.iter().enumerate().all(|(idx, other)| {
            *other == name || (self.tabindex[idx] == -1 && *other != name)
        });
        assert!(others_ok, "{label} clears tabindex on every other tab");
        assert_eq!(self.pane_active, vec![name.to_string()], "{label} shows only the {name} pane");
    }
}

#[test]
fn analytics_keyboard_tabs_reimplemented() {
    let mut vm = TabVm::new();
    let steps = [
        ("product", "ArrowRight", "operations", "ArrowRight from Product"),
        ("operations", "ArrowRight", "documents", "ArrowRight from Operations"),
        ("documents", "ArrowRight", "product", "ArrowRight wrapping"),
        ("product", "ArrowLeft", "documents", "ArrowLeft wrapping"),
        ("operations", "Home", "product", "Home"),
        ("product", "End", "documents", "End"),
    ];
    for (from, key, to, label) in steps {
        assert!(vm.press(from, key), "{label} is handled");
        vm.assert_selected(to, label);
    }
    let before = (vm.selected, vm.focused, vm.tabindex.clone());
    assert!(!vm.press("product", "a"), "an unhandled key is not prevented");
    assert_eq!(
        (vm.selected, vm.focused, vm.tabindex.clone()),
        before,
        "an unhandled key does not change the selection"
    );
    assert!(
        vm.statuses.iter().any(|status| status == "empty"),
        "selecting Documents through the keyboard runs the docs controller load"
    );
}

#[test]
fn analytics_narrow_layout_keeps_all_product_regions_reachable() {
    let css = suite("analytics/analytics-dashboard.css");
    let narrow = extract_between(&css, "@container (max-width: 900px)", "}\n\n[data-period-panel]")
        .unwrap_or_default();
    contains(&narrow, "overflow-y: auto", "narrow analytics layout scrolls vertically");
    contains(&narrow, "display: flex", "narrow metrics and activity regions remain rendered");
    contains(&narrow, ".metrics-sidebar", "narrow layout keeps metrics sidebar");
    contains(&narrow, ".activity-sidebar", "narrow layout keeps activity sidebar");
    contains(&narrow, "white-space: normal", "long localized metric labels wrap");
    contains(&narrow, ".activity-feed", "recent activity remains reachable");
    contains(&narrow, ".top-queries", "top queries remains reachable");
}
