use super::canvas_model::{
    decode_document, encode_document, Canvas, Element, Layer, Point,
};
use super::util::{js_line_count, read, LOCALES};
use serde_json::{json, Value};

fn make_canvas(layers: Option<Vec<Layer>>) -> Canvas {
    let mut canvas = Canvas::new();
    canvas.reset_scene(layers);
    canvas
}

fn layer_from_value(value: &Value) -> Layer {
    Layer::new(
        value.get("id").and_then(|v| v.as_str()).unwrap_or(""),
        value.get("name").and_then(|v| v.as_str()).unwrap_or(""),
        value.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false),
        value.get("locked").and_then(|v| v.as_bool()).unwrap_or(false),
    )
}

fn element_from_value(value: &Value) -> Element {
    let points = value.get("points").and_then(|v| v.as_array()).map(|items| {
        items
            .iter()
            .map(|item| Point {
                x: item.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0),
                y: item.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0),
            })
            .collect()
    });
    Element {
        id: value.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string(),
        kind: value.get("type").and_then(|v| v.as_str()).unwrap_or("rectangle").to_string(),
        x: value.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0),
        y: value.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0),
        width: value.get("width").and_then(|v| v.as_f64()).unwrap_or(0.0),
        height: value.get("height").and_then(|v| v.as_f64()).unwrap_or(0.0),
        rotation: value.get("rotation").and_then(|v| v.as_f64()).unwrap_or(0.0),
        group: value.get("group").and_then(|v| v.as_str()).map(|s| s.to_string()),
        locked: value.get("locked").and_then(|v| v.as_bool()).unwrap_or(false),
        layer: value.get("layer").and_then(|v| v.as_str()).map(|s| s.to_string()),
        points,
    }
}

#[test]
fn issue_3498_snap_selection_history_and_layers() {
    let mut c = make_canvas(None);
    let target = Element::simple("target", "rectangle", 100.0, 100.0, 100.0, 100.0, "layer_1");
    let moving = Element::simple("moving", "rectangle", 97.0, 297.0, 20.0, 20.0, "layer_1");
    c.elements = vec![target, moving];
    c.select_elements(&["moving"]);
    c.zoom = 0.25;
    let snapped = c.compute_snap(0.0, 0.0);
    assert_eq!(snapped.0, 3.0);
    c.zoom = 4.0;
    let snapped = c.compute_snap(0.0, 0.0);
    assert_eq!(snapped.0, 0.0);

    let mut c = make_canvas(None);
    let target = Element::simple("target", "rectangle", 700.0, 100.0, 20.0, 20.0, "layer_1");
    let a = Element::simple("a", "rectangle", 100.0, 100.0, 20.0, 20.0, "layer_1");
    let b = Element::simple("b", "rectangle", 150.0, 100.0, 20.0, 20.0, "layer_1");
    c.elements = vec![target, a, b];
    c.select_elements(&["a", "b"]);
    c.pan_x = -500.0;
    c.zoom = 1.0;
    let snapped = c.compute_snap(527.0, 0.0);
    assert_eq!(snapped.0, 530.0);
    let guide = c.snap_guides.iter().find(|item| item.axis == "x");
    assert!(guide.is_some(), "a vertical snap guide is shown");
    if let Some(guide) = guide {
        assert_eq!(guide.at, 700.0);
    }
    assert!(c.gap_hints.is_empty());

    let mut c = make_canvas(Some(vec![
        Layer::new("layer_1", "Layer 1", false, false),
        Layer::new("layer_2", "Hidden", true, false),
    ]));
    let hidden = Element::simple("hidden", "rectangle", 100.0, 100.0, 100.0, 100.0, "layer_2");
    let moving = Element::simple("moving", "rectangle", 97.0, 297.0, 20.0, 20.0, "layer_1");
    c.elements = vec![hidden, moving];
    c.select_elements(&["moving"]);
    let snapped = c.compute_snap(0.0, 0.0);
    assert_eq!(snapped.0, 0.0);
    assert_eq!(c.find_element_at(120.0, 120.0), None);
    c.zoom = 0.2;
    let visible = Element::simple("visible", "rectangle", 100.0, 100.0, 20.0, 20.0, "layer_1");
    c.elements = vec![visible];
    assert_eq!(
        c.find_element_at(135.0, 110.0),
        Some("visible".to_string())
    );
    c.zoom = 5.0;
    assert_eq!(c.find_element_at(135.0, 110.0), None);

    let mut c = make_canvas(None);
    let mut el = Element::simple("a", "pencil", 10.0, 20.0, 0.0, 0.0, "layer_1");
    el.points = Some(vec![Point { x: 10.0, y: 20.0 }]);
    c.elements = vec![el];
    c.select_elements(&["a"]);
    c.apply_selection_move(12.0, 8.0);
    assert_eq!(c.elements[0].x, 22.0);
    c.cancel_selection_move();
    assert_eq!(c.elements[0].x, 10.0);
    assert_eq!(
        c.elements[0].points.as_ref().and_then(|p| p.first()).map(|p| p.x),
        Some(10.0)
    );
    assert!(c.drag_cancelled);
    assert!(!c.note_hidden);

    let mut c = make_canvas(None);
    let mut a = Element::simple("a", "rectangle", 10.0, 20.0, 20.0, 20.0, "layer_1");
    a.rotation = 45.0;
    let mut b = Element::simple("b", "rectangle", 50.0, 20.0, 20.0, 20.0, "layer_1");
    b.rotation = 15.0;
    c.elements = vec![a, b];
    c.save_history();
    c.select_elements(&["a", "b"]);
    c.apply_selection_move(10.0, 5.0);
    c.save_history();
    c.undo();
    assert_eq!(c.elements[0].x, 10.0);
    assert_eq!(c.elements[0].rotation, 45.0);
    assert_eq!(c.selected_ids.len(), 2);
    let selected = c.selected_list();
    assert_eq!(selected.first().map(|e| e.id.as_str()), Some("a"));
    c.redo();
    assert_eq!(c.elements[0].x, 20.0);
    assert_eq!(c.elements[1].x, 60.0);
    for _cycle in 0..3 {
        let ids: Vec<String> = c.elements.iter().take(2).map(|e| e.id.clone()).collect();
        let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
        c.select_elements(&refs);
        c.apply_selection_move(5.0, 5.0);
        c.save_history();
        c.undo();
        assert_eq!(c.elements[0].x, 20.0);
        assert_eq!(c.elements[1].x, 60.0);
        assert_eq!(c.elements[0].rotation, 45.0);
        assert_eq!(c.selected_ids.len(), 2);
    }

    let mut c = make_canvas(Some(vec![Layer::new("layer_1", "Layer 1", false, true)]));
    let a = Element::simple("a", "rectangle", 10.0, 20.0, 20.0, 20.0, "layer_1");
    let b = Element::simple("b", "rectangle", 50.0, 20.0, 20.0, 20.0, "layer_1");
    c.elements = vec![a, b];
    c.select_elements(&["a", "b"]);
    c.apply_selection_move(10.0, 10.0);
    assert_eq!(c.elements[0].x, 10.0);
    c.delete_selected();
    assert_eq!(c.elements.len(), 2);
    assert!(!c.note_hidden);

    let doc = json!({
        "kind": "canvas-draw",
        "version": 2,
        "title": "Board",
        "elements": [
            { "id": "a", "type": "rectangle", "x": 1, "y": 2, "width": 10, "height": 20,
              "rotation": 45, "group": "g1", "locked": true, "layer": "layer_2" },
            { "id": "b", "type": "ellipse", "x": 50, "y": 60, "width": 30, "height": 40,
              "layer": "layer_1" }
        ],
        "connectors": [{ "from": "a", "to": "b" }],
        "layers": [
            { "id": "layer_1", "name": "Layer 1", "hidden": false, "locked": false },
            { "id": "layer_2", "name": "Layer 2", "hidden": true, "locked": true }
        ],
        "activeLayerId": "layer_2"
    });
    let stored = encode_document(&doc);
    assert_eq!(stored["version"], json!(3));
    assert_eq!(stored["layers"], doc["layers"]);
    assert_eq!(stored["activeLayerId"], json!("layer_2"));
    assert_eq!(stored["connectors"], doc["connectors"]);
    assert_eq!(stored["elements"][0]["$x"]["group"], json!("g1"));
    assert_eq!(stored["elements"][0]["$x"]["locked"], json!(true));
    let stored_text = serde_json::to_string(&stored).unwrap_or_default();
    let back = decode_document(&stored_text);
    assert_eq!(back["layers"], doc["layers"]);
    assert_eq!(back["activeLayerId"], json!("layer_2"));
    assert_eq!(back["connectors"], doc["connectors"]);
    assert_eq!(back["elements"][0]["rotation"], json!(45));
    assert_eq!(back["elements"][0]["group"], json!("g1"));
    assert_eq!(back["elements"][0]["locked"], json!(true));
    assert_eq!(back["elements"][0]["layer"], json!("layer_2"));

    let layers: Vec<Layer> = back["layers"]
        .as_array()
        .map(|items| items.iter().map(layer_from_value).collect())
        .unwrap_or_default();
    let elements: Vec<Element> = back["elements"]
        .as_array()
        .map(|items| items.iter().map(element_from_value).collect())
        .unwrap_or_default();
    let mut c = Canvas::new();
    c.set_document_layers(&layers, back["activeLayerId"].as_str());
    c.set_canvas_elements(elements);
    assert_eq!(
        c.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(),
        vec!["Layer 1", "Layer 2"]
    );
    assert_eq!(c.active_layer_id, "layer_2");
    assert_eq!(c.elements[0].group.as_deref(), Some("g1"));
    assert!(c.elements[0].locked);

    let mut c = make_canvas(None);
    let a = Element::simple("a", "rectangle", 0.0, 0.0, 10.0, 10.0, "layer_1");
    let b = Element::simple("b", "text", 20.0, 0.0, 10.0, 10.0, "layer_1");
    c.elements = vec![a, b];
    c.render_layers();
    let second = c
        .layer_rows
        .iter()
        .find(|row| {
            row.classes.iter().any(|class| class == "layer-element")
                && row.attrs.get("data-element-id").map(String::as_str) == Some("b")
        })
        .cloned();
    assert!(second.is_some());
    if let Some(second) = second {
        c.document_active = Some(second.attrs.clone());
        c.click_layer_element("b", false);
        assert_eq!(c.primary_id.as_deref(), Some("b"));
        let focused = c
            .document_active
            .as_ref()
            .and_then(|attrs| attrs.get("data-element-id"))
            .cloned();
        assert_eq!(focused.as_deref(), Some("b"));
    }

    let page = read("botui/ui/suite/canvas/canvas.html");
    let mut previous: i64 = -1;
    for file in [
        "09a_selection_model.js",
        "09b_snap.js",
        "09c_layers.js",
        "09_group_snap.js",
    ] {
        let at = page.find(file).map(|v| v as i64).unwrap_or(-1);
        assert!(at != -1, "{file} is loaded");
        assert!(at > previous, "{file} loads after the previous module");
        previous = at;
    }
    let group = read("botui/ui/suite/canvas/modules/09_group_snap.js");
    assert!(!group.contains("alert(") && !group.contains("confirm("));
    assert!(js_line_count(&group) <= 450);
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/suite-canvas.ftl"));
        for key in [
            "canvas-selection-hint",
            "canvas-selection-locked",
            "canvas-drag-cancelled",
        ] {
            assert!(catalog.contains(&format!("{key} =")), "{locale} carries {key}");
        }
    }
    let project = read("botui/ui/suite/canvas/modules/05_project_draw.js");
    assert!(project.contains("encodeDocument"));
    assert!(project.contains("setDocumentLayers"));
    let drive = read("botui/ui/suite/canvas/modules/06_drive_draw.js");
    assert!(drive.contains("encodeDocument"));
    assert!(drive.contains("parsed.connectors"));
}
