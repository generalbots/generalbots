//! Rust port of botui/ui/suite/tests/webtest-uat-gaps/12_canvas_flowchart_svg.js.

use super::canvas_model::CanvasApp;
use super::support::{count_matches, require_text, suite};

#[test]
fn flowchart_svg_sources_emit_selectable_text_and_line_connectors() {
    let state = suite("canvas/modules/01_canvas_state_events.js");
    let export = suite("canvas/modules/04_canvas_export_api.js");

    require_text(
        &state,
        "} else if (C.currentTool === \"line\" || C.currentTool === \"arrow\" || C.currentTool === \"connector\") {",
        "line tools create endpoint shapes",
    );
    require_text(&state, "x1: C.startX,", "line stores start x endpoint");
    require_text(&state, "y1: C.startY,", "line stores start y endpoint");
    require_text(&state, "x2: endX,", "line stores end x endpoint");
    require_text(&state, "y2: endY,", "line stores end y endpoint");
    require_text(&export, "C.composeSvg = function composeSvg(bg) {", "SVG composer exists");
    require_text(
        &export,
        "} else if (el.type === \"line\" || el.type === \"arrow\" || el.type === \"connector\") {",
        "composer renders connectors as lines",
    );
    require_text(
        &export,
        "svg += '<line x1=\"' + lx1 + '\" y1=\"' + ly1 + '\" x2=\"' + lx2 + '\" y2=\"' + ly2 +",
        "line SVG carries explicit endpoints",
    );
    require_text(&export, "} else if (el.type === \"text\") {", "composer renders labels as text");
    require_text(
        &export,
        "svg += '<text x=\"' + el.x + '\" y=\"' + el.y + '\" font-size=\"' + (el.fontSize || 18) +",
        "text SVG carries position and font size",
    );
    require_text(
        &export,
        "esc(el.text) + \"</text>\"",
        "text labels are escaped selectable SVG text",
    );
    require_text(&export, "C.exportSvg = function exportSvg(name, bg) {", "SVG export exists");
    require_text(
        &export,
        "const blob = new Blob([svg], { type: \"image/svg+xml\" });",
        "SVG blob type",
    );
    require_text(&export, "link.download = name + \".svg\";", "SVG download name");
}

#[test]
fn flowchart_draws_left_to_right_and_exports_selectable_svg() {
    let mut app = CanvasApp::with_prompts(&["Compras", "Aprovar", "Financeiro"]);

    app.set_fill_color("#e0f2fe");
    app.draw("rectangle", (10.0, 10.0), (60.0, 40.0));
    app.draw("rectangle", (70.0, 10.0), (120.0, 40.0));
    app.set_stroke_color("#334155");
    app.draw("arrow", (60.0, 25.0), (70.0, 25.0));
    app.draw("text", (16.0, 20.0), (16.0, 20.0));
    app.draw("text", (76.0, 20.0), (76.0, 20.0));

    let rectangles: Vec<usize> = app
        .elements
        .iter()
        .enumerate()
        .filter(|(_, el)| el.kind == "rectangle")
        .map(|(index, _)| index)
        .collect();
    let arrows: Vec<usize> = app
        .elements
        .iter()
        .enumerate()
        .filter(|(_, el)| el.kind == "arrow")
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        rectangles.len(),
        2,
        "expected two initial nodes, got {}",
        rectangles.len()
    );
    assert!(
        app.elements[rectangles[0]].x < app.elements[rectangles[1]].x,
        "nodes are not drawn left-to-right"
    );
    assert_eq!(arrows.len(), 1, "the first connector is missing");

    app.draw("rectangle", (130.0, 10.0), (180.0, 40.0));
    app.draw("arrow", (120.0, 25.0), (130.0, 25.0));
    app.draw("text", (136.0, 20.0), (136.0, 20.0));
    let rectangles: Vec<usize> = app
        .elements
        .iter()
        .enumerate()
        .filter(|(_, el)| el.kind == "rectangle")
        .map(|(index, _)| index)
        .collect();
    let arrows: Vec<usize> = app
        .elements
        .iter()
        .enumerate()
        .filter(|(_, el)| el.kind == "arrow")
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        rectangles.len(),
        3,
        "expected three nodes after adding one, got {}",
        rectangles.len()
    );
    assert!(
        app.elements[rectangles[0]].x < app.elements[rectangles[1]].x
            && app.elements[rectangles[1]].x < app.elements[rectangles[2]].x,
        "the added node broke the left-to-right order"
    );
    assert_eq!(
        arrows.len(),
        2,
        "adding a node dropped a connector: {}",
        arrows.len()
    );
    let first_arrow = &app.elements[arrows[0]];
    let second_arrow = &app.elements[arrows[1]];
    assert_eq!(
        first_arrow.x + first_arrow.width,
        app.elements[rectangles[1]].x,
        "first connector no longer joins its neighbouring node"
    );
    assert_eq!(
        second_arrow.x + second_arrow.width,
        app.elements[rectangles[2]].x,
        "second connector no longer joins its neighbouring node"
    );

    app.export_svg("flowchart", false);
    let svg = match app.blobs.last() {
        Some(blob) => blob,
        None => {
            assert!(false, "no SVG blob was produced");
            return;
        }
    };
    assert_eq!(svg.kind, "image/svg+xml", "export is not an SVG");
    let markup = svg.parts.concat();
    for label in ["Compras", "Aprovar", "Financeiro"] {
        assert!(
            markup.contains(&format!(">{label}</text>")),
            "caption is not selectable SVG text: {label}"
        );
    }
    assert_eq!(
        count_matches(&markup, "<line "),
        2,
        "SVG lost one of the connectors: {markup}"
    );
    assert!(
        !markup.contains("<image"),
        "SVG embeds a bitmap instead of paths"
    );
    let link = match app.links.last() {
        Some(link) => link,
        None => {
            assert!(false, "SVG was not offered for download");
            return;
        }
    };
    assert_eq!(
        link.download, "flowchart.svg",
        "SVG was not offered for download"
    );
}
