use super::canvas_model::CanvasModel;
use super::support::{element_number, element_string, require_text, suite};
use std::collections::HashSet;
use std::f64::consts::PI;

fn point_on_circle(cx: f64, cy: f64, radius: f64, count: usize, index: usize) -> (f64, f64) {
    let angle = PI * 2.0 * index as f64 / count as f64;
    (
        cx + radius * angle.cos(),
        cy + radius * angle.sin(),
    )
}

fn overlaps(a: &serde_json::Value, b: &serde_json::Value) -> bool {
    let ax = element_number(a, "x");
    let ay = element_number(a, "y");
    let aw = element_number(a, "width");
    let ah = element_number(a, "height");
    let bx = element_number(b, "x");
    let by = element_number(b, "y");
    let bw = element_number(b, "width");
    let bh = element_number(b, "height");
    !(ax + aw <= bx || bx + bw <= ax || ay + ah <= by || by + bh <= ay)
}

#[test]
fn canvas_mindmap_rebalance_source_contracts() {
    let state = suite("canvas/modules/01_canvas_state_events.js");
    let tools = suite("canvas/modules/03_canvas_tools.js");
    let group = suite("canvas/modules/09_group_snap.js");

    require_text(&state, "type: C.currentTool,", "branch shapes retain active tool type");
    require_text(&state, "C.handleMouseUp = function handleMouseUp(e) {", "drawing handler");
    require_text(&state, "width: Math.abs(endX - C.startX),", "line and shape bounds from drag");
    require_text(&state, "height: Math.abs(endY - C.startY),", "line and shape bounds height");
    require_text(&state, "x1: C.startX,", "line start endpoint stored");
    require_text(&state, "y2: endY,", "line end endpoint stored");
    require_text(&tools, "C.updateElementProperty = function updateElementProperty(prop, value) {", "property update entry");
    require_text(&tools, "if (prop === \"x\") {", "x updates supported");
    require_text(&tools, "} else if (prop === \"y\") {", "y updates supported");
    require_text(&tools, "} else if (prop === \"width\" || prop === \"height\") {", "size updates supported");
    require_text(&tools, "translateElement(el, next - number(el.x, 0), 0);", "x change translates element");
    require_text(&tools, "translateElement(el, 0, next - number(el.y, 0));", "y change translates element");
    require_text(&tools, "resizeElementDimension(el, prop, parseInt(value) || 0);", "size change resizes element");
    require_text(&group, "C.updateElementProperty = function updateElementProperty(prop, value) {", "selection property override exists");
}

#[test]
fn canvas_mindmap_rebalance_avoids_overlap_and_preserves_centre() {
    let prompts = [
        "Digital Marketing", "SEO", "Ads", "Social", "Email", "Content", "Analytics",
        "Partnerships",
    ];
    let mut app = CanvasModel::with_prompts(&prompts);
    let cx = 60.0;
    let cy = 40.0;
    let radius = 42.0;

    app.set_fill_color("#fef3c7");
    app.draw("ellipse", (cx - 10.0, cy - 8.0), (cx + 10.0, cy + 8.0));
    app.draw("text", (cx - 14.0, cy), (cx - 14.0, cy));

    let mut six = Vec::new();
    app.set_fill_color("#dbeafe");
    for index in 0..6 {
        let point = point_on_circle(cx, cy, radius, 6, index);
        six.push(point);
        app.draw(
            "rectangle",
            (point.0 - 11.0, point.1 - 6.0),
            (point.0 + 11.0, point.1 + 6.0),
        );
    }
    app.set_stroke_color("#1e3a8a");
    for point in &six {
        app.draw("line", (cx, cy), *point);
    }
    for point in &six {
        app.draw("text", (point.0 - 6.0, point.1), (point.0 - 6.0, point.1));
    }

    let branch_indices = |model: &CanvasModel| -> Vec<usize> {
        model
            .elements
            .iter()
            .enumerate()
            .filter(|(_, el)| element_string(el, "type") == "rectangle")
            .map(|(index, _)| index)
            .collect()
    };
    let connector_indices = |model: &CanvasModel| -> Vec<usize> {
        model
            .elements
            .iter()
            .enumerate()
            .filter(|(_, el)| element_string(el, "type") == "line")
            .map(|(index, _)| index)
            .collect()
    };

    let mut branches = branch_indices(&app);
    let mut connectors = connector_indices(&app);
    assert_eq!(branches.len(), 6, "expected six mind-map branches");
    assert_eq!(connectors.len(), 6, "expected six branch connectors");
    let centre_index = match app
        .elements
        .iter()
        .position(|el| element_string(el, "type") == "ellipse")
    {
        Some(index) => index,
        None => {
            assert!(false, "central node is missing");
            0
        }
    };
    let centre = &app.elements[centre_index];
    assert_eq!(
        (element_number(centre, "x"), element_number(centre, "y")),
        (cx - 10.0, cy - 8.0),
        "central node position is wrong"
    );

    app.set_fill_color("#dbeafe");
    app.draw("rectangle", (100.0, 5.0), (122.0, 17.0));
    app.set_stroke_color("#1e3a8a");
    app.draw("line", (cx, cy), (111.0, 11.0));
    app.draw("text", (100.0, 8.0), (100.0, 8.0));
    branches = branch_indices(&app);
    connectors = connector_indices(&app);
    assert_eq!(
        (branches.len(), connectors.len()),
        (7, 7),
        "seventh branch did not produce seven branches and connectors"
    );

    for (index, element_index) in branches.iter().enumerate() {
        let point = point_on_circle(cx, cy, radius, 7, index);
        app.selected_index = Some(*element_index);
        app.update_element_property("x", (point.0 - 11.0).round());
        app.update_element_property("y", (point.1 - 6.0).round());
    }
    for (index, element_index) in connectors.iter().enumerate() {
        let point = point_on_circle(cx, cy, radius, 7, index);
        app.selected_index = Some(*element_index);
        app.update_element_property("x", cx);
        app.update_element_property("y", cy);
        app.update_element_property("width", (point.0 - cx).round());
        app.update_element_property("height", (point.1 - cy).round());
    }

    for a in 0..branches.len() {
        for b in (a + 1)..branches.len() {
            let first = &app.elements[branches[a]];
            let second = &app.elements[branches[b]];
            assert!(
                !overlaps(first, second),
                "branches {a} and {b} overlap after rebalancing"
            );
        }
    }
    for (index, element_index) in connectors.iter().enumerate() {
        let point = point_on_circle(cx, cy, radius, 7, index);
        let line = &app.elements[*element_index];
        let end_x = element_number(line, "x") + element_number(line, "width");
        let end_y = element_number(line, "y") + element_number(line, "height");
        assert!(
            (end_x - point.0).abs() <= 1.0 && (end_y - point.1).abs() <= 1.0,
            "connector {index} no longer meets its rebalanced branch"
        );
    }

    let labels: Vec<&serde_json::Value> = app
        .elements
        .iter()
        .filter(|el| element_string(el, "type") == "text")
        .collect();
    assert_eq!(labels.len(), 8, "expected centre and seven branch labels");
    let mut distinct: HashSet<String> = HashSet::new();
    for el in &labels {
        distinct.insert(element_string(el, "text"));
    }
    assert_eq!(distinct.len(), 8, "rebalancing lost or duplicated branch labels");
    assert!(distinct.contains("Partnerships"), "seventh branch label missing");
    let centre = &app.elements[centre_index];
    assert_eq!(
        (element_number(centre, "x"), element_number(centre, "y")),
        (cx - 10.0, cy - 8.0),
        "rebalancing moved the central node"
    );
    require_text(&app.zoom_label(), "%", "mind-map model remains initialized");
}
