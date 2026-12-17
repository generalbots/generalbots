//! Port of `botui/ui/suite/tests/webtest-docs-virtualize/20_projection.js` (#3709).

use super::support::{require_text, suite};
use super::virtual_10_model::synthetic_doc;
use super::virtual_editor_ext::open_virtual;
use super::virtual_model::MAX_MOUNTED_BLOCKS;

#[test]
fn virtualize_projection_copy_all_and_partial_ranges() {
    let html = synthetic_doc(400);
    let (ctrl, _) = open_virtual(&html);
    let all = ctrl.copy_all();
    assert!(all.full);
    assert!(all.text.contains("Page 1 heading"));
    assert!(all.text.contains("page 400 paragraph 9"));
    assert_eq!(all.html, ctrl.serialize());
    assert!(ctrl.mounted_indices().len() <= MAX_MOUNTED_BLOCKS);

    let (ctrl, _) = open_virtual(&html);
    let from = ctrl.global_offset(1, 0);
    let to = ctrl.global_offset(4391, 0);
    let range = ctrl.copy_range(from, to);
    assert!(!range.full);
    assert!(range.text.contains("page 1 paragraph 1"));
    assert!(range.text.contains("page 400 paragraph 1"));
    assert!(!range.text.contains("page 400 paragraph 9"));
    assert!(range.blocks > 100);
}

#[test]
fn virtualize_projection_clipboard_select_all_and_partial_copy() {
    let html = synthetic_doc(400);
    let (mut ctrl, _) = open_virtual(&html);
    ctrl.dispatch_ctrl_a();
    assert!(ctrl.select_all_range);
    let event = ctrl.dispatch_copy();
    assert!(event.default_prevented);
    let plain = match event.data.get("text/plain") {
        Some(value) => value.clone(),
        None => String::new(),
    };
    let markup = match event.data.get("text/html") {
        Some(value) => value.clone(),
        None => String::new(),
    };
    assert!(plain.contains("page 400 paragraph 9"));
    assert!(markup.contains("Page 400 heading"));
    assert_eq!(markup, ctrl.serialize());

    let (mut ctrl, _) = open_virtual(&html);
    let event = ctrl.dispatch_copy();
    assert!(!event.default_prevented);
    assert_eq!(event.data.len(), 0);
}

#[test]
fn virtualize_projection_word_count_refreshes_after_edit() {
    let html = synthetic_doc(400);
    let (ctrl, _) = open_virtual(&html);
    let counted = ctrl.stats();
    assert_eq!(counted.pages, 400);
    assert_eq!(counted.blocks, 4399);
    assert_eq!(counted.words, 400 * (3 + 9 * 10));
    assert!(counted.words > ctrl.mounted_indices().len() as i64 * 10);
    assert_eq!(ctrl.word_count(), counted.words);

    let (mut ctrl, _) = open_virtual(&html);
    let before = ctrl.word_count();
    ctrl.apply_block_html(0, "<h1>Page 1 heading extra words</h1>");
    assert_eq!(ctrl.word_count(), before + 2);
    assert_eq!(ctrl.stats().words, before + 2);
}

#[test]
fn virtualize_projection_page_segments_print_and_print_cycle() {
    let html = synthetic_doc(400);
    let (ctrl, _) = open_virtual(&html);
    let pages = ctrl.pages();
    assert_eq!(pages.len(), 400);
    assert!(pages[0].html.contains("Page 1 heading"));
    assert!(pages[399].html.contains("page 400 paragraph 9"));
    assert!(!pages[0].html.contains("data-print-page"));
    let print = ctrl.print_html();
    assert_eq!(print.matches("data-print-page=").count(), 400);
    assert!(print.contains("Page 400 heading"));
    assert_eq!(print.matches("break-after:page").count(), 399);

    let (mut ctrl, _) = open_virtual(&html);
    let before_start = match &ctrl.window {
        Some(win) => win.start,
        None => {
            assert!(false, "initial window exists");
            return;
        }
    };
    let prepared = match ctrl.prepare_print() {
        Some(value) => value,
        None => {
            assert!(false, "print preparation succeeds");
            return;
        }
    };
    assert_eq!(prepared.pages, 400);
    assert_eq!(prepared.blocks, 4399);
    assert_eq!(ctrl.print_wrappers.len(), 400);
    assert_eq!(ctrl.print_block_count(), 4000);
    assert!(ctrl.print_wrappers[399].text.contains("page 400 paragraph 9"));
    assert!(ctrl.finish_print());
    assert!(ctrl.mounted_indices().len() <= MAX_MOUNTED_BLOCKS);
    let after_start = match &ctrl.window {
        Some(win) => win.start,
        None => {
            assert!(false, "window restored");
            return;
        }
    };
    assert_eq!(after_start, before_start);
    assert_eq!(ctrl.model.blocks.len(), 4399);
}

#[test]
fn virtualize_projection_page_number_lines_flow_every_block() {
    let html = synthetic_doc(400);
    let (ctrl, _) = open_virtual(&html);
    let lines = ctrl.measure_lines();
    assert_eq!(lines.len(), 4399);
    assert_eq!(lines[0].id, "vb-0");
    assert_eq!(lines[0].kind, "heading1");
    assert_eq!(lines[10].kind, "page-break");
    assert_eq!(lines[4398].id, "vb-4398");
}

#[test]
fn virtualize_projection_static_stats_and_page_counter_wiring() {
    let editor = suite("docs/modules/03_editor.js");
    require_text(&editor, "article.__docsVirtualCtrl", "updatePageCount reads virtual controller");
    require_text(&editor, "Virtual.updateStats", "measurement tick refreshes model word count");
    let boot = suite("docs/modules/00_boot.js");
    require_text(&boot, "virtual.stats", "load path counts words from model");
}
