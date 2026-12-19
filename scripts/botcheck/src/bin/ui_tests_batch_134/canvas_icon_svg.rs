use super::canvas_model::CanvasModel;
use super::support::{
    count_matches, element_string, forbid_text, require_match, require_text, suite,
};

#[test]
fn canvas_icon_svg_source_contracts() {
    let state = suite("canvas/modules/01_canvas_state_events.js");
    let render = suite("canvas/modules/02_canvas_render.js");
    let tools = suite("canvas/modules/03_canvas_tools.js");
    let export = suite("canvas/modules/04_canvas_export_api.js");
    let group = suite("canvas/modules/09_group_snap.js");

    require_text(&state, "C.selectTool = function selectTool(tool) {", "tool selection entry");
    require_text(&state, "C.handleMouseDown = function handleMouseDown(e) {", "pointer down handler");
    require_text(&state, "type: C.currentTool,", "drawn element uses active tool");
    require_text(&state, "width: Math.abs(endX - C.startX),", "rectangle width from drag");
    require_text(&state, "height: Math.abs(endY - C.startY),", "rectangle height from drag");
    require_match(
        &state,
        r"const hit = C\.findElementAt\(C\.startX, C\.startY\);",
        "select tool hit-tests the canvas",
    );
    require_text(&render, "C.showElementProperties = function showElementProperties(el) {", "properties panel entry");
    require_text(&render, "panel.classList.toggle(\"hidden\", !el);", "properties panel visibility");
    require_text(
        &render,
        "set(\"prop-fill\", el.fill || \"var(--id-surface-solid)\");",
        "properties panel shows selected fill",
    );
    require_text(&render, "C.findElementAt = function findElementAt(x, y) {", "hit test helper");
    require_text(&render, "for (let i = C.elements.length - 1; i >= 0; i--) {", "topmost hit wins");
    require_text(&group, "C.selectElement = function selectElement(el, additive) {", "selection helper");
    require_text(&tools, "C.setFillColor = function setFillColor(color) {", "fill color setter");
    require_text(&tools, "C.setStrokeColor = function setStrokeColor(color) {", "stroke color setter");
    require_text(&export, "C.composeSvg = function composeSvg(bg) {", "SVG composition");
    require_text(&export, "if (el.type === \"rectangle\" || el.type === \"frame\") {", "rectangles export as vectors");
    require_text(&export, "} else if (el.type === \"ellipse\") {", "ellipses export as vectors");
    require_text(
        &export,
        "} else if (el.type === \"line\" || el.type === \"arrow\" || el.type === \"connector\") {",
        "lines export as vectors",
    );
    require_text(&export, "C.exportSvg = function exportSvg(name, bg) {", "SVG export entry");
    require_text(&export, "type: \"image/svg+xml\"", "SVG blob MIME");
    require_text(&export, "link.download = name + \".svg\";", "SVG download name");
}

#[test]
fn canvas_icon_svg_draws_selects_and_exports_vector_paths() {
    let mut app = CanvasModel::new();

    app.set_fill_color("transparent");
    app.draw("rectangle", (20.0, 10.0), (80.0, 35.0));
    app.set_fill_color("#111111");
    app.draw("ellipse", (25.0, 45.0), (35.0, 55.0));
    app.draw("ellipse", (65.0, 45.0), (75.0, 55.0));
    app.set_stroke_color("#111111");
    app.draw("line", (10.0, 10.0), (20.0, 10.0));
    app.draw("line", (35.0, 14.0), (35.0, 32.0));

    let body_index = match app
        .elements
        .iter()
        .position(|el| element_string(el, "type") == "rectangle")
    {
        Some(index) => index,
        None => {
            assert!(false, "cart body was not drawn");
            0
        }
    };
    let wheels = app
        .elements
        .iter()
        .filter(|el| element_string(el, "type") == "ellipse")
        .count();
    let lines = app
        .elements
        .iter()
        .filter(|el| element_string(el, "type") == "line")
        .count();
    assert_eq!(wheels, 2, "expected two wheels, got {wheels}");
    assert_eq!(lines, 2, "expected a handle and bars, got {lines}");

    app.select_tool("select");
    app.handle_mouse_down(50.0, 22.0);
    assert_eq!(
        app.selected_index,
        Some(body_index),
        "clicking the cart body did not select it"
    );
    assert_eq!(
        app.selected_fill(),
        "transparent",
        "selected icon fill is shown in the properties panel"
    );
    assert!(app.properties_visible(), "properties panel stayed hidden for selected icon");

    let blob = app.export_svg("cart-icon");
    assert_eq!(blob.mime, "image/svg+xml", "no SVG blob was produced");
    let markup = blob.content.as_str();
    require_text(markup, "<rect ", "cart body is missing from the SVG");
    assert_eq!(
        count_matches(markup, "<ellipse "),
        2,
        "wheels are missing from the SVG"
    );
    assert_eq!(
        count_matches(markup, "<line "),
        2,
        "handle/bars are missing from the SVG"
    );
    forbid_text(markup, "<image", "SVG embeds a bitmap instead of paths");
    assert_eq!(
        blob.download, "cart-icon.svg",
        "SVG was not offered under the expected name"
    );
}
