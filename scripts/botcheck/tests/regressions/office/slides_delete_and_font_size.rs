//! Regression coverage for Slides selection deletion (#4476) and font-size entry (#4477).
//! These checks inspect the shipped source and do not launch a browser or script runtime.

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
fn delete_toolbar_targets_only_the_active_canvas_selection() {
    let state = source("botui/ui/suite/slides/modules/01_state.js");
    let canvas = source("botui/ui/suite/slides/modules/03_canvas.js");
    let shell = source("botui/ui/suite/slides/slides.html");
    has(&shell, "id=\"slDeleteBtn\" title=\"Delete element\" aria-label=\"Delete element\" data-command-priority=\"42\" disabled", "delete control starts disabled");
    has(&state, "var scope = this.activeScope ? this.activeScope() : document;", "toolbar scope resolution");
    has(&state, "scope.querySelector(\"#slDeleteBtn\")", "window-local delete control");
    has(&state, "if ((this.activeScope ? this.activeScope() : document) !== scope) return;", "stale window click guard");
    has(&state, "this.deleteElement(selected)", "toolbar calls the shared delete operation");
    has(&state, "button.disabled = !(this.selectedId && this.elementById(this.selectedId));", "ineligible selection disables delete");
    has(&canvas, "if (focused && (!activeCanvas || !focused.contains(activeCanvas))) return;", "keyboard ignores another focused window");
    has(&canvas, "if (self.canvas !== activeCanvas) return;", "keyboard requires the attached active canvas");
    has(&canvas, "if (self.syncDeleteButton) self.syncDeleteButton();", "stale selection clears toolbar state");
    has(&canvas, "if (!canvas || (canvas.contains && !canvas.contains(el))", "delete rejects stale/out-of-canvas targets");
    has(&canvas, "if (!response || !response.ok) throw new Error", "HTTP refusal enters rollback");
    has(&canvas, "if (result && result.success === false) throw new Error", "application refusal enters rollback");
    has(&canvas, "window.SlidesUndo.recordDelete(elementId, el, slideIndex);", "only accepted delete is added to undo history");
    lacks(&canvas, "recordDelete(elementId, el, slideIndex);\n  }\n  this.removeHandles", "rejected delete is not recorded optimistically");
    has(&canvas, "this.selectElement(el);", "rollback restores the selection when its window is active");
    has(&canvas, "window.SlidesUndo.updateButtons();", "rollback refreshes undo controls");
}

#[test]
fn font_size_input_syncs_selection_and_validates_without_mutation() {
    let toolbar = source("botui/ui/suite/slides/modules/08_toolbar.js");
    has(&toolbar, "var size = document.getElementById(\"slFontSize\");", "font size toolbar sync");
    has(&toolbar, "size.value = isFinite(numericSize) ? String(numericSize) : \"\";", "selected target updates size field");
    has(&toolbar, "if (size && document.activeElement !== size)", "selection sync preserves active typing");
    has(&toolbar, "if (!/^(?:\\d+(?:[.,]\\d*)?|[.,]\\d+)$/.test(raw))", "whole input must be a decimal");
    has(&toolbar, "raw.replace(\",\", \".\")", "decimal comma is parsed as decimal point");
    lacks(&toolbar, "replace(/[^0-9.]/g, \"\")", "invalid characters are not stripped into a different number");
    has(&toolbar, "parseFloat(target.style.fontSize) === value", "unchanged size avoids writes");
    has(&toolbar, "else if (e.key === \"Escape\")", "Escape cancels the edit");
}
