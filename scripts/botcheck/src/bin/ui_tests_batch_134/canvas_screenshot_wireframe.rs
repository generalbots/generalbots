use super::canvas_model::CanvasModel;
use super::support::{element_number, element_string, require_text, suite};

#[test]
fn canvas_screenshot_wireframe_source_contracts() {
    let state = suite("canvas/modules/01_canvas_state_events.js");
    let render = suite("canvas/modules/02_canvas_render.js");
    let group = suite("canvas/modules/09_group_snap.js");
    let export = suite("canvas/modules/04_canvas_export_api.js");

    require_text(&state, "C.handleMouseDown = function handleMouseDown(e) {", "pointer down handler");
    require_text(&state, "C.handleMouseMove = function handleMouseMove(e) {", "pointer move handler");
    require_text(&state, "C.handleMouseUp = function handleMouseUp(e) {", "pointer up handler");
    require_text(&render, "C.findElementAt = function findElementAt(x, y) {", "hit test helper");
    require_text(&render, "for (let i = C.elements.length - 1; i >= 0; i--) {", "topmost hit wins");
    require_text(&group, "C.snapshotSelection = function snapshotSelection() {", "drag snapshot records origins");
    require_text(&group, "C.applySelectionMove = function applySelectionMove(dx, dy) {", "selection move helper");
    require_text(&group, "el.x = snap.x + dx;", "drag moves selected element x");
    require_text(&group, "el.y = snap.y + dy;", "drag moves selected element y");
    require_text(&export, "C.backgroundLayerSvg = function backgroundLayerSvg() {", "background layer helper");
    require_text(&export, "const host = document.getElementById(\"canvas-bg-svg\");", "background host id");
    require_text(&export, "const markup = layer ? layer.outerHTML : String(host.innerHTML || \"\").trim();", "background reads embedded SVG");
    require_text(&export, "C.composeSvg = function composeSvg(bg) {", "composed SVG entry");
    require_text(&export, "const layer = C.backgroundLayerSvg();", "compose includes background layer");
    require_text(&export, "if (layer) svg += layer;", "background appended to composed SVG");
    require_text(&export, "esc(el.text)", "wireframe label escaped and exported");
    require_text(&export, "C.exportSvg = function exportSvg(name, bg) {", "SVG export entry");
}

#[test]
fn canvas_screenshot_wireframe_overlays_and_moves_one_shape() {
    let mut app = CanvasModel::with_prompts(&["Header", "Sidebar", "Card"]);
    let shot = concat!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\">",
        "<rect x=\"0\" y=\"0\" width=\"120\" height=\"80\" fill=\"#94a3b8\"/>",
        "<text x=\"4\" y=\"12\">screenshot</text></svg>"
    );
    app.background_svg = shot.to_string();

    let layer = app.compose_svg(true);
    require_text(&layer, "#94a3b8", "screenshot was not loaded as background layer");
    require_text(&layer, "screenshot", "screenshot text missing from background layer");

    app.set_stroke_color("#2563eb");
    app.draw("rectangle", (5.0, 5.0), (115.0, 20.0));
    app.draw("rectangle", (5.0, 25.0), (60.0, 70.0));
    app.draw("text", (8.0, 28.0), (8.0, 28.0));

    let rect_indices: Vec<usize> = app
        .elements
        .iter()
        .enumerate()
        .filter(|(_, el)| element_string(el, "type") == "rectangle")
        .map(|(index, _)| index)
        .collect();
    assert_eq!(rect_indices.len(), 2, "expected two wireframe shapes");

    let composed = app.compose_svg(true);
    require_text(&composed, "#94a3b8", "composed picture lost screenshot background");
    require_text(&composed, "Header", "editable wireframe label missing from composed picture");
    require_text(&composed, "#2563eb", "editable wireframe stroke missing from composed picture");
    require_text(&composed, "screenshot", "background text was dropped from export");

    let header_index = rect_indices[0];
    let card_index = rect_indices[1];
    let header_before = (
        element_number(&app.elements[header_index], "x"),
        element_number(&app.elements[header_index], "y"),
    );
    let background_before = app.background_svg.clone();

    app.select_tool("select");
    app.handle_mouse_down(30.0, 60.0);
    assert_eq!(
        app.selected_index,
        Some(card_index),
        "clicking the card shape did not select it"
    );
    app.handle_mouse_move(45.0, 70.0);
    app.handle_mouse_up();
    let card = &app.elements[card_index];
    assert_eq!(
        (element_number(card, "x"), element_number(card, "y")),
        (20.0, 35.0),
        "selected shape was not moved to the drag position"
    );
    let header = &app.elements[header_index];
    assert_eq!(
        (element_number(header, "x"), element_number(header, "y")),
        header_before,
        "moving one shape also moved its sibling"
    );
    assert_eq!(
        app.background_svg, background_before,
        "moving a shape also moved the background image"
    );

    let export = app.export_svg("screenshot-wireframe");
    let svg = export.content.as_str();
    require_text(svg, "#94a3b8", "exported wireframe lost screenshot background color");
    require_text(svg, "screenshot", "exported wireframe lost screenshot background text");
    require_text(svg, "x=\"20\" y=\"35\"", "export shows shape at old position");
    require_text(svg, "x=\"5\" y=\"5\"", "export lost the unmoved sibling shape");
    assert_eq!(
        export.download, "screenshot-wireframe.svg",
        "wireframe download name"
    );
}
