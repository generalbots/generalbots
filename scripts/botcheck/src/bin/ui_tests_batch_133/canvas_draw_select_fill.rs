//! Rust port of botui/ui/suite/tests/webtest-uat-gaps/09_canvas_draw_select_fill.js.
//!
//! The JavaScript harness only loads canvas modules 01-04; selection helpers
//! live in 09_group_snap.js / 09a_selection_model.js, so this port asserts the
//! shipped contracts in both places and mirrors the draw/select/fill flow with
//! the pure-Rust canvas model.

use super::canvas_model::CanvasApp;
use super::support::{require_text, suite};

#[test]
fn draw_select_fill_sources_keep_tool_state_separate_from_selected_element() {
    let state = suite("canvas/modules/01_canvas_state_events.js");
    let render = suite("canvas/modules/02_canvas_render.js");
    let tools = suite("canvas/modules/03_canvas_tools.js");
    let selection = suite("canvas/modules/09_group_snap.js");
    let selection_model = suite("canvas/modules/09a_selection_model.js");

    require_text(
        &state,
        "C.selectTool = function selectTool(tool) {",
        "tool selection is exposed",
    );
    require_text(
        &state,
        "C.handleMouseDown = function handleMouseDown(e) {",
        "pointer down handles selection",
    );
    require_text(
        &state,
        "const hit = C.findElementAt(C.startX, C.startY);",
        "select tool hit-tests the click point",
    );
    require_text(
        &state,
        "const modal = window.GBModal || { prompt: prompt };",
        "text tool prompts for a label",
    );
    require_text(
        &state,
        "const finish = function (value) { C.applyTextPrompt(context, value); };",
        "text prompt feeds applyTextPrompt",
    );
    require_text(&state, "const base = {", "drawn element base carries colors");
    require_text(&render, "C.findElementAt = function findElementAt(x, y) {", "hit test exists");
    require_text(
        &render,
        "C.showElementProperties = function showElementProperties(el) {",
        "properties panel updater exists",
    );
    require_text(
        &render,
        "set(\"prop-fill\", el.fill || \"var(--id-surface-solid)\");",
        "properties panel shows selected fill",
    );
    require_text(
        &tools,
        "C.setStrokeColor = function setStrokeColor(color) {",
        "stroke color setter exists",
    );
    require_text(
        &tools,
        "C.setFillColor = function setFillColor(color) {",
        "fill color setter exists",
    );
    require_text(
        &tools,
        "C.selectedElement.fill = color;",
        "fill changes only the selected element",
    );
    require_text(
        &tools,
        "C.applyTextPrompt = function applyTextPrompt(context, value) {",
        "text prompt creates a text element",
    );
    require_text(
        &tools,
        "C.history = C.history.slice(0, C.historyIndex + 1);",
        "history truncates redo stack before appending",
    );
    require_text(
        &tools,
        "C.history.push(JSON.stringify(C.elements));",
        "history stores serialized elements",
    );
    require_text(
        &tools,
        "C.historyIndex = C.history.length - 1;",
        "history index points at newest snapshot",
    );
    require_text(
        &selection,
        "C.selectElement = function selectElement(el, additive) {",
        "selection helper exists in production module",
    );
    require_text(
        &selection,
        "C.snapshotSelection = function snapshotSelection() {",
        "drag snapshot helper exists",
    );
    require_text(
        &selection_model,
        "C.elementBox = function elementBox(el) {",
        "element geometry helper exists",
    );
}

#[test]
fn draw_circle_and_label_then_recolour_only_the_circle() {
    let mut app = CanvasApp::with_prompts(&["Label"]);
    app.set_fill_color("#ff0000");
    app.draw("ellipse", (20.0, 20.0), (40.0, 50.0));
    app.set_stroke_color("#0000ff");
    app.draw("text", (20.0, 60.0), (60.0, 80.0));

    assert_eq!(
        app.elements.len(),
        2,
        "expected circle + label, got {} elements",
        app.elements.len()
    );
    assert_eq!(app.elements[0].kind, "ellipse", "circle was not drawn as an ellipse");
    assert_eq!(app.elements[0].fill, "#ff0000", "circle is not red");
    assert_eq!(app.elements[1].kind, "text", "blue label was not drawn");
    assert_eq!(app.elements[1].text, "Label", "label text missing");
    assert_eq!(app.elements[1].stroke, "#0000ff", "label is not blue");

    app.select_tool("select");
    app.mouse_down(30.0, 35.0);
    assert!(
        app.selected_is(0),
        "clicking the circle did not select it"
    );
    assert_eq!(
        app.prop_fill, "#ff0000",
        "selected circle's red fill is not shown in the properties panel"
    );

    let label_fill = app.elements[1].fill.clone();
    let history_before = app.history_len();
    app.set_fill_color("#0000ff");

    assert_eq!(app.elements[0].fill, "#0000ff", "circle was not recoloured blue");
    assert_eq!(
        app.elements[1].fill, label_fill,
        "fill change leaked to the label"
    );
    assert_eq!(
        app.history_len(),
        history_before + 1,
        "the fill change was not saved in history"
    );
}
