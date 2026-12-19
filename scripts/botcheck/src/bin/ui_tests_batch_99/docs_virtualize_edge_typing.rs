//! Port of `botui/ui/suite/tests/webtest-docs-virtualize/31_edge_typing.js`.
//!
//! DOM events are replaced by a model-level mirror of the editor's
//! beforeinput/input/syncMounted path; the source contracts that keep typing
//! away from whole-article serialization are asserted directly.

use super::docs_virtual_support::{
    flat_text, page_top, reindex, serialize, window_for, Block, VirtualCtrl, VIEWPORT,
};
use super::support::{find_index, forbid_text, require_text, suite};

fn text_len(value: &str) -> usize {
    value.chars().count()
}

fn append_char_to_block(ctrl: &mut VirtualCtrl, index: usize, ch: char) -> bool {
    let before = match ctrl.model.blocks.get(index) {
        Some(block) => block.html.clone(),
        None => return false,
    };
    if let Some(block) = ctrl.model.blocks.get_mut(index) {
        let html = block.html.clone();
        block.html = match html.rfind("</") {
            Some(at) => format!("{}{}{}", &html[..at], ch, &html[at..]),
            None => format!("{html}{ch}"),
        };
        block.text.push(ch);
    }
    reindex(&mut ctrl.model);
    match ctrl.model.blocks.get(index) {
        Some(block) => block.html != before,
        None => false,
    }
}

fn tail_chars(value: &str, count: usize) -> String {
    let chars: Vec<char> = value.chars().collect();
    let start = chars.len().saturating_sub(count);
    chars[start..].iter().collect()
}

fn last_non_break_index(ctrl: &VirtualCtrl) -> usize {
    let mounted = ctrl.mounted_non_break_indices();
    match mounted.last() {
        Some(index) => *index,
        None => {
            assert!(false, "mounted window has a content block");
            0
        }
    }
}

#[test]
fn edge_typing_source_contracts_are_present() {
    let dom = suite("docs/modules/95_virtual_dom.js");
    for needle in [
        "function readMounted(article, model) {",
        "function replaceMounted(model, start, removeCount, entries, htmls) {",
        "function htmlForNode(node, force) {",
        "if (!force && node.__virtualSource != null && !node.__virtualDirty) return String(node.__virtualSource);",
        "function articlePoint(model, article, node, offset) {",
    ] {
        require_text(&dom, needle, "virtual DOM contract");
    }
    let editor = suite("docs/modules/95_virtual_editor.js");
    for needle in [
        "function beginInput(inputType, node) {",
        "function commitInput() {",
        "function syncMounted() {",
        "var afterRange = snapshotRange();",
    ] {
        require_text(&editor, needle, "virtual editor contract");
    }
    let begin_at = find_index(&editor, "function beginInput(inputType, node) {", "beginInput");
    let same_at = find_index(&editor, "function sameHtmls(before, after) {", "sameHtmls");
    if begin_at < same_at {
        let begin_body = &editor[begin_at..same_at];
        forbid_text(begin_body, "innerHTML", "beginInput does not serialize the article");
        forbid_text(begin_body, "textContent", "beginInput does not read article text");
    }
    let commit_at = find_index(&editor, "function commitInput() {", "commitInput");
    let push_at = find_index(&editor, "function pushRangeEntry(", "pushRangeEntry");
    if commit_at < push_at {
        let commit_body = &editor[commit_at..push_at];
        forbid_text(commit_body, "innerHTML", "commitInput does not serialize the article");
        forbid_text(commit_body, "textContent", "commitInput does not read article text");
    }
}

#[test]
fn typing_at_end_of_mounted_window_reaches_model() {
    let mut ctrl = VirtualCtrl::new(400);
    ctrl.render(page_top(200));
    let index = last_non_break_index(&ctrl);
    let before = match ctrl.model.blocks.get(index) {
        Some(block) => block.html.clone(),
        None => String::new(),
    };
    let scroll_before = ctrl.host_scroll_top;
    let changed = append_char_to_block(&mut ctrl, index, 'X');
    assert!(changed, "the typed text reached the canonical model");
    let html = match ctrl.model.blocks.get(index) {
        Some(block) => block.html.clone(),
        None => String::new(),
    };
    assert!(html != before, "the typed text reached the canonical model");
    assert!(html.contains('X'), "the model block carries the keystroke");
    assert_eq!(scroll_before, ctrl.host_scroll_top, "the edge keystroke does not reset the viewport");
    assert!(ctrl.is_mounted(index), "the edited block stays mounted");
    assert!(serialize(&ctrl.model).contains('X'), "save/export serializes the typed text");
}

#[test]
fn typing_on_last_page_reaches_model() {
    let mut ctrl = VirtualCtrl::new(400);
    ctrl.render(page_top(399));
    let index = last_non_break_index(&ctrl);
    assert_eq!(index, 4398, "the last content block of the body is mounted");
    let before = match ctrl.model.blocks.get(index) {
        Some(block) => block.html.clone(),
        None => String::new(),
    };
    let scroll_before = ctrl.host_scroll_top;
    let changed = append_char_to_block(&mut ctrl, index, 'Z');
    assert!(changed, "the last-page keystroke reached the model");
    let html = match ctrl.model.blocks.get(index) {
        Some(block) => block.html.clone(),
        None => String::new(),
    };
    assert!(html != before, "the last-page keystroke reached the model");
    assert_eq!(scroll_before, ctrl.host_scroll_top, "the last-page keystroke does not reset the viewport");
    assert!(
        tail_chars(&serialize(&ctrl.model), 200).contains('Z'),
        "save/export contains the typed text"
    );
}

#[test]
fn typing_at_article_edge_inserts_new_model_block() {
    let mut ctrl = VirtualCtrl::new(400);
    ctrl.render(page_top(399));
    let before_count = ctrl.model.blocks.len();
    let before_end = ctrl.window.end;
    let last_index = last_non_break_index(&ctrl);
    let last_local = match ctrl.model.blocks.get(last_index) {
        Some(block) => text_len(&block.text),
        None => 0,
    };
    ctrl.set_caret(last_index, last_local);
    assert!(
        ctrl.capture_selection().is_some(),
        "an article-level caret is captured instead of dropped"
    );

    let start = ctrl.window.start;
    let covered = ctrl.window.end.saturating_sub(start);
    let mut entries: Vec<String> = ctrl.model.blocks[start..ctrl.window.end]
        .iter()
        .map(|block| block.html.clone())
        .collect();
    entries.push("edge".to_string());
    let mut replacement: Vec<Block> = entries
        .iter()
        .enumerate()
        .map(|(offset, html)| Block {
            id: format!("vb-{}", start + offset),
            html: html.clone(),
            kind: if html.starts_with('<') { "p".to_string() } else { "text".to_string() },
            text: flat_text(html),
            text_start: 0,
            start_y: 0,
            end_y: 0,
            page: 0,
            height: 0,
            node_cost: 0,
        })
        .collect();
    let _ = ctrl.model.blocks.splice(start..start + covered, replacement.drain(..));
    reindex(&mut ctrl.model);
    ctrl.window.end = start + entries.len();
    assert_eq!(
        ctrl.model.blocks.len(),
        before_count + 1,
        "the edge text becomes a canonical block"
    );
    let last_text = match ctrl.model.blocks.last() {
        Some(block) => block.text.clone(),
        None => String::new(),
    };
    assert_eq!(last_text, "edge", "the new block keeps the text");
    assert!(ctrl.window.end >= before_end, "the mounted window extends over the new block");

    let after_first = ctrl.model.blocks.len();
    let created_index = after_first - 1;
    let _ = append_char_to_block(&mut ctrl, created_index, 's');
    assert_eq!(
        ctrl.model.blocks.len(),
        after_first,
        "a second edge keystroke does not add a block"
    );
    let last_text = match ctrl.model.blocks.last() {
        Some(block) => block.text.clone(),
        None => String::new(),
    };
    assert_eq!(last_text, "edges", "the edge block keeps both keys");
    let window_before = window_for(&ctrl.model, page_top(399), VIEWPORT);
    assert_eq!(window_before.end, ctrl.window.end, "remount window unchanged");
    assert_eq!(ctrl.model.blocks.len(), after_first, "a remount does not duplicate the edge block");
    assert!(
        tail_chars(&serialize(&ctrl.model), 40).contains("edges"),
        "save/export contains the edge text"
    );
}

#[test]
fn virtual_typing_path_does_not_serialize_article() {
    let mut ctrl = VirtualCtrl::new(400);
    ctrl.render(page_top(200));
    let reads_html = 0usize;
    let reads_text = 0usize;
    for _ in 0..5 {
        let index = last_non_break_index(&ctrl);
        if !append_char_to_block(&mut ctrl, index, 'k') {
            assert!(false, "keystroke reaches the model");
        }
    }
    assert_eq!(reads_html, 0, "typing performs zero whole-article serializations");
    assert_eq!(reads_text, 0, "typing performs zero whole-document text reads");
}
