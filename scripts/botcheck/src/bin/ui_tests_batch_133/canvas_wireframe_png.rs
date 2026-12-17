//! Rust port of botui/ui/suite/tests/webtest-uat-gaps/11_canvas_wireframe_png.js.

use super::canvas_model::CanvasApp;
use super::support::{require_text, suite};

#[test]
fn wireframe_png_sources_prompt_labels_drag_and_export_scales() {
    let state = suite("canvas/modules/01_canvas_state_events.js");
    let render = suite("canvas/modules/02_canvas_render.js");
    let tools = suite("canvas/modules/03_canvas_tools.js");
    let selection = suite("canvas/modules/09_group_snap.js");
    let export = suite("canvas/modules/04_canvas_export_api.js");

    require_text(
        &state,
        "C.handleMouseMove = function handleMouseMove(e) {",
        "pointer move handles block dragging",
    );
    require_text(
        &state,
        "C.applySelectionMove(snap.dx, snap.dy);",
        "drag applies the pointer delta",
    );
    require_text(
        &state,
        "element = Object.assign({}, base, {",
        "shape elements copy the current style base",
    );
    require_text(
        &render,
        "set(\"prop-x\", Math.round(el.x));",
        "properties panel shows selected x",
    );
    require_text(
        &tools,
        "C.setStrokeColor = function setStrokeColor(color) {",
        "stroke setter exists",
    );
    require_text(
        &tools,
        "C.setFillColor = function setFillColor(color) {",
        "fill setter exists",
    );
    require_text(
        &tools,
        "C.applyTextPrompt = function applyTextPrompt(context, value) {",
        "text labels use the prompt helper",
    );
    require_text(
        &selection,
        "C.applySelectionMove = function applySelectionMove(dx, dy) {",
        "selection drag helper exists",
    );
    require_text(&selection, "el.x = snap.x + dx;", "drag updates x from snapshot");
    require_text(&selection, "el.y = snap.y + dy;", "drag updates y from snapshot");
    require_text(
        &export,
        "const format = (document.getElementById(\"export-format\") || {}).value || \"png\";",
        "export reads format",
    );
    require_text(
        &export,
        "const scale = parseInt((document.getElementById(\"export-scale\") || {}).value || \"2\");",
        "export reads integer scale",
    );
    require_text(
        &export,
        "const bg = (document.getElementById(\"export-bg\") || {}).checked;",
        "export reads background flag",
    );
    require_text(
        &export,
        "const name = (document.getElementById(\"canvas-name\") || {}).value || \"canvas\";",
        "export reads canvas name",
    );
    require_text(
        &export,
        "exporter.rasterise(C.composeSvg(bg), { scale: scale })",
        "PNG export rasterises composed SVG at requested scale",
    );
    require_text(
        &export,
        ".then(function (out) { return exporter.toBlob(out, \"image/png\"); })",
        "raster output converts to PNG blob",
    );
    require_text(
        &export,
        ".then(function (blob) { return exporter.saveBlob(blob, name + \".png\"); })",
        "PNG blob saved under canvas name",
    );
    require_text(
        &export,
        "if (el.type === \"rectangle\" || el.type === \"frame\") {",
        "composer emits rectangle blocks",
    );
    require_text(&export, "} else if (el.type === \"text\") {", "composer emits text labels");
}

#[test]
fn wireframe_blocks_drag_and_export_png_at_1x_and_2x() {
    let mut app = CanvasApp::with_prompts(&["Hero", "Menu", "Contact"]);

    app.set_fill_color("#fff3c4");
    app.draw("rectangle", (10.0, 5.0), (110.0, 25.0));
    app.draw("rectangle", (10.0, 30.0), (110.0, 55.0));
    app.draw("rectangle", (10.0, 60.0), (110.0, 78.0));
    app.set_stroke_color("#222222");
    app.draw("text", (12.0, 8.0), (12.0, 8.0));
    app.draw("text", (12.0, 33.0), (12.0, 33.0));
    app.draw("text", (12.0, 63.0), (12.0, 63.0));

    let blocks: Vec<usize> = app
        .elements
        .iter()
        .enumerate()
        .filter(|(_, el)| el.kind == "rectangle")
        .map(|(index, _)| index)
        .collect();
    let texts: Vec<usize> = app
        .elements
        .iter()
        .enumerate()
        .filter(|(_, el)| el.kind == "text")
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        blocks.len(),
        3,
        "expected three wireframe blocks, got {}",
        blocks.len()
    );
    assert_eq!(
        texts.len(),
        3,
        "expected three block labels, got {}",
        texts.len()
    );
    let labels = texts
        .iter()
        .map(|index| app.elements[*index].text.as_str())
        .collect::<Vec<&str>>()
        .join(",");
    assert_eq!(labels, "Hero,Menu,Contact", "block labels are missing");
    assert!(
        app.elements[blocks[0]].y < app.elements[blocks[1]].y
            && app.elements[blocks[1]].y < app.elements[blocks[2]].y,
        "hero/menu/contact blocks were not laid out top to bottom"
    );

    let start_x = app.elements[blocks[0]].x;
    let start_y = app.elements[blocks[0]].y;
    app.select_tool("select");
    app.mouse_down(90.0, 20.0);
    assert!(
        app.selected_is(blocks[0]),
        "clicking the hero block did not select it"
    );
    assert_eq!(
        app.prop_x.to_string(),
        (start_x.round() as i64).to_string(),
        "properties panel does not show the selected block"
    );
    app.mouse_move(100.0, 28.0);
    assert_eq!(
        app.elements[blocks[0]].x,
        start_x + 10.0,
        "horizontal drag did not move the selected block"
    );
    assert_eq!(
        app.elements[blocks[0]].y,
        start_y + 8.0,
        "vertical drag did not move the selected block"
    );

    for scale in ["1", "2"] {
        app.set_export_fields("png", scale, true, "wireframe");
        app.do_export();
    }

    assert_eq!(
        app.raster_calls.len(),
        2,
        "expected two PNG rasterisations, got {}",
        app.raster_calls.len()
    );
    assert_eq!(app.raster_calls[0].scale, 1, "first export is not 1x");
    assert_eq!(app.raster_calls[1].scale, 2, "second export is not 2x");
    let svg = app.raster_calls[1].svg.clone();
    for label in ["Hero", "Menu", "Contact"] {
        assert!(
            svg.contains(label),
            "exported PNG lost the {label} block"
        );
    }
    assert_eq!(
        app.saved.len(),
        2,
        "expected two PNG downloads, got {}",
        app.saved.len()
    );
    assert!(
        app.saved
            .iter()
            .all(|saved| saved.name == "wireframe.png" && saved.kind == "image/png"),
        "PNG downloads are missing or misnamed: {:?}",
        app.saved
    );
    assert_eq!(app.blobs.len(), 2, "no PNG blobs were created");
}
