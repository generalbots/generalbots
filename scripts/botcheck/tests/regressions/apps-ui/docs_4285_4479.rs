//! Offline source contracts for Docs font selection and page-break history.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).expect("Docs source file")
}

#[test]
fn font_controls_preserve_inline_and_block_boundaries() {
    let format = read("botui/ui/suite/docs/modules/04_ui_b_format.js");
    for marker in [
        "function docsApplyInlineTextStyle(article, start, end, property, value)",
        "document.createTreeWalker(article, NodeFilter.SHOW_TEXT, null)",
        "docsCommitInlineStyle(article, offsets.start, offsets.end, \"fontSize\"",
        "docsCommitInlineStyle(article, offsets.start, offsets.end, \"fontFamily\"",
        "virtual.formatTransaction(apply)",
        "docsRestoreSelection(article, saved || offsets, false)",
    ] {
        assert!(format.contains(marker), "font styling contract missing: {marker}");
    }
    assert!(!format.contains("range.extractContents()"),
        "selection must not wrap a fragment containing paragraphs in one inline span");
    assert!(!format.contains("el.style.fontSize =") && !format.contains("el.style.fontFamily ="),
        "font controls must not style the common ancestor");
}

#[test]
fn page_break_is_one_native_or_virtual_history_operation() {
    let layout = read("botui/ui/suite/docs/modules/04_ui_a_layout.js");
    let start = layout.find("function insertPageBreak()").expect("page break function");
    let end = layout[start..].find("window.insertPageBreak").expect("page break export") + start;
    let insertion = &layout[start..end];
    assert!(insertion.contains("execCommand(\"insertHTML\", false, breakHtml)"),
        "native editors must receive one undoable insertHTML operation");
    assert!(insertion.contains("virtual.formatTransaction(insert)"),
        "virtual editors must record page break in their transaction history");
    assert!(insertion.contains("<div class=\"docs-page-break\" contenteditable=\"false\""));
    assert!(insertion.contains("scheduleSave(article.dataset.docId, article.innerHTML)"));
}
