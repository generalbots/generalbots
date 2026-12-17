//! Port of `botui/ui/suite/tests/webtest-docs-virtualize/30_remount_selection.js`.
//!
//! The JavaScript suite drives a stub DOM. This port mirrors the model,
//! projection, window and selection logic in Rust and keeps the source
//! contracts checked by the original regression.

use super::docs_virtual_support::{
    global_offset, page_top, reindex, VirtualCtrl,
};
use super::support::{require_text, suite};

#[test]
fn remount_selection_source_contracts_are_present() {
    let selection = suite("docs/modules/95b_virtual_selection.js");
    for needle in [
        "function captureSelection(ctrl) {",
        "startBlock: start.index, startLocal: start.local, startGlobal: start.global,",
        "function ensureMount(ctrl, index) {",
        "ctrl.mountWindow(M.windowFor(ctrl.model, block.startY, viewport, {}));",
        "function savedPoint(model, saved, edge) {",
        "var index = saved[edge + \"Block\"];",
        "var local = saved[edge + \"Local\"];",
        "if (index == null) {",
        "var found = M.offsetToBlock(model, saved[edge + \"Global\"]);",
    ] {
        require_text(&selection, needle, "selection identity contract");
    }
    let editor = suite("docs/modules/95_virtual_editor.js");
    for needle in [
        "var selection = captureSelection() || (ownFocus ? ctrl.pendingSelection : null);",
        "if (restoreSelection(selection, { remount: false })) {",
        "ctrl.pendingSelection = selection;",
    ] {
        require_text(&editor, needle, "editor keeps a pending selection across render");
    }
    let model = suite("docs/modules/94_virtual_model.js");
    for needle in [
        "function reindex(model) {",
        "block.textStart = textStart;",
        "function globalOffset(model, index, local) {",
        "function windowFor(model, scrollTop, viewportHeight, options) {",
    ] {
        require_text(&model, needle, "virtual model contract");
    }
}

#[test]
fn capture_keeps_block_identity_and_local_offset() {
    let mut ctrl = VirtualCtrl::new(400);
    ctrl.render(page_top(200));
    ctrl.set_caret(2202, 12);
    let saved = match ctrl.capture_selection() {
        Some(value) => value,
        None => {
            assert!(false, "the caret is captured");
            return;
        }
    };
    assert_eq!(saved.start_block, 2202, "capture keeps the model block index");
    assert_eq!(saved.start_local, 12, "capture keeps the local offset");
    assert_eq!(
        saved.start_global,
        global_offset(&ctrl.model, 2202, 12),
        "the global offset is still recorded as a fallback"
    );
}

#[test]
fn caret_at_page_break_stays_on_its_page_across_remount() {
    let mut ctrl = VirtualCtrl::new(400);
    ctrl.render(page_top(200));
    let block = 2209usize;
    let local = match ctrl.model.blocks.get(block) {
        Some(entry) => entry.text.chars().count(),
        None => {
            assert!(false, "fixture block 2209 exists");
            return;
        }
    };
    ctrl.set_caret(block, local);
    let saved = match ctrl.capture_selection() {
        Some(value) => value,
        None => {
            assert!(false, "pre-remount selection captured");
            return;
        }
    };
    assert_eq!(saved.start_block, block, "the pre-remount block is page 200's last paragraph");

    ctrl.render(0);
    ctrl.render(page_top(200));
    assert!(ctrl.restore_selection(&saved, true), "the selection restores after the remount");
    let after = match ctrl.caret_point() {
        Some(value) => value,
        None => {
            assert!(false, "caret point after restore");
            return;
        }
    };
    assert_eq!(after.start_block, block, "the caret is still in the same model block");
    assert_eq!(after.start_local, local, "the caret is still at the same local offset");
}

#[test]
fn selection_on_unmounted_page_is_remounted_and_restored() {
    let mut ctrl = VirtualCtrl::new(400);
    ctrl.render(page_top(200));
    ctrl.set_caret(2202, 12);
    let saved = match ctrl.capture_selection() {
        Some(value) => value,
        None => {
            assert!(false, "selection captured");
            return;
        }
    };
    assert!(
        ctrl.restore_selection(&saved, true),
        "restore succeeds while the block is mounted"
    );

    ctrl.render(0);
    assert!(
        !ctrl.is_mounted(2202),
        "the focused block left the DOM window"
    );
    assert!(
        ctrl.restore_selection(&saved, true),
        "restore remounts the window around the saved block"
    );
    assert!(ctrl.is_mounted(2202), "the saved block is mounted again");
    let after = match ctrl.caret_point() {
        Some(value) => value,
        None => {
            assert!(false, "caret restored");
            return;
        }
    };
    assert_eq!(after.start_block, 2202, "the caret returns to the saved block");
    assert_eq!(after.start_local, 12, "the caret returns to the saved local offset");
}

#[test]
fn caret_keeps_block_and_local_offset_when_text_above_shifts() {
    let mut ctrl = VirtualCtrl::new(400);
    ctrl.render(page_top(200));
    ctrl.set_caret(2202, 12);
    let saved = match ctrl.capture_selection() {
        Some(value) => value,
        None => {
            assert!(false, "selection captured");
            return;
        }
    };

    let extra = " extra words that shift the offset index";
    if let Some(block) = ctrl.model.blocks.get_mut(10) {
        block.html = format!("<p>{} extra words that shift the offset index</p>", block.text);
        block.text = extra.to_string();
    }
    reindex(&mut ctrl.model);
    let shifted = global_offset(&ctrl.model, 2202, 12);
    assert!(shifted != saved.start_global, "the global offset really moved");

    ctrl.render(0);
    ctrl.render(page_top(200));
    assert!(
        ctrl.restore_selection(&saved, true),
        "the selection restores after the shift"
    );
    let after = match ctrl.caret_point() {
        Some(value) => value,
        None => {
            assert!(false, "caret point after shift");
            return;
        }
    };
    assert_eq!(after.start_block, 2202, "the caret stays attached to its block");
    assert_eq!(after.start_local, 12, "the caret stays at the same local offset");
    assert_eq!(after.start_global, shifted, "the global offset follows the shifted index");
}
