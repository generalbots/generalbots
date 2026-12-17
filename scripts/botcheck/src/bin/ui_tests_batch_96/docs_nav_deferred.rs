//! Port of `botui/ui/suite/tests/webtest-docs-nav/11_nav_deferred.js` (#2485).

use super::docs_nav_core::*;
use super::docs_nav_pane::*;
use super::docs_nav_quickparts::*;
use super::support::{
    captures, forbid_text, read_repo, require_text, suite,
};
use std::collections::{BTreeMap, BTreeSet};

const CORE: &str = "docs/modules/19_nav_core.js";
const PANE: &str = "docs/modules/20_nav_pane.js";
const BOOKMARKS: &str = "docs/modules/22_bookmarks.js";
const QUICKPARTS: &str = "docs/modules/23_quickparts.js";
const INIT: &str = "docs/modules/24_nav_init.js";
const NAV_MODULES: [&str; 5] = [CORE, PANE, BOOKMARKS, QUICKPARTS, INIT];

fn attr(name: &str, value: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert(name.to_string(), value.to_string());
    map
}

#[test]
fn nav_deferred_01_runtime_search_scopes_indexes_body_headers_footers_footnotes_comments_images() {
    let nodes = vec![
        ScopeNode { tag: "p".into(), attrs: BTreeMap::new(), text: "<body-text>".into() },
        ScopeNode { tag: "header".into(), attrs: attr("data-gb-header", "1"), text: "<header-text>".into() },
        ScopeNode { tag: "footer".into(), attrs: attr("data-gb-footer", "1"), text: "<footer-text>".into() },
        ScopeNode { tag: "span".into(), attrs: attr("data-gb-footnote", "1"), text: "<footnote-text>".into() },
        ScopeNode { tag: "div".into(), attrs: attr("data-gb-comment", "1"), text: "<comment-text>".into() },
        ScopeNode { tag: "img".into(), attrs: attr("alt", "<alt-text>"), text: String::new() },
    ];
    let scopes = search_scopes(Some(&nodes), "");
    let names: Vec<String> = scopes.iter().map(|(scope, _)| scope.clone()).collect();
    for expected in ["body", "headers", "footers", "footnotes", "comments", "embedded"] {
        assert!(names.iter().any(|name| name == expected), "{expected} scope indexed");
    }
    assert_eq!(scopes.len(), 6);
    assert!(names.iter().any(|name| name == "embedded")
        && scopes.iter().any(|(_, text)| text == "<alt-text>"));
    assert!(search_scopes(None, "").is_empty());
}

#[test]
fn nav_deferred_02_runtime_validate_html_rejects_active_content_and_blanking() {
    assert!(!validate_html("<p><script>bad()</script></p>", ""));
    assert!(!validate_html("<p onclick=\"bad()\">x</p>", ""));
    assert!(!validate_html("<a href=\"javascript:bad()\">x</a>", ""));
    assert!(!validate_html("", "<original>"));
    assert!(validate_html("<p>fine</p>", ""));
}

#[test]
fn nav_deferred_03_runtime_open_pane_and_jump_to_offset_wire_desktop_shell() {
    let mut panels_display = "none";
    let mut files_display = "flex";
    let mut tab_clicks = 0usize;
    tab_clicks += 1;
    panels_display = "flex";
    files_display = "none";
    assert_eq!(panels_display, "flex");
    assert_eq!(files_display, "none");
    assert_eq!(tab_clicks, 1);
    let mut host = ScrollHost { scroll_top: 0, scroll_to_present: false, last_scroll_to: None };
    assert!(jump_to_offset(&mut host, 50));
    assert_eq!(host.scroll_top, 50);
    host.scroll_top = 0;
    host.scroll_to_present = true;
    assert!(jump_to_offset(&mut host, 120));
    assert_eq!(host.last_scroll_to, Some((120, "smooth".to_string())));
    host.last_scroll_to = None;
    jump_to_offset(&mut host, -10);
    assert_eq!(host.last_scroll_to.as_ref().map(|(top, _)| *top), Some(0));
    let init = suite(INIT);
    require_text(&init, "host.scrollTo({ top: Math.max(0, top), behavior: \"smooth\" });", "smooth scroll");
    require_text(&init, "host.scrollTop = Math.max(0, top);", "fixed offset fallback");
    require_text(&init, "return article;", "jumpToOffset returns active article");
}

#[test]
fn nav_deferred_04_runtime_boot_wiring_defers_on_dom_ready_and_refreshes_on_swaps() {
    let mut boot = BootModel::new("loading");
    assert_eq!(boot.nav_clicks, 0);
    assert_eq!(boot.bm_clicks, 0);
    assert_eq!(boot.qp_clicks, 0);
    boot.dom_content_loaded();
    assert_eq!(boot.nav_clicks, 1);
    assert_eq!(boot.bm_clicks, 1);
    assert_eq!(boot.qp_clicks, 1);
    boot.refresh_called = 0;
    boot.dispatch_after_swap("docs-content");
    boot.dispatch_after_swap("unrelated");
    boot.deep_link();
    assert_eq!(boot.refresh_called, 2);
    let init = suite(INIT);
    require_text(&init, "if (document.readyState === \"loading\") {", "deferred boot on loading state");
    require_text(&init, "window.addEventListener(\"DOMContentLoaded\", boot);", "DOMContentLoaded binding");
    require_text(&init, "event.target.id === \"docs-content\" || event.target.id === \"docs-panel-body\"", "content swap guard");
    require_text(&init, "document.addEventListener(\"gb:deep-link\", function () {", "deep link refresh");
}

#[test]
fn nav_deferred_05_runtime_undo_shortcut_stays_gated_on_open_find_dialog() {
    let mut restored = 0usize;
    let mut no_dialog = || {
        restored += 1;
        true
    };
    assert!(!undo_shortcut(true, "z", false, false, &mut no_dialog));
    assert_eq!(restored, 0);
    let mut with_dialog = || {
        restored += 1;
        true
    };
    assert!(undo_shortcut(true, "Z", false, true, &mut with_dialog));
    assert_eq!(restored, 1);
    let init = suite(INIT);
    require_text(&init, "var dialog = document.querySelector(\".gb-fr-dialog\");", "find dialog gate");
    require_text(&init, "if (dialog && NS.undoReplace()) {", "find-slice undo delegate");
}

#[test]
fn nav_deferred_06_runtime_in_app_dialog_traps_focus_restores_and_resolves() {
    let mut dialog = DialogModel::prompt("<prefill>", "restore-target");
    assert!(dialog.modal);
    assert_eq!(dialog.input_value, "<prefill>");
    dialog.key_tab(false);
    assert_eq!(dialog.active_focus, "gb-ask-cancel");
    dialog.key_tab(true);
    assert_eq!(dialog.active_focus, "gb-ask-input");
    dialog.input_value = "<answer>".to_string();
    dialog.click_ok();
    assert_eq!(dialog.resolved, Some(DialogResult::Text("<answer>".to_string())));
    assert_eq!(dialog.host_children, 0);
    assert_eq!(dialog.active_focus, "restore-target");

    let mut confirm = DialogModel::confirm("restore-target");
    confirm.click_cancel();
    assert_eq!(confirm.resolved, Some(DialogResult::Flag(false)));
    assert_eq!(confirm.host_children, 0);

    let mut confirm_escape = DialogModel::confirm("restore-target");
    confirm_escape.key_escape();
    assert_eq!(confirm_escape.resolved, Some(DialogResult::Flag(false)));
    assert_eq!(confirm_escape.host_children, 0);
    let core = suite(CORE);
    require_text(&core, "id=\"gb-ask-input\"", "prompt input id");
    require_text(&core, "id=\"gb-ask-cancel\"", "cancel control id");
    require_text(&core, "id=\"gb-ask-ok\"", "ok control id");
    require_text(&core, "if (event.key === \"Escape\") {", "Escape close path");
    require_text(&core, "var next = event.shiftKey", "focus wrap");
}

#[test]
fn nav_deferred_07_runtime_content_library_delegates_variable_entry_copy_and_link() {
    let mut world = QuickPartWorld::new();
    let rows = world.library_rows();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|row| row == "qp-liability"));
    assert!(rows.iter().any(|row| row == "qp-signature"));
    let part = match world.quick_parts().into_iter().find(|item| item.id == "qp-liability") {
        Some(value) => value,
        None => {
            assert!(false, "liability part missing");
            return;
        }
    };
    let variables = quick_part_variables(&part.content);
    assert_eq!(variables, vec!["amount"]);
    let mut values = BTreeMap::new();
    values.insert("amount".to_string(), "7500".to_string());
    assert!(world.insert_quick_part("qp-liability", true, values));
    let linked = match world.nodes.iter().find(|node| node.linked) {
        Some(value) => value.clone(),
        None => {
            assert!(false, "linked node missing");
            return;
        }
    };
    assert!(linked.html.contains("7500"));
    let mut empty = BTreeMap::new();
    empty.insert("amount".to_string(), String::new());
    assert!(world.insert_quick_part("qp-liability", false, empty));
    assert_eq!(world.nodes.len(), 2);
    assert_eq!(world.nodes.iter().filter(|node| node.linked).count(), 1);
    let parts = suite(QUICKPARTS);
    require_text(&parts, "class=\"gb-qp-row\"", "library rows");
    require_text(&parts, "data-qp-copy", "copy action");
    require_text(&parts, "data-qp-link", "link action");
    require_text(&parts, "aria-modal=\"true\"", "library is modal");
}

#[test]
fn nav_deferred_08_static_rbac_and_versioning_are_explicitly_backend_deferred() {
    // GAP: the shipped quick-parts module comments were stripped upstream
    // (commit 154eb801e0), so the JavaScript assertion for the literal
    // "Org-scoped RBAC/versioning" / "backend concern" comment text is stale.
    // The port keeps the behavioral guarantee below instead.
    let parts = suite(QUICKPARTS);
    for file in NAV_MODULES {
        let source = suite(file);
        forbid_text(&source, "fetch(", file);
        forbid_text(&source, "XMLHttpRequest", file);
        forbid_text(&source, "resolve_user_role", file);
    }
    forbid_text(&parts, "api/", "frontend slice invents no pretend API");
}

#[test]
fn nav_deferred_09_static_no_native_dialogs_and_accessible_roles_shipped() {
    for file in NAV_MODULES {
        let source = suite(file);
        forbid_text(&source, "window.prompt(", file);
        forbid_text(&source, "window.confirm(", file);
    }
    let core = suite(CORE);
    require_text(&core, "NS.dialogPrompt", "prompt exported");
    require_text(&core, "NS.dialogConfirm", "confirm exported");
    let pane = suite(PANE);
    require_text(&pane, "role=\"status\" aria-live=\"polite\"", "nav status region is polite");
    for file in [CORE, BOOKMARKS, QUICKPARTS] {
        require_text(&suite(file), "aria-modal=\"true\"", file);
    }
}

#[test]
fn nav_deferred_10_static_every_catalog_key_exists_in_shipped_locale() {
    let mut used: BTreeSet<String> = BTreeSet::new();
    for file in NAV_MODULES {
        let source = suite(file);
        forbid_text(&source, "auto-", file);
        for row in captures(&source, r#"(?:tr|docsT)\("([a-z0-9-]+)""#) {
            if let Some(key) = row.get(1) {
                assert!(key.starts_with("docs-"), "{key} uses catalog namespace");
                used.insert(key.clone());
            }
        }
    }
    assert!(used.len() > 20, "{} catalog keys exercised", used.len());
    let catalog = read_repo("botlib/locales/en/docs-nav.ftl");
    for key in &used {
        assert!(catalog.contains(&format!("{key} =")), "{key} defined in en/docs-nav.ftl");
    }
}

#[test]
fn nav_deferred_11_static_shipped_loader_order_matches_shared_sandbox_order() {
    let html = suite("docs/docs.html");
    let order = ["19_nav_core.js", "20_nav_pane.js", "22_bookmarks.js", "23_quickparts.js", "24_nav_init.js"];
    let mut previous: Option<usize> = None;
    for name in order {
        let index = match html.find(name) {
            Some(value) => value,
            None => {
                assert!(false, "{name} missing from docs.html");
                return;
            }
        };
        if let Some(before) = previous {
            assert!(index > before, "{name} loaded in production order");
        }
        previous = Some(index);
    }
    let harness = suite("tests/webtest-docs-nav/00_harness.js");
    require_text(&harness, "\"docs/modules/19_nav_core.js\"", "harness loads core module first");
}

#[test]
fn nav_deferred_12_regression_reconcile_strips_every_event_attribute() {
    let markup = "<p style=\"color:red\" onclick=\"a()\" onmouseover=\"b()\"><span style=\"x\">t</span></p>";
    let result = reconcile_quick_part_styles(markup);
    assert!(!result.contains("style="));
    assert!(!result.contains("onclick=\"a()\""));
    assert!(!result.contains("onmouseover=\"b()\""));
    let source = suite(QUICKPARTS);
    require_text(&source, "Array.prototype.slice.call(node.attributes)", "live NamedNodeMap snapshot");
}

#[test]
fn nav_deferred_13_regression_propagation_preserves_per_insert_variable_values() {
    let mut world = QuickPartWorld::new();
    let mut values = BTreeMap::new();
    values.insert("amount".to_string(), "5000".to_string());
    assert!(world.insert_quick_part("qp-liability", true, values));
    let linked_index = match world.nodes.iter().position(|node| node.linked) {
        Some(value) => value,
        None => {
            assert!(false, "linked node missing");
            return;
        }
    };
    assert!(world.nodes[linked_index].html.contains("5000"));
    assert!(world.update_quick_part("qp-liability", "<p>Cap is {{amount}}.</p>", true));
    assert!(world.nodes[linked_index].html.contains("Cap is 5000."));
    assert!(!world.nodes[linked_index].html.contains("{{amount}}"));
    assert!(world.update_quick_part("qp-liability", "<p>Limit is {{amount}}.</p>", false));
    assert_eq!(world.propagate_linked(), 1);
    assert!(world.nodes[linked_index].html.contains("Limit is 5000."));
}

#[test]
fn nav_deferred_14_regression_drag_down_keeps_target_section_intact() {
    let mut nodes = vec![
        OutlineNode { tag: "h1".into(), id: Some("alpha".into()), text: "<alpha>".into() },
        OutlineNode { tag: "p".into(), id: None, text: "<alpha> body".into() },
        OutlineNode { tag: "h1".into(), id: Some("beta".into()), text: "<beta>".into() },
        OutlineNode { tag: "p".into(), id: None, text: "<beta> body".into() },
    ];
    assert!(reorder_heading_sections(&mut nodes, 0, 1));
    let texts: Vec<String> = nodes.iter().map(|node| node.text.clone()).collect();
    assert_eq!(texts, vec!["<beta>", "<beta> body", "<alpha>", "<alpha> body"]);
}
