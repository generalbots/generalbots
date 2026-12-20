use super::canvas_model::CanvasModel;
use super::support::{element_number, element_string, forbid_text, require_text, suite};

fn center(node: (f64, f64, f64, f64)) -> (f64, f64) {
    (node.0 + node.2 / 2.0, node.1 + node.3 / 2.0)
}

#[test]
fn canvas_org_chart_zoom_source_contracts() {
    let state = suite("canvas/modules/01_canvas_state_events.js");
    let tools = suite("canvas/modules/03_canvas_tools.js");
    let export = suite("canvas/modules/04_canvas_export_api.js");

    require_text(&state, "C.setZoomLabel = function setZoomLabel() {", "zoom label helper");
    require_text(&state, "label.textContent = Math.round(C.zoom * 100) + \"%\";", "zoom label shows live percent");
    require_text(&state, "C.handleMouseUp = function handleMouseUp(e) {", "drawing handler");
    require_text(&state, "type: C.currentTool,", "drawn elements use active tool");
    require_text(&state, "element.layer = C.activeLayerId;", "drawn elements get active layer");
    require_text(&tools, "var MIN_ZOOM = 0.1, MAX_ZOOM = 5, FIT_PADDING = 32;", "zoom limits");
    require_text(&tools, "C.zoom = Math.min(MAX_ZOOM, C.zoom * 1.2);", "zoomIn steps by 1.2");
    require_text(&tools, "C.resetZoom = function resetZoom() {", "resetZoom entry");
    require_text(&tools, "C.zoom = 1;", "resetZoom restores 100%");
    require_text(&tools, "C.applyTextPrompt = function applyTextPrompt(context, value) {", "text creation applies prompt");
    require_text(&tools, "text: text,", "text prompt result stored on element");
    require_text(&export, "} else if (el.type === \"text\") {", "text exports as vector text");
    require_text(&export, "esc(el.text)", "text content escaped on export");
    require_text(&export, "\"</text>\"", "text SVG closing tag present");
    require_text(&export, "C.exportSvg = function exportSvg(name, bg) {", "SVG export entry");
}

#[test]
fn canvas_org_chart_zoom_draws_tree_and_keeps_text_vector() {
    let names = [
        "CEO", "CFO", "COO", "CTO",
        "Ana", "Bruno", "Carla", "Diego", "Elisa", "Fabio", "Gina", "Hugo",
    ];
    let mut app = CanvasModel::with_prompts(&names);

    let mut nodes: Vec<(f64, f64, f64, f64)> = vec![(52.0, 5.0, 16.0, 12.0)];
    for x in [6.0, 52.0, 98.0] {
        nodes.push((x, 45.0, 16.0, 12.0));
    }
    for x in [0.0, 14.0, 28.0, 42.0, 56.0, 70.0, 84.0, 98.0] {
        nodes.push((x, 85.0, 12.0, 10.0));
    }

    app.set_fill_color("#dcfce7");
    for node in &nodes {
        app.draw(
            "rectangle",
            (node.0, node.1),
            (node.0 + node.2, node.1 + node.3),
        );
    }
    app.set_stroke_color("#15803d");
    let parent = center(nodes[0]);
    for index in 1..=3 {
        let child = center(nodes[index]);
        app.draw("line", parent, child);
    }
    for manager_index in 1..=3 {
        let from = center(nodes[manager_index]);
        let first = 4 + (manager_index - 1) * 3;
        let last = if manager_index == 3 { 12 } else { first + 3 };
        for index in first..last {
            let to = center(nodes[index]);
            app.draw("line", from, to);
        }
    }
    for node in &nodes {
        let point = center(*node);
        app.draw("text", (point.0 - 5.0, point.1), (point.0 - 5.0, point.1));
    }

    let rects: Vec<&serde_json::Value> = app
        .elements
        .iter()
        .filter(|el| element_string(el, "type") == "rectangle")
        .collect();
    let lines: Vec<&serde_json::Value> = app
        .elements
        .iter()
        .filter(|el| element_string(el, "type") == "line")
        .collect();
    let texts: Vec<&serde_json::Value> = app
        .elements
        .iter()
        .filter(|el| element_string(el, "type") == "text")
        .collect();
    assert_eq!(rects.len(), 12, "expected 12 org-chart nodes");
    let level1 = rects
        .iter()
        .filter(|rect| element_number(rect, "y") < 20.0)
        .count();
    let level2 = rects
        .iter()
        .filter(|rect| {
            let y = element_number(rect, "y");
            y >= 20.0 && y < 60.0
        })
        .count();
    let level3 = rects
        .iter()
        .filter(|rect| element_number(rect, "y") >= 60.0)
        .count();
    assert_eq!(
        (level1, level2, level3),
        (1, 3, 8),
        "expected a 1/3/8 three-level tree"
    );
    assert_eq!(lines.len(), 11, "expected 11 parent/child connectors");
    assert_eq!(texts.len(), 12, "not all 12 people are labelled");
    assert_eq!(element_string(texts[0], "text"), "CEO", "first label is CEO");
    assert_eq!(element_string(texts[11], "text"), "Hugo", "last label is Hugo");

    for _ in 0..4 {
        app.zoom_in();
    }
    assert!(app.zoom >= 2.0, "zoom did not reach 200%: {}", app.zoom);
    let label = app.zoom_label();
    let expected = format!("{}%", (app.zoom * 100.0).round() as i64);
    assert_eq!(label, expected, "zoom label does not reflect the live zoom");
    let numeric = match label.trim_end_matches('%').parse::<i32>() {
        Ok(value) => value,
        Err(_) => 0,
    };
    assert!(numeric >= 200, "zoom label is below 200%: {label}");

    let export = app.export_svg("orgchart");
    let svg = export.content.as_str();
    for name in names {
        require_text(
            svg,
            &format!(">{name}</text>"),
            &format!("name is not sharp/selectable vector text after zoom: {name}"),
        );
    }
    forbid_text(svg, "<image", "zoomed org chart was flattened to a bitmap");
    assert_eq!(export.download, "orgchart.svg", "org chart download name");

    app.reset_zoom();
    assert_eq!(app.zoom, 1.0, "resetZoom did not restore zoom value");
    assert_eq!(app.zoom_label(), "100%", "resetZoom did not restore 100% label");
}
