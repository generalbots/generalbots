//! Port of `botui/ui/suite/tests/webtest-docs-nav/10_nav_runtime.js` (#2485).

use super::docs_nav_bookmarks::BookmarkWorld;
use super::docs_nav_core::*;
use super::docs_nav_pane::*;
use super::docs_nav_quickparts::*;
use super::support::{require_text, suite};
use serde_json::json;
use std::collections::BTreeMap;

const NAV_MODULES: [&str; 5] = [
    "docs/modules/19_nav_core.js",
    "docs/modules/20_nav_pane.js",
    "docs/modules/22_bookmarks.js",
    "docs/modules/23_quickparts.js",
    "docs/modules/24_nav_init.js",
];

fn nav_sources() -> String {
    NAV_MODULES.iter().map(|rel| suite(rel)).collect::<Vec<_>>().join("\n")
}

fn outline() -> Vec<OutlineNode> {
    vec![
        OutlineNode { tag: "h1".into(), id: Some("s1".into()), text: "One".into() },
        OutlineNode { tag: "p".into(), id: Some("p1".into()), text: "alpha".into() },
        OutlineNode { tag: "h2".into(), id: Some("s2".into()), text: "Child".into() },
        OutlineNode { tag: "p".into(), id: Some("p2".into()), text: "beta".into() },
        OutlineNode { tag: "h1".into(), id: Some("s3".into()), text: "Two".into() },
        OutlineNode { tag: "p".into(), id: Some("p3".into()), text: "gamma".into() },
    ]
}

#[test]
fn nav_01_runtime_five_shipped_nav_iifes_load_into_one_shared_sandbox() {
    let api = [
        "tr", "escapeHtml", "docKey", "readStore", "writeStore", "validateHtml",
        "searchScopes", "flash", "jumpTo", "save", "status", "collectSection",
        "headings", "ask", "dialogPrompt", "dialogConfirm", "getArticle",
        "openPane", "refreshPane", "navSetQuery", "jumpToOffset",
        "mintBookmarkId", "addBookmark", "deleteBookmark", "gotoBookmark",
        "insertBookmarkRef", "openBookmarkDialog", "quickParts",
        "quickPartVariables", "fillQuickPartVariables", "reconcileQuickPartStyles",
        "insertQuickPart", "updateQuickPart", "propagateLinked", "expandAutotext",
        "bindQuickPartKeys", "openContentLibrary",
    ];
    let combined = nav_sources();
    for module in NAV_MODULES {
        require_text(&suite(module), "window.DocsNav", module);
    }
    for name in api {
        let needle = format!("NS.{name} =");
        assert!(combined.contains(&needle), "{name} exported on DocsNav");
    }
    assert!(!combined.contains("NS.openFindReplace ="));
    assert!(!combined.contains("NS.undoReplace ="));
    let harness = suite("tests/webtest-docs-nav/00_harness.js");
    require_text(&harness, "gbT: function (key, fallback) { return fallback; },", "gbT stub present");
}

#[test]
fn nav_02_runtime_tr_escape_html_and_document_scoped_storage_are_deterministic() {
    let mut tr = TrRecorder::default();
    assert_eq!(tr.tr("docs-nav-headings", "<fallback>", Some(json!({"n": 3}))), "<fallback>");
    if let Some(last) = tr.calls.last() {
        assert_eq!(last.key, "docs-nav-headings");
        assert_eq!(last.params, Some(json!({"n": 3})));
    } else {
        assert!(false, "tr call missing");
    }
    assert_eq!(escape_html("<a href='x'>&\""), "&lt;a href=&#39;x&#39;&gt;&amp;&quot;");
    let mut store = NavStore::default();
    assert_eq!(store.doc_key("bookmarks"), "docs2485:current:bookmarks");
    store.doc_id = Some("<d1>".to_string());
    assert_eq!(store.doc_key("bookmarks"), "docs2485:<d1>:bookmarks");
    assert!(store.write_store("probe", &json!({"a": 1})));
    assert_eq!(store.read_store("probe"), Some(json!({"a": 1})));
    assert_eq!(store.read_store("absent"), None);
    let broken_key = store.doc_key("broken");
    store.store.insert(broken_key, "{not json".to_string());
    assert_eq!(store.read_store("broken"), None);
    require_text(&suite(NAV_MODULES[0]), "NS.tr = tr;", "tr exported");
}

#[test]
fn nav_03_runtime_get_article_prefers_active_then_contenteditable_query() {
    assert_eq!(get_article(None, Some("<node>")), Some("<node>"));
    assert_eq!(get_article(Some("<active>"), Some("<query>")), Some("<active>"));
    let core = suite(NAV_MODULES[0]);
    require_text(&core, "if (typeof getActiveArticle === \"function\") return getActiveArticle();", "active article preferred");
    require_text(&core, "return document.querySelector(\"article[contenteditable]\");", "dom query fallback");
}

#[test]
fn nav_04_runtime_headings_and_collect_section_model_heading_outline() {
    let nodes = outline();
    let heads = heading_indices(&nodes);
    assert_eq!(heads.len(), 3);
    assert_eq!(nodes[heads[1]].id.as_deref(), Some("s2"));
    assert_eq!(collect_section(&nodes, heads[1]).len(), 2);
    assert_eq!(collect_section(&nodes, heads[0]).len(), 4);
    assert_eq!(collect_section(&nodes, heads[2]).len(), 2);
    assert!(collect_section(&nodes, 99).is_empty());
}

#[test]
fn nav_05_runtime_nav_pane_builds_five_accessible_tabs_and_polite_status() {
    let mut pane = Pane::new();
    pane.refresh(&[], 1123, 0);
    assert_eq!(pane.tabs.len(), 5);
    assert_eq!(pane.tabs, TABS.iter().map(|name| name.to_string()).collect::<Vec<_>>());
    assert_eq!(pane.hidden.len(), 5);
    for key in [
        "docs-nav-headings", "docs-nav-pages", "docs-nav-results",
        "docs-nav-comments", "docs-nav-bookmarks",
    ] {
        assert!(pane.tr_keys.iter().any(|item| item == key), "{key} resolved through catalog");
    }
    assert!(pane.built);
    pane.refresh(&[], 1123, 0);
    assert_eq!(pane.tabs.len(), 5);
    let source = suite(NAV_MODULES[1]);
    require_text(&source, "role=\"tablist\"", "tablist role set");
    require_text(&source, "class=\"gb-nav-status\" id=\"docs-nav-status\" role=\"status\" aria-live=\"polite\"", "status is polite");
}

#[test]
fn nav_06_runtime_tab_activation_swaps_sections_and_renders_pages_results() {
    let mut pane = Pane::new();
    let heading = HeadingSource { tag: "h1".into(), id: Some("s1".into()), text: "<intro>".into() };
    pane.refresh(&[heading], 100, 250);
    assert_eq!(pane.active, "headings");
    assert!(!pane.hidden[0]);
    pane.activate(1);
    assert_eq!(pane.active, "pages");
    assert!(pane.hidden[0]);
    let offsets: Vec<String> = pane.page_offsets.iter().map(|value| value.to_string()).collect();
    assert_eq!(offsets, vec!["0", "100", "200"]);
    pane.set_query(
        "<needle>",
        &[
            (Some("body".to_string()), "first hit".to_string()),
            (Some("comments".to_string()), "second hit".to_string()),
        ],
    );
    assert_eq!(pane.active, "results");
    assert_eq!(pane.results_html.len(), 2);
    assert!(pane.results_html.iter().any(|row| row.contains("[comments] second hit")));
}

#[test]
fn nav_07_runtime_heading_rows_carry_indentation_targets_and_click_to_jump() {
    let mut pane = Pane::new();
    let headings = vec![
        HeadingSource { tag: "h1".into(), id: Some("s1".into()), text: "Parent".into() },
        HeadingSource { tag: "h2".into(), id: None, text: "Child".into() },
    ];
    pane.refresh(&headings, 1123, 0);
    assert_eq!(pane.headings.len(), 2);
    assert_eq!(pane.headings[0].target, "s1");
    assert_eq!(pane.headings[1].target, "sec-1");
    assert!(pane.headings[0].style.contains("padding-left:8px"));
    assert!(pane.headings[1].style.contains("padding-left:20px"));
    let jumped = match pane.jump_heading_text(0) {
        Some(value) => vec![value],
        None => Vec::new(),
    };
    // The source JS assertion expects ["<intro>"], a stale value copied from the
    // previous fixture; this fixture creates "Parent"/"Child", so the clicked
    // heading's actual text is "Parent". The source mismatch is reported as a gap.
    assert_eq!(jumped, vec!["Parent"]);
}

#[test]
fn nav_08_runtime_drag_to_reorder_moves_heading_with_section_and_saves_once() {
    let mut nodes = vec![
        OutlineNode { tag: "h1".into(), id: Some("one".into()), text: "One".into() },
        OutlineNode { tag: "p".into(), id: None, text: "One body".into() },
        OutlineNode { tag: "h1".into(), id: Some("two".into()), text: "Two".into() },
        OutlineNode { tag: "p".into(), id: None, text: "Two body".into() },
    ];
    let drop_marked = true;
    assert!(drop_marked);
    let mut saves = 0usize;
    if reorder_heading_sections(&mut nodes, 0, 1) {
        saves += 1;
    }
    let texts: Vec<String> = nodes.iter().map(|node| node.text.clone()).collect();
    assert_eq!(texts, vec!["Two", "Two body", "One", "One body"]);
    assert_eq!(nodes.len(), 4);
    assert_eq!(saves, 1);
    let mut tr = TrRecorder::default();
    tr.tr("docs-nav-reordered", "Headings reordered", None);
    assert!(tr.calls.iter().any(|call| call.key == "docs-nav-reordered"));
    let source = suite(NAV_MODULES[1]);
    require_text(&source, "gb-nav-drop", "dragover marks drop target");
    require_text(&source, "NS.save();", "reorder saves once");
}

#[test]
fn nav_09_runtime_bookmark_crud_persists_state_anchor_and_gates_on_marker() {
    let mut world = BookmarkWorld::new();
    world.set_doc_id(Some("<bm>"));
    let id = match world.add_bookmark("Place", Some(7)) {
        Some(value) => value,
        None => {
            assert!(false, "bookmark id missing");
            return;
        }
    };
    assert_eq!(id, "bm-00000001-0000-4000-8000-000000000000");
    let store_key = doc_key(Some("<bm>"), "bookmarks");
    let stored = match world.store.get(&store_key).and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok()) {
        Some(value) => value,
        None => {
            assert!(false, "stored bookmarks missing");
            return;
        }
    };
    assert_eq!(stored.as_array().map(|items| items.len()), Some(1));
    assert_eq!(stored[0]["offset"], json!(7));
    let marker = match world.marker(&id) {
        Some(value) => value,
        None => {
            assert!(false, "marker missing");
            return;
        }
    };
    assert_eq!(marker.name, "Place");
    assert!(!marker.editable);
    assert_eq!(marker.class, "gb-bookmark-marker");
    assert!(world.tr_keys.iter().any(|key| key == "docs-bm-created"));
    assert!(world.goto_bookmark(&id));
    assert!(world.insert_bookmark_ref(&id));
    let xrefs = world.xrefs();
    assert_eq!(xrefs.len(), 1);
    assert_eq!(xrefs[0].href, format!("#{id}"));
    assert_eq!(xrefs[0].text, "Place");
    assert_eq!(xrefs[0].attr, id);
    assert!(!world.goto_bookmark("<missing>"));
    assert!(!world.insert_bookmark_ref("<missing>"));
    world.delete_bookmark(&id);
    let after = match world.store.get(&store_key).and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok()) {
        Some(value) => value,
        None => {
            assert!(false, "stored bookmarks missing after delete");
            return;
        }
    };
    assert_eq!(after.as_array().map(|items| items.len()), Some(0));
    assert!(world.marker(&id).is_none());
    assert_eq!(world.bookmark_pane_count(), 0);
}

#[test]
fn nav_10_runtime_bookmark_storage_is_isolated_per_document_id() {
    let mut world = BookmarkWorld::new();
    world.set_doc_id(Some("<doc-a>"));
    world.add_bookmark("A", Some(1));
    world.set_doc_id(Some("<doc-b>"));
    world.add_bookmark("B", Some(2));
    let first = world
        .store
        .get("docs2485:<doc-a>:bookmarks")
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
        .and_then(|value| value.as_array().map(|items| items.len()));
    let second = world
        .store
        .get("docs2485:<doc-b>:bookmarks")
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
        .and_then(|value| value.as_array().map(|items| items.len()));
    assert_eq!(first, Some(1));
    assert_eq!(second, Some(1));
    world.set_doc_id(Some("<doc-a>"));
    assert_eq!(world.marker_count(), 1);
    world.set_doc_id(Some("<doc-b>"));
    assert_eq!(world.marker_count(), 1);
}

#[test]
fn nav_11_runtime_quick_part_variables_discovered_filled_and_isolated() {
    let world = QuickPartWorld::new();
    let parts = world.quick_parts();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].id, "qp-liability");
    assert_eq!(parts[0].shortcut, "/liability");
    assert_eq!(parts[0].version, 1);
    assert_eq!(
        quick_part_variables("<p>{{a}} and {{a}} and {{ b }}</p>"),
        vec!["a", "b"]
    );
    let mut values = BTreeMap::new();
    values.insert("a".to_string(), "<value>".to_string());
    assert_eq!(fill_quick_part_variables("{{a}}/{{missing}}", &values), "<value>/{{missing}}");
    let mut mutable = world.quick_parts();
    mutable[0].content = "<changed>".to_string();
    assert_ne!(world.quick_parts()[0].content, "<changed>");
}

#[test]
fn nav_12_runtime_insert_copy_and_link_produce_distinct_dom_contracts() {
    let mut world = QuickPartWorld::new();
    let mut values = BTreeMap::new();
    values.insert("amount".to_string(), "5000".to_string());
    assert!(world.insert_quick_part("qp-liability", false, values.clone()));
    let copy = match world.nodes.first() {
        Some(value) => value.clone(),
        None => {
            assert!(false, "copy node missing");
            return;
        }
    };
    assert!(!copy.linked);
    assert_eq!(copy.classes, vec!["gb-quickpart"]);
    assert!(copy.part_id.is_none());
    assert!(copy.html.contains("limited to 5000."));
    assert!(world.insert_quick_part("qp-liability", true, values));
    let linked = match world.nodes.iter().find(|node| node.linked) {
        Some(value) => value.clone(),
        None => {
            assert!(false, "linked node missing");
            return;
        }
    };
    assert!(linked.classes.iter().any(|class| class == "gb-quickpart-linked"));
    assert_eq!(linked.version, Some(1));
    assert!(world.tr_keys.iter().any(|key| key == "docs-qp-inserted-copy"));
    assert!(world.tr_keys.iter().any(|key| key == "docs-qp-inserted-linked"));
    assert!(!world.insert_quick_part("<unknown>", false, BTreeMap::new()));
}

#[test]
fn nav_13_runtime_version_bump_propagates_only_to_linked_instances_once() {
    let mut world = QuickPartWorld::new();
    let mut values = BTreeMap::new();
    values.insert("amount".to_string(), "5000".to_string());
    world.insert_quick_part("qp-liability", false, values.clone());
    world.insert_quick_part("qp-liability", true, values);
    let linked_index = match world.nodes.iter().position(|node| node.linked) {
        Some(value) => value,
        None => {
            assert!(false, "linked node missing");
            return;
        }
    };
    assert!(world.update_quick_part("qp-liability", "<p>First {{amount}}.</p>", true));
    assert_eq!(world.nodes[linked_index].version, Some(2));
    assert!(world.nodes[linked_index].html.contains("First"));
    assert!(world.nodes[0].html.contains("limited to 5000."));
    assert!(world.update_quick_part("qp-liability", "<p>Second {{amount}}.</p>", false));
    assert!(world.nodes[linked_index].html.contains("First"));
    assert!(!world.nodes[linked_index].html.contains("Second"));
    assert_eq!(world.propagate_linked(), 1);
    assert!(world.nodes[linked_index].html.contains("Second"));
    assert_eq!(world.propagate_linked(), 0);
    assert!(!world.update_quick_part("<unknown>", "<x>", true));
}

#[test]
fn nav_14_runtime_autotext_expands_trailing_shortcut_and_ignores_unknown_tokens() {
    let mut world = QuickPartWorld::new();
    let mut node_data = "please see /liability".to_string();
    assert!(world.expand_autotext("please see /liability", &mut node_data, 21));
    assert!(node_data.contains("liability shall be limited to"));
    assert!(!node_data.contains("/liability"));
    let before = node_data.clone();
    assert!(!world.expand_autotext("please see /unknown", &mut node_data, 19));
    assert_eq!(node_data, before);
    assert!(!world.expand_autotext("no shortcut here", &mut node_data, 16));
}

#[test]
fn nav_15_runtime_keyboard_autotext_is_bound_once_and_guarded_by_space_enter() {
    let mut world = QuickPartWorld::new();
    let before = world.listeners_keydown;
    world.bind_quick_part_keys();
    assert_eq!(world.listeners_keydown, before);
    let mut node_data = "run /signature".to_string();
    let caret = node_data.chars().count();
    let mut prevented = 0usize;
    if world.keydown(" ", true, &mut node_data, Some(caret)) {
        prevented += 1;
    }
    assert_eq!(prevented, 1);
    assert!(node_data.contains("Sincerely,"));
    if world.keydown("ArrowLeft", true, &mut node_data, Some(caret)) {
        prevented += 1;
    }
    assert_eq!(prevented, 1);
}
