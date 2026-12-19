//! Port of `botui/ui/suite/tests/webtest-docs-virtualize/10_model.js` (#3709).

use super::support::{require_file, require_text, suite, suite_exists};
use super::virtual_editor::VirtualEditor;
use super::virtual_editor_ext::{open_virtual, NavSim};
use super::virtual_model::{
    anchor_for, block_at_text_offset, build, flat_text, global_offset, offset_to_block, scroll_for_anchor,
    window_for, WindowOptions, MAX_MOUNTED_BLOCKS, MAX_MOUNTED_NODES,
};
use super::virtual_search::{replace, search, SearchOptions};

pub(super) const MODULES: &[&str] = &[
    "docs/modules/94_virtual_model.js",
    "docs/modules/94c_virtual_projection.js",
    "docs/modules/94b_virtual_search.js",
    "docs/modules/95_virtual_dom.js",
    "docs/modules/95b_virtual_selection.js",
    "docs/modules/95_virtual_editor.js",
    "docs/modules/96a_virtual_clipboard.js",
    "docs/modules/96_virtual_integration.js",
];

pub(super) fn synthetic_doc(pages: usize) -> String {
    let mut parts = Vec::new();
    for page in 0..pages {
        parts.push(format!("<h1>Page {} heading</h1>", page + 1));
        for line in 0..9 {
            parts.push(format!(
                "<p>page {} paragraph {} report quarter figure appendix summary baseline</p>",
                page + 1,
                line + 1
            ));
        }
        if page + 1 < pages {
            parts.push("<div class=\"docs-page-break\"></div>".to_string());
        }
    }
    parts.join("")
}

fn require_saved(value: Option<super::virtual_editor::SelectionSaved>) -> super::virtual_editor::SelectionSaved {
    match value {
        Some(saved) => saved,
        None => {
            assert!(false, "selection must be captured");
            return super::virtual_editor::SelectionSaved {
                anchor_block: 0,
                anchor_local: 0,
                anchor_global: 0,
                focus_block: 0,
                focus_local: 0,
                focus_global: 0,
                start_block: 0,
                start_local: 0,
                start_global: 0,
                end_block: 0,
                end_local: 0,
                end_global: 0,
                backward: false,
            };
        }
    }
}

#[test]
fn virtualize_model_400_page_indexing_and_bounded_window() {
    let html = synthetic_doc(400);
    let model = build(&html, None);
    assert_eq!(model.blocks.len(), 4399);
    assert_eq!(model.page_count, 400);
    assert_eq!(model.total_height, 400 * 1123);
    assert_eq!(model.blocks[1].page, 0);
    assert_eq!(model.blocks[11].page, 1);
    assert_eq!(model.blocks[4397].page, 399);
    assert!(model.source_bytes > 100000);
    let small = window_for(&model, 0, 800, WindowOptions::default());
    let deep = window_for(&model, 200 * 1123, 800, WindowOptions::default());
    assert!(deep.end - deep.start <= MAX_MOUNTED_BLOCKS);
    assert!(deep.nodes <= MAX_MOUNTED_NODES);
    assert!(small.end - small.start <= MAX_MOUNTED_BLOCKS);
    assert!(deep.pages[0] >= 198 && deep.pages[1] <= 202);
    assert!(deep.end < model.blocks.len() - 1000);
}

#[test]
fn virtualize_model_attach_scroll_and_offset_mapping() {
    let html = synthetic_doc(400);
    let mut marker = None;
    let mut ctrl = match VirtualEditor::after_load(&html, true, &mut marker) {
        Some(value) => value,
        None => {
            assert!(false, "force attach succeeds");
            return;
        }
    };
    assert_eq!(marker.as_deref(), Some("true"));
    assert!(ctrl.mounted_indices().len() <= MAX_MOUNTED_BLOCKS);
    assert!(ctrl.mounted_indices().len() < 100);
    assert_eq!(ctrl.serialize(), html);
    assert_eq!(ctrl.model.blocks.len(), 4399);

    let top = 200 * 1123;
    ctrl.scroll_top = top;
    let win = ctrl.render(top);
    assert!(win.pages[0] >= 198 && win.pages[1] <= 202);
    assert_eq!(ctrl.scroll_top, top);
    let anchor = anchor_for(&ctrl.model, top);
    assert_eq!(scroll_for_anchor(&ctrl.model, anchor), top);
    assert!(ctrl.mounted_indices().len() <= MAX_MOUNTED_BLOCKS);

    let model = build(&html, None);
    let text = model.blocks[11].text.clone();
    let global = global_offset(&model, 11, 5);
    let (index, local) = offset_to_block(&model, global);
    assert_eq!((index, local), (11, 5));
    let block = match block_at_text_offset(&model, global) {
        Some(value) => value,
        None => {
            assert!(false, "text offset resolves block");
            return;
        }
    };
    assert_eq!(block.text, text);
    let far = global_offset(&model, 4390, 3);
    assert_eq!(offset_to_block(&model, far).0, 4390);
}

#[test]
fn virtualize_model_caret_remount_undo_and_replace() {
    let html = synthetic_doc(400);
    let (mut ctrl, _) = open_virtual(&html);
    let top = 200 * 1123;
    ctrl.scroll_top = top;
    ctrl.render(top);
    let nodes = ctrl.mounted_indices();
    assert!(nodes.len() > 2);
    let block_index = nodes[2];
    let block_text = ctrl.mounted_text(block_index);
    assert!(block_text.len() > 8);
    ctrl.set_selection_range(block_index, 5, 9);
    let saved = require_saved(ctrl.capture_selection());
    let expected = ctrl.global_offset(block_index, 5);
    assert_eq!(saved.start_global, expected);
    assert_eq!(saved.end_global, expected + 4);
    ctrl.scroll_top = 0;
    ctrl.render(0);
    ctrl.scroll_top = top;
    ctrl.render(top);
    assert!(ctrl.restore_selection(saved));
    assert_eq!(ctrl.selection_text(), &block_text[5..9]);

    let (mut ctrl, _) = open_virtual(&html);
    let index = ctrl.mounted_indices()[2];
    let before = ctrl.model.blocks[index].html.clone();
    ctrl.begin_input("insertText", index);
    ctrl.append_mounted_text(index, " edited");
    assert!(ctrl.commit_input());
    let after = ctrl.model.blocks[index].html.clone();
    assert_ne!(after, before);
    assert!(ctrl.serialize().contains(" edited"));
    assert!(ctrl.undo());
    assert_eq!(ctrl.model.blocks[index].html, before);
    assert!(!ctrl.serialize().contains(" edited"));
    assert!(ctrl.redo());
    assert!(ctrl.model.blocks[index].html.contains(" edited"));

    let (mut ctrl, _) = open_virtual(&html);
    let matches = ctrl.search_in("figure", &SearchOptions::default());
    assert!(matches.len() > 3000);
    let result = ctrl.replace_in("figure", &SearchOptions::default(), "FIGURE", "all", None);
    assert_eq!(result.count, matches.len());
    let case_options = SearchOptions { match_case: true, ..Default::default() };
    assert_eq!(ctrl.search_in("figure", &case_options).len(), 0);
    assert!(ctrl.serialize().contains("FIGURE"));
    assert!(ctrl.mounted_indices().len() <= MAX_MOUNTED_BLOCKS);

    let (mut ctrl, _) = open_virtual(&html);
    let mut nav = NavSim::new();
    let count = nav.replace_all(&mut ctrl, "figure", "FIGURE");
    assert!(count > 3000);
    assert!(ctrl.serialize().contains("FIGURE"));
    assert!(ctrl.mounted_indices().len() <= MAX_MOUNTED_BLOCKS);
    assert!(nav.undo_replace(&mut ctrl));
    assert!(ctrl.search_in("figure", &case_options).len() > 3000);
    assert!(!ctrl.serialize().contains("FIGURE"));
}

#[test]
fn virtualize_model_replace_preserves_inline_entities_and_split_undo() {
    let mut brk = build("<p>Alpha<br>Beta &amp; Gamma</p>", None);
    assert_eq!(flat_text(&brk.blocks[0].html), "AlphaBeta & Gamma");
    assert_eq!(
        replace(&mut brk, "Beta", &SearchOptions::default(), "DELTA", "all", None).count,
        1
    );
    assert_eq!(brk.blocks[0].html, "<p>Alpha<br>DELTA &amp; Gamma</p>");
    let case_options = SearchOptions { match_case: true, ..Default::default() };
    assert_eq!(search(&brk, "DELTA", &case_options).len(), 1);

    let mut nested = build("<p><span>Hello </span><b>World</b></p>", None);
    assert_eq!(
        replace(&mut nested, "World", &SearchOptions::default(), "There", "all", None).count,
        1
    );
    assert_eq!(nested.blocks[0].html, "<p><span>Hello </span><b>There</b></p>");

    let mut encoded = build("<p>a &lt; b</p>", None);
    assert_eq!(
        replace(&mut encoded, "b", &SearchOptions::default(), "c", "all", None).count,
        1
    );
    assert_eq!(encoded.blocks[0].html, "<p>a &lt; c</p>");

    let mut indented = build("<p>\n  Indented beta\n</p>", None);
    assert_eq!(indented.blocks[0].text, "\n  Indented beta\n");
    assert_eq!(
        replace(&mut indented, "Indented", &SearchOptions::default(), "Shifted", "all", None).count,
        1
    );
    assert_eq!(indented.blocks[0].html, "<p>\n  Shifted beta\n</p>");

    let html = synthetic_doc(400);
    let (mut ctrl, _) = open_virtual(&html);
    let total = ctrl.model.blocks.len();
    let index = ctrl.mounted_indices()[2];
    ctrl.begin_input("insertParagraph", index);
    ctrl.insert_split_after(index, "split paragraph body");
    assert!(ctrl.commit_input());
    assert_eq!(ctrl.model.blocks.len(), total + 1);
    assert_eq!(ctrl.model.blocks[index + 1].html, "<p>split paragraph body</p>");
    assert!(ctrl.serialize().contains("split paragraph body"));
    assert!(ctrl.undo());
    assert_eq!(ctrl.model.blocks.len(), total);
    assert!(!ctrl.serialize().contains("split paragraph body"));

    let small = "<h1>Small</h1><p>One page only.</p>";
    let mut marker = None;
    let result = VirtualEditor::after_load(small, false, &mut marker);
    assert!(result.is_none());
    assert_eq!(marker, None);
}

#[test]
fn virtualize_model_static_wiring() {
    let html = suite("docs/docs.html");
    for rel in MODULES {
        let base = match rel.rsplit('/').next() {
            Some(value) => value,
            None => *rel,
        };
        let needle = format!("/suite/docs/modules/{base}");
        require_text(&html, &needle, "module loaded by Docs page");
        require_file(rel);
        assert!(suite_exists(rel));
    }
    let layout = suite("docs/modules/04_ui_a_layout.js");
    require_text(&layout, "DocsLarge.Virtual.Editor", "after-content-load virtualizes");
    let boot = suite("docs/modules/00_boot.js");
    require_text(&boot, "Virtual.Editor", "drive/open render virtualizes");
    let find = suite("docs/modules/21_find_replace.js");
    require_text(&find, "virtualFor", "find delegates to virtual model");
    require_text(&find, "replaceIn", "replace writes through model");
    let integration = suite("docs/modules/96_virtual_integration.js");
    require_text(&integration, "formatTransaction", "format snapshots virtual undo");
}
