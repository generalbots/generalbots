use super::sheet_audit_ui_impl::{jump_simulation, local_watch_value, selection_ref};
use super::support::{
    count_matches, forbid_match, locale_catalog, require_match, require_text, suite, LOCALES,
};

const PANEL: &str = "sheet/js/modules-sheet-advanced/27_audit_panel.js";
const SECTIONS: &str = "sheet/js/modules-sheet-advanced/28_audit_sections.js";
const SECTIONS2: &str = "sheet/js/modules-sheet-advanced/28a_audit_sections2.js";

#[test]
fn open_builds_accessible_dialog_shell_with_seven_tabs() {
    let panel = suite(PANEL);
    require_text(&panel, "panel = element(\"section\", \"sheet-audit-dialog\");", "panel element");
    require_text(&panel, "panel.id = \"sheet-audit-dialog\";", "panel id");
    require_text(&panel, "panel.setAttribute(\"role\", \"dialog\");", "dialog role");
    require_text(&panel, "panel.setAttribute(\"aria-modal\", \"true\");", "aria-modal");
    require_text(
        &panel,
        "panel.setAttribute(\"aria-labelledby\", \"sheet-audit-title\");",
        "labelled by title",
    );
    require_text(&panel, "p.style.display = \"block\";", "open shows dialog");
    require_text(&panel, "panel.style.display = \"none\";", "initial/close hidden state");
    require_text(&panel, "element(\"button\", \"sheet-audit-tab\",", "tab class");
    require_text(&panel, "element(\"section\", \"sheet-audit-section\");", "section class");
    assert_eq!(count_matches(&panel, "{ id: \""), 7, "seven tab definitions");
    require_text(&panel, "var statusNode = element(\"p\", \"sheet-audit-status\", statusText);", "status node");
    require_text(&panel, "statusNode.setAttribute(\"role\", \"status\");", "status role");
    require_text(&panel, "statusNode.setAttribute(\"aria-live\", \"polite\");", "polite live region");
    require_text(&panel, "var note = element(\"p\", \"sheet-audit-local-note\",", "local-only caveat");
    require_text(&panel, "title.id = \"sheet-audit-title\";", "title id");
}

#[test]
fn every_tab_label_uses_catalog_key_with_english_fallback() {
    let panel = suite(PANEL);
    let tabs = [
        ("sheet-audit-tab-trace", "Trace"),
        ("sheet-audit-tab-evaluate", "Evaluate"),
        ("sheet-audit-tab-watch", "Watch"),
        ("sheet-audit-tab-errors", "Errors"),
        ("sheet-audit-tab-cycles", "Circular refs"),
        ("sheet-audit-tab-text", "Formula text"),
        ("sheet-audit-tab-map", "Dependency map"),
    ];
    for (key, fallback) in tabs {
        require_text(
            &panel,
            &format!("key: \"{key}\", fallback: \"{fallback}\""),
            &format!("tab definition {key}"),
        );
    }
    for key in [
        "sheet-audit-title",
        "sheet-audit-local-note",
        "sheet-audit-status-ready",
    ] {
        require_match(
            &panel,
            &format!(r#"t\("{key}",\s*"[^"]+""#),
            &format!("literal lookup with fallback for {key}"),
        );
    }
    forbid_match(
        &panel,
        r#"t\(\s*[(]?["'][^"']*["']\s*\+"#,
        "no dynamic key concatenation in translator calls",
    );
    let required_keys = [
        "sheet-audit-tab-trace",
        "sheet-audit-tab-evaluate",
        "sheet-audit-tab-watch",
        "sheet-audit-tab-errors",
        "sheet-audit-tab-cycles",
        "sheet-audit-tab-text",
        "sheet-audit-tab-map",
        "sheet-audit-title",
        "sheet-audit-local-note",
        "sheet-audit-status-ready",
        "sheet-audit-watch-add",
        "sheet-audit-watch-remove",
        "sheet-audit-watch-refresh",
        "sheet-audit-watch-updated",
        "sheet-audit-errors-scan",
        "sheet-audit-errors-summary",
        "sheet-audit-cycles-scan",
        "sheet-audit-cycles-summary",
        "sheet-audit-cause-div0",
        "sheet-audit-fix-cycle",
    ];
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "sheet-audit.ftl");
        for key in required_keys {
            require_match(
                &catalog,
                &format!(r"(?m)^{key}\s*=\s*\S"),
                &format!("{locale} catalog defines {key}"),
            );
        }
    }
}

#[test]
fn switch_tab_and_close_toggle_update_visibility_and_focus() {
    let panel = suite(PANEL);
    require_text(&panel, "activeTab = id;", "active tab stored");
    require_text(
        &panel,
        "button.setAttribute(\"aria-selected\", selected ? \"true\" : \"false\");",
        "aria-selected updated",
    );
    require_text(&panel, "button.tabIndex = selected ? 0 : -1;", "tab order updated");
    require_text(
        &panel,
        "section.hidden = section.id !== \"sheet-audit-section-\" + id;",
        "only active section visible",
    );
    require_text(&panel, "if (tab) tab.focus();", "selected tab focused");
    require_text(&panel, "if (event.key === \"Escape\") {", "Escape handled");
    require_text(&panel, "event.preventDefault();", "Escape default prevented");
    require_text(&panel, "closePanel();", "Escape closes panel");
    require_text(&panel, "close.addEventListener(\"click\", closePanel);", "close button closes");
    require_text(
        &panel,
        "if (panel && panel.isConnected && panel.style.display !== \"none\") closePanel();",
        "toggle closes when visible",
    );
    require_text(&panel, "else open(trigger);", "toggle opens when hidden");
}

#[test]
fn selection_ref_and_jump_to_translate_coordinates() {
    assert_eq!(selection_ref(Some((3, 2))), "C4");
    assert_eq!(selection_ref(Some((0, 0))), "A1");
    assert_eq!(selection_ref(None), "");
    let panel = suite(PANEL);
    require_text(&panel, "if (!sel || !window.SheetAuditGraph) return \"\";", "empty selection");
    require_text(&panel, "var ref = G.colName(sel.startCol) + (sel.startRow + 1);", "A1 ref");
    require_text(
        &panel,
        "return full && sheetPrefix && full.indexOf(sheetPrefix) === 0 ? ref : (full || ref);",
        "local ref strips sheet prefix",
    );

    let (switches, ranges) = jump_simulation(Some((1, 2, 3)), 0);
    assert_eq!(switches, vec![1]);
    assert_eq!(ranges, vec![[2, 3, 2, 3]]);
    let (switches, ranges) = jump_simulation(None, 0);
    assert!(switches.is_empty() && ranges.is_empty());
    let sections = suite(SECTIONS);
    require_text(&sections, "function jumpTo(target) {", "jumpTo defined");
    require_text(&sections, "if (!target) return;", "null target ignored");
    require_text(&sections, "window.SheetTabs.switchWorksheet(target.sheetIdx);", "cross-sheet switch");
    require_text(
        &sections,
        "window.SheetAdvanced.setRange(target.row, target.col, target.row, target.col);",
        "single-cell range selected",
    );
}

#[test]
fn watch_list_pins_displays_and_removes_cells() {
    let sections2 = suite(SECTIONS2);
    require_text(&sections2, "var input = node(\"input\", \"sheet-audit-input\");", "watch input");
    require_text(&sections2, "t(\"sheet-audit-watch-add\", \"Add watch\")", "add watch button");
    require_text(&sections2, "var target = S.resolveRef(ctx, input.value.trim());", "resolves input");
    require_text(
        &sections2,
        "current.push({ sheetIdx: target.sheetIdx, row: target.row, col: target.col });",
        "pin stored as coordinates",
    );
    require_text(&sections2, "node(\"span\", \"sheet-audit-watch-ref\", row.ref)", "watch ref rendered");
    require_text(&sections2, "node(\"span\", \"sheet-audit-watch-value\", row.value)", "watch value rendered");
    require_text(&sections2, "t(\"sheet-audit-watch-remove\", \"Remove watch\")", "remove button");
    require_text(
        &sections2,
        "return !(item.sheetIdx === row.item.sheetIdx && item.row === row.item.row && item.col === row.item.col);",
        "removal filters exact coordinate",
    );
    require_text(&sections2, "if (!cell.formula || !window.SheetAuditEval) return cell.value == null ? \"\" : String(cell.value);", "cached value path");
    require_text(&sections2, "var evaluated = window.SheetAuditEval.evaluate(cell.formula,", "pinned formula evaluated");
    assert_eq!(local_watch_value("41", ""), "41");
    assert_eq!(local_watch_value("stale", "=2+3"), "5");
}

#[test]
fn refresh_watch_reports_clock_time_in_polite_status() {
    let sections2 = suite(SECTIONS2);
    require_text(&sections2, "t(\"sheet-audit-watch-refresh\", \"Refresh watch\")", "refresh button");
    require_text(&sections2, "t(\"sheet-audit-watch-updated\", \"Watch list refreshed at {time}.\",", "clock status key");
    require_text(&sections2, "typeof window.gbFormatTime === \"function\" ? window.gbFormatTime(new Date()) : \"\"", "formatted time");
    let panel = suite(PANEL);
    require_text(&panel, "statusNode.setAttribute(\"role\", \"status\");", "polite status role");
    require_text(&panel, "statusNode.setAttribute(\"aria-live\", \"polite\");", "polite live");
}

#[test]
fn error_and_cycle_scan_buttons_classify_and_navigate() {
    let sections2 = suite(SECTIONS2);
    require_text(&sections2, "t(\"sheet-audit-errors-scan\", \"Scan for errors\")", "error scan button");
    require_text(&sections2, "window.SheetAuditGraph.inspectErrors(fresh.graph, evalIssues(fresh))", "errors classified");
    require_text(&sections2, "t(\"sheet-audit-errors-summary\", \"{count} errors found.\",", "summary status");
    require_text(&sections2, "node(\"div\", \"sheet-audit-error-item\")", "error row class");
    require_text(&sections2, "node(\"span\", \"sheet-audit-error-type\", error.type)", "error type rendered");
    require_text(&sections2, "t(error.causeKey, error.causeFallback)", "local cause explanation");
    require_text(&sections2, "t(error.fixKey, error.fixFallback)", "suggested fix rendered");
    require_text(&sections2, "t(\"sheet-audit-cycles-jump\", \"Jump to this cell\")", "jump button");
    require_text(&sections2, "var parsed = window.SheetAuditGraph.parseId(error.id);", "jump parses id");
    require_text(&sections2, "t(\"sheet-audit-cycles-scan\", \"Detect circular references\")", "cycle scan button");
    require_text(&sections2, "t(\"sheet-audit-cycles-summary\", \"{count} circular reference chain(s) found.\",", "cycle summary");
    require_text(&sections2, "node(\"div\", \"sheet-audit-cycle-item\")", "cycle row class");
    let catalog = locale_catalog("en", "sheet-audit.ftl");
    for key in ["sheet-audit-errors-summary", "sheet-audit-cause-div0", "sheet-audit-fix-cycle"] {
        require_match(
            &catalog,
            &format!(r"(?m)^{key}\s*=\s*\S"),
            &format!("catalog key {key}"),
        );
    }
}

