//! Offline Slides regression for #4478: tabbing through the shared colour
//! picker must not commit, recent history, or write the selected element.
//! The checks inspect the shipped source and do not launch a browser or script
//! runtime.

use std::fs;
use std::path::PathBuf;

fn source(relative: &str) -> String {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(root.join(relative))
        .unwrap_or_else(|error| panic!("cannot read {relative}: {error}"))
}

fn has(text: &str, needle: &str, reason: &str) {
    assert!(text.contains(needle), "{reason}: expected `{needle}`");
}

fn lacks(text: &str, needle: &str, reason: &str) {
    assert!(!text.contains(needle), "{reason}: found `{needle}`");
}

#[test]
fn picker_focus_movement_is_not_a_commit() {
    let picker = source("botui/ui/suite/js/gb-color-picker.js");
    lacks(
        &picker,
        "hex.addEventListener(\"blur\", commitHex)",
        "blur must not commit the hex field",
    );
    has(
        &picker,
        "// Moving focus away (Tab, clicking a control) is never a colour choice.",
        "focus movement is documented as non-committing",
    );
    has(
        &picker,
        "hex.addEventListener(\"keydown\", function (e) {\n      if (e.key === \"Enter\") { e.preventDefault(); commitHex(); }\n    });",
        "typed hex commits explicitly with Enter",
    );
    has(
        &picker,
        ".gb-cp-native:focus-within{outline:2px solid #60a5fa;outline-offset:2px;border-color:#60a5fa;}",
        "More colours exposes a visible focus style",
    );
    has(
        &picker,
        "<input type=\"color\" value=\"' + esc(current) + '\" aria-label=\"More colours\">",
        "More colours remains a focusable native colour input",
    );
    has(
        &picker,
        "function restorePreview()",
        "cancellation restores a native-picker preview",
    );
    has(
        &picker,
        "new CustomEvent(\"gb-color-cancel\"",
        "cancellation notifies consumers that preview was reverted",
    );
    has(
        &picker,
        "function readCurrent(inst)",
        "opening reads the current value",
    );
    has(
        &picker,
        "inst.opts.getValue(inst.valueEl)",
        "opening initializes from the consumer's actual selection colour",
    );
    has(
        &picker,
        "var current = (active && active.original) || \"#000000\";",
        "the opened popover renders the resolved original colour",
    );
    has(
        &picker,
        "var rgb = /^rgba?\\(\\s*(\\d+(?:\\.\\d+)?)",
        "computed rgb colours normalize to hex",
    );
    has(
        &picker,
        "function resolveColor(v)",
        "CSS token values resolve to a real colour",
    );
}

#[test]
fn picker_preserves_shared_consumer_event_contract() {
    let picker = source("botui/ui/suite/js/gb-color-picker.js");
    has(
        &picker,
        "new CustomEvent(\"gb-color-preview\"",
        "preview event contract is preserved",
    );
    has(
        &picker,
        "new CustomEvent(\"gb-color-commit\"",
        "commit event contract is preserved",
    );
    has(
        &picker,
        "new Event(\"change\", { bubbles: true })",
        "change event contract is preserved",
    );
    let docs = source("botui/ui/suite/docs/modules/04_ui_b_format.js");
    has(
        &docs,
        "color.addEventListener(\"gb-color-commit\"",
        "Docs still commits on the shared event",
    );
    let sheet = source("botui/ui/suite/sheet/js/constants/06_boot.js");
    has(
        &sheet,
        "fillBtn.addEventListener(\"gb-color-commit\", applyFill)",
        "Sheet still commits fills on the shared event",
    );
    has(
        &sheet,
        "textBtn.addEventListener(\"gb-color-commit\", applyText)",
        "Sheet still commits text colour on the shared event",
    );
}

#[test]
fn slides_toolbar_syncs_selection_and_commits_once_with_original_before() {
    let toolbar = source("botui/ui/suite/slides/modules/08_toolbar.js");
    has(
        &toolbar,
        "syncColorControl(root, \"slTextColor\", \"color\", el);",
        "selection sync publishes the real text colour",
    );
    has(
        &toolbar,
        "syncColorControl(root, \"slFillColor\", \"fill\", el);",
        "selection sync publishes the real fill colour",
    );
    has(
        &toolbar,
        "getValue: function () {",
        "picker opening resolves the live selection through the toolbar",
    );
    has(
        &toolbar,
        "function colorEligible(el, styleKey)",
        "only eligible text/fill targets accept a colour",
    );
    has(
        &toolbar,
        "input.addEventListener(\"gb-color-cancel\", function () {",
        "cancellation reverts the preview without writing",
    );
    has(
        &toolbar,
        "preview = { el: el, styleKey: styleKey, before: readCurrentStyle(el, [styleKey]) };",
        "the original style is captured before preview",
    );
    has(
        &toolbar,
        "before = preview.before;",
        "commit uses the original style as undo/rollback state",
    );
    has(
        &toolbar,
        "if (sameColor(before[styleKey], hex)) {",
        "an unchanged colour does not write or add history",
    );
    has(
        &toolbar,
        "persist(style, before, el);",
        "commit writes once against the previewed target with its original style",
    );
    has(
        &toolbar,
        "applyLocal(preview.el, preview.before);",
        "cancel restores the pre-preview element colour",
    );
    has(
        &toolbar,
        "applyLocal(el, before);",
        "a rejected write restores the original colour",
    );
    has(
        &toolbar,
        "undoEntry = window.SlidesUndo.recordStyleChange(el.dataset.id, before, after);",
        "a style history entry is tracked for rollback",
    );
    has(
        &toolbar,
        "window.SlidesUndo.discard(undoEntry);",
        "a rejected write drops its optimistic Undo entry",
    );
    let undo = source("botui/ui/suite/slides/modules/09_undo.js");
    has(
        &undo,
        "discard: function (action) {",
        "Slides history can discard a rejected optimistic entry",
    );
    has(
        &undo,
        "stack.splice(index, 1);",
        "discarding removes only the rejected action",
    );
    has(
        &toolbar,
        "canCommit: function () {",
        "ineligible objects reject colour commits without writing",
    );
    has(
        &toolbar,
        "var canvas = (el.closest && el.closest(\".sl-canvas\")) ||",
        "writes resolve the canvas of the target element's own window",
    );
}
