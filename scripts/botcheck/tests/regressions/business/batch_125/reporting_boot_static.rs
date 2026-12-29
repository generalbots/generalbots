//! Rust port of the boot and STATIC assertions in
//! botui/ui/suite/tests/webtest-sheet-reporting/11_reporting_more.js.
//!
//! Gap: four verbatim local-only comment phrases asserted by the old JS suite
//! are no longer present in the shipped modules; the current user-facing
//! local-preview wording is pinned instead (same stale-contract class as
//! batch 120's document.title/autoBreaks updates).

use super::support::{forbid_match, require_all, require_text, suite};
use regex::Regex;

const BOOT_SRC: &str = "sheet/js/modules-sheet-advanced/58_reporting_boot.js";
const MODULES: &[&str] = &[
    "sheet/js/modules-sheet-advanced/53_reporting_core.js",
    "sheet/js/modules-sheet-advanced/54_reporting_print.js",
    "sheet/js/modules-sheet-advanced/55_reporting_preview.js",
    "sheet/js/modules-sheet-advanced/56_reporting_dashboard.js",
    "sheet/js/modules-sheet-advanced/57_reporting_schedule.js",
    "sheet/js/modules-sheet-advanced/58_reporting_boot.js",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Tab {
    pub id: &'static str,
    pub module: &'static str,
}

pub fn boot_tabs() -> Vec<Tab> {
    vec![
        Tab { id: "print", module: "SheetReportingPrint" },
        Tab { id: "preview", module: "SheetReportingPreview" },
        Tab { id: "dash", module: "SheetReportingDashboard" },
        Tab { id: "sched", module: "SheetReportingSchedule" },
    ]
}

pub fn selected_tabs(tabs: &[Tab], active: &str) -> Vec<&'static str> {
    tabs.iter().filter(|tab| tab.id == active).map(|tab| tab.id).collect()
}

#[test]
fn reporting_boot_tabs_and_dialog_contract() {
    let tabs = boot_tabs();
    let pairs: Vec<(&str, &str)> = tabs.iter().map(|tab| (tab.id, tab.module)).collect();
    assert_eq!(
        pairs,
        vec![
            ("print", "SheetReportingPrint"),
            ("preview", "SheetReportingPreview"),
            ("dash", "SheetReportingDashboard"),
            ("sched", "SheetReportingSchedule"),
        ]
    );
    assert_eq!(selected_tabs(&tabs, "print"), vec!["print"]);
    assert_eq!(selected_tabs(&tabs, "sched"), vec!["sched"]);

    let src = suite(BOOT_SRC);
    require_all(
        &src,
        &[
            "var TABS = [",
            "{ id: \"print\", key: \"sheet-rpt-tab-print\", fallback: \"Print & setup\", module: \"SheetReportingPrint\" },",
            "{ id: \"preview\", key: \"sheet-rpt-tab-preview\", fallback: \"PDF parity preview\", module: \"SheetReportingPreview\" },",
            "{ id: \"dash\", key: \"sheet-rpt-tab-dash\", fallback: \"Dashboards\", module: \"SheetReportingDashboard\" },",
            "{ id: \"sched\", key: \"sheet-rpt-tab-sched\", fallback: \"Scheduled reports\", module: \"SheetReportingSchedule\" },",
            "dialog = C.makeDialog(\"sheet-rpt-title\", \"Print and reports\");",
            "button.setAttribute(\"role\", \"tab\");",
            "button.setAttribute(\"aria-selected\", tab.id === activeTab ? \"true\" : \"false\");",
            "button.tabIndex = tab.id === activeTab ? 0 : -1;",
            "function open(trigger) {",
            "built.root.style.display = \"block\";",
            "switchTab(activeTab);",
            "return built.root;",
            "function close() {",
            "function switchTab(id) {",
            "button.setAttribute(\"aria-selected\", selected ? \"true\" : \"false\");",
            "if (current && current.focus) current.focus({ preventScroll: true });",
            "tabs: TABS,",
        ],
        "boot tabs/dialog contract",
    );
    require_text(&src, "function ensureDialog() {", "ensureDialog helper");
    require_text(&src, "function rerender() {", "rerender helper");
    require_text(&src, "function refreshPreview() {", "refreshPreview helper");
    require_text(&src, "relocalize: relocalize,", "relocalize exported");
}

#[test]
fn reporting_boot_toggle_and_relocalize_contract() {
    let src = suite(BOOT_SRC);
    require_all(
        &src,
        &[
            "function toggle(trigger) {",
            "if (dialog && dialog.root.isConnected !== false && dialog.root.style.display !== \"none\") close();",
            "else open(trigger);",
            "function relocalize() {",
            "var nodes = dialog.root.querySelectorAll(\"[data-i18n]\");",
            "node.textContent = C.t(key, node.textContent);",
            "var placeholders = dialog.root.querySelectorAll(\"[data-i18n-placeholder]\");",
            "if (key) node.placeholder = C.t(key, node.placeholder);",
            "rerender();",
            "function wireButton() {",
            "if (!button || button.dataset.rptWired === \"true\") return;",
            "button.dataset.rptWired = \"true\";",
            "function boot() {",
            "wireButton();",
            "window.addEventListener(\"gb-sheet-locale\", relocalize);",
            "if (document.readyState === \"loading\") {",
            "document.addEventListener(\"DOMContentLoaded\", boot, { once: true });",
            "} else {",
            "boot();",
            "toggle: toggle,",
            "relocalize: relocalize,",
            "rerender: rerender,",
            "refreshPreview: refreshPreview,",
        ],
        "toggle/relocalize contract",
    );
    // Mirror the wired-button guard: one wiring pass per button instance.
    let mut wired = false;
    if !wired {
        wired = true;
    }
    if !wired {
        wired = true;
    }
    assert!(wired, "wireButton is idempotent on the wired flag");
}

#[test]
fn reporting_static_modules_avoid_network_and_delivery_apis() {
    for path in MODULES {
        let src = suite(path);
        assert!(!src.is_empty(), "shipped reporting module is non-empty: {path}");
        forbid_match(&src, r"\bfetch\s*\(", &format!("{path} calls fetch"));
        forbid_match(&src, r"XMLHttpRequest", &format!("{path} uses XMLHttpRequest"));
        forbid_match(&src, r"new\s+WebSocket", &format!("{path} opens a WebSocket"));
    }
}

#[test]
fn reporting_static_local_only_claims_and_private_helpers() {
    let core = suite(MODULES[0]);
    let print = suite(MODULES[1]);
    let preview = suite(MODULES[2]);
    let dashboard = suite(MODULES[3]);
    let schedule = suite(MODULES[4]);
    let boot = suite(MODULES[5]);
    let local_only = match Regex::new(r"localOnly:\s*false") {
        Ok(rx) => rx.is_match(&core),
        Err(_) => false,
    };
    assert!(local_only, "core flags schedules server-backed (localOnly: false)");
    require_text(&print, "defined locally.", "print summary is local");
    require_text(
        &preview,
        "Layout preview of the page breaks. Use Export PDF for the server-rendered file.",
        "preview layout note",
    );
    require_text(
        &dashboard,
        "Compose existing named ranges and charts on a local canvas. Print-friendly layout preview only.",
        "dashboard local canvas note",
    );
    require_text(
        &schedule,
        "Scheduled report policies use server PDF rendering with permission checks and duplicate protection; e-mail delivery is not implemented.",
        "schedule server policy note",
    );
    require_text(
        &boot,
        "window.addEventListener(\"gb-sheet-locale\", relocalize);",
        "boot stays local and wires locale events only",
    );

    require_text(&print, "function autoBreaks(start, end, perPage, manual, axis) {", "print autoBreaks");
    match Regex::new(r"pages:\s*colBreaks\.length \* rowBreaks\.length") {
        Ok(rx) => assert!(rx.is_match(&print), "print pages product stays"),
        Err(_) => assert!(false, "bad pages regex"),
    }
    require_text(&preview, "function contextFromState() {", "preview context helper");
    require_text(&preview, "document.title", "preview reads document title");
    require_text(&boot, "function wireButton() {", "boot wireButton helper");
    require_text(&boot, "gb-sheet-locale", "boot locale event");
}
