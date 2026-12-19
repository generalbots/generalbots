//! Offline regression contracts for issue #4286.
//!
//! Clear formatting must remove the CSS vertical-align and equivalent
//! <sup>/<sub> markup produced by the Docs superscript/subscript controls,
//! keep the selected text range and adjacent content intact, update the
//! effective toolbar state, and stay one native/virtual undo transaction.

use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path))
        .unwrap_or_else(|error| panic!("cannot read {path}: {error}"))
}

fn require(source: &str, needles: &[&str], label: &str) {
    for needle in needles {
        assert!(
            source.contains(needle),
            "{label}: missing contract {needle:?}"
        );
    }
}

#[test]
fn clear_formatting_module_is_loaded_and_removes_vertical_alignment_markup() {
    let html = read("botui/ui/suite/docs/docs.html");
    let format_at = html
        .find("/suite/docs/modules/04_ui_b_format.js")
        .expect("docs.html loads the format module");
    let clear_at = html
        .find("/suite/docs/modules/04_ui_c_clear_format.js")
        .expect("docs.html loads the clear formatting module");
    let actions_at = html
        .find("/suite/docs/modules/04c_ai_actions.js")
        .expect("docs.html loads the AI actions module");
    assert!(
        format_at < clear_at && clear_at < actions_at,
        "clear formatting module must load after the format module and before its dependants"
    );
    require(
        &html,
        &[
            "id=\"fmtSuperscript\" data-cmd=\"superscript\"",
            "id=\"fmtSubscript\" data-cmd=\"subscript\"",
            "id=\"clearFormatBtn\" title=\"Clear formatting\" aria-label=\"Clear formatting\" data-cmd=\"removeFormat\"",
        ],
        "Docs toolbar contract",
    );

    let clear = read("botui/ui/suite/docs/modules/04_ui_c_clear_format.js");
    require(
        &clear,
        &[
            "function clearFormatting(article) {",
            "document.execCommand(\"removeFormat\", false, null)",
            "splitInlineAt(article, start);",
            "splitInlineAt(article, end);",
            "nodeStart >= start && total <= end",
            "function clearTextNode(article, textNode) {",
            "if (tag === \"SUP\" || tag === \"SUB\") {",
            "unwrap(parent);",
            "if (hasVerticalFormatting(parent)) {",
            "removeVerticalStyle(parent);",
            "if (tag === \"SPAN\" && !hasAttributes(parent)) {",
            "vertical-align",
            "function verticalKind(article, node) {",
            "window.docsClearFormatting = clearFormatting;",
        ],
        "clear formatting implementation",
    );
    assert!(
        !clear.contains("extractContents") && !clear.contains("deleteContents"),
        "clearing must split boundaries in place instead of replacing adjacent DOM ranges"
    );
    assert!(
        !clear.contains("gbT(") && !clear.contains("docsT("),
        "clear formatting must not add hardcoded user-facing strings"
    );
}

#[test]
fn standalone_docs_loads_shared_formatters_before_editor_modules() {
    let html = read("botui/ui/suite/docs/docs.html");
    let shared_a = html
        .find("/suite/js/gb-shared_a.js")
        .expect("docs.html loads shared_a");
    let shared_b = html
        .find("/suite/js/gb-shared_b.js")
        .expect("docs.html loads shared_b");
    let format = html
        .find("/suite/docs/modules/04_ui_b_format.js")
        .expect("docs.html loads the Docs formatter module");
    assert!(shared_a < shared_b, "shared formatter loaders keep canonical order");
    assert!(
        shared_b < format,
        "gbFormat must exist before docsFormat is evaluated"
    );
    let shared = read("botui/ui/suite/js/gb-shared_b.js");
    assert!(
        shared.contains("window.gbFormat = format;"),
        "shared formatter owns the editing command"
    );
}

#[test]
fn toolbar_state_reads_the_effective_selection_after_clearing() {
    let format = read("botui/ui/suite/docs/modules/04_ui_b_format.js");
    require(
        &format,
        &[
            "var clearBefore = command === \"removeFormat\" && typeof docsClearFormatSnapshot === \"function\"",
            "if (command === \"removeFormat\" && typeof docsClearFormatting === \"function\") {",
            "var clear = function () { return docsClearFormatting(article); };",
            "applied = virtual && typeof virtual.formatTransaction === \"function\"",
            "? virtual.formatTransaction(clear)",
            "if (clearBefore && typeof docsClearFormatCommit === \"function\") docsClearFormatCommit(article, clearBefore, applied);",
            "var effective = typeof docsEffectiveCommandState === \"function\"",
            "? docsEffectiveCommandState(article, command)",
            "if (effective !== null) {",
            "buttons[i].setAttribute(\"aria-pressed\", active ? \"true\" : \"false\");",
        ],
        "docsFormat clear/state wiring",
    );

    let clear = read("botui/ui/suite/docs/modules/04_ui_c_clear_format.js");
    require(
        &clear,
        &[
            "function effectiveCommandState(article, command) {",
            "if (command !== \"superscript\" && command !== \"subscript\") return null;",
            "window.docsEffectiveCommandState = effectiveCommandState;",
            "if (tag === \"SUP\") return \"super\";",
            "if (tag === \"SUB\") return \"sub\";",
            "if (value === \"super\") return \"super\";",
            "if (value === \"sub\") return \"sub\";",
            "window.getComputedStyle(el)",
            "return \"baseline\";",
        ],
        "effective superscript/subscript state",
    );
    assert!(
        format.contains("docsSyncFormatState();\n}") || format.contains("docsSyncFormatState();\r\n}"),
        "docsFormat still refreshes the toolbar after restoring the selection"
    );
}

#[test]
fn clearing_is_one_undo_transaction_for_native_and_virtual_editors() {
    let clear = read("botui/ui/suite/docs/modules/04_ui_c_clear_format.js");
    require(
        &clear,
        &[
            "var clearUndoStack = [];",
            "var clearRedoStack = [];",
            "window.gbFormat = function (command) {",
            "if (command === \"undo\" || command === \"redo\") {",
            "var handled = applyHistory(command);",
            "if (handled !== null) return handled;",
            "if (before.html === afterHtml) return false;",
            "article.innerHTML = html;",
            "to.push(entry);",
            "clearRedoStack.length = 0;",
            "clearUndoStack.length = 0;",
            "window.docsClearFormatSnapshot = snapshotFormatting;",
            "window.docsClearFormatCommit = commitFormatting;",
        ],
        "one-step undo/redo and idempotence contract",
    );
    assert!(
        clear.contains("if (!article || !before || article.__docsVirtualCtrl) return false;"),
        "native snapshot history must not duplicate virtual editor transactions"
    );
    assert!(
        clear.contains("if (!article.__docsVirtualCtrl) article.__docsClearSuppressInput = true;"),
        "the synthetic input event from clearing must not discard its own undo entry"
    );
}

#[test]
fn clear_formatting_preserves_paragraph_styles_and_menu_state_exports() {
    let clear = read("botui/ui/suite/docs/modules/04_ui_c_clear_format.js");
    require(
        &clear,
        &[
            "if (el.getAttribute && el.getAttribute(\"data-vblock\") != null) return el;",
            "if (el.parentNode === article) return el;",
            "if (protectedElement(el)) return null;",
            "while (parent && parent !== block && parent !== article)",
            "if (protectedElement(parent)) break;",
        ],
        "paragraph/protected boundary preservation",
    );
}
