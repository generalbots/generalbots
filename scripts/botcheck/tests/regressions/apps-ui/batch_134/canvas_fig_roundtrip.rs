use super::canvas_model::CanvasModel;
use super::support::{
    element_number, element_string, forbid_text, require_match, require_text, suite,
};
use serde_json::Value;

#[test]
fn canvas_fig_roundtrip_source_contracts() {
    let state = suite("canvas/modules/01_canvas_state_events.js");
    let tools = suite("canvas/modules/03_canvas_tools.js");
    let export = suite("canvas/modules/04_canvas_export_api.js");
    let layers = suite("canvas/modules/09c_layers.js");

    require_text(&state, "C.handleMouseUp = function handleMouseUp(e) {", "drawing completes on pointer up");
    require_text(&state, "type: C.currentTool,", "frames and blocks keep the active tool type");
    require_text(&state, "element.layer = C.activeLayerId;", "drawn elements bind to the active layer");
    require_text(&tools, "C.addLayer = function addLayer() {", "layer creation entry");
    require_text(&tools, "const newId = \"layer_\" + (C.layers.length + 1);", "layer ids are sequential");
    require_text(&tools, "C.activeLayerId = newId;", "new layer becomes active");
    require_text(&tools, "C.setFillColor = function setFillColor(color) {", "fill color setter");
    require_text(&tools, "C.setStrokeColor = function setStrokeColor(color) {", "stroke color setter");
    require_text(&tools, "C.applyTextPrompt = function applyTextPrompt(context, value) {", "text prompt creates elements");
    require_text(&layers, "C.ensureElementLayers = function ensureElementLayers() {", "layer restoration helper");
    require_text(&export, "} else if (format === \"json\") {", "structured JSON export branch");
    require_text(
        &export,
        "JSON.stringify({ elements: C.elements, zoom: C.zoom, panX: C.panX, panY: C.panY })",
        "JSON export keeps elements and viewport",
    );
    require_text(&export, "type: \"application/json\",", "design file MIME");
    require_text(&export, "link.download = name + \".json\";", "design file download name");
    require_text(&export, "setCanvasElements: function (arr) {", "re-import entry");
    require_text(&export, "C.elements = Array.isArray(arr) ? arr : [];", "re-import replaces elements");
    require_text(&export, "if (C.ensureElementLayers) C.ensureElementLayers();", "re-import restores layers");
    require_text(&export, "if (el.type === \"rectangle\" || el.type === \"frame\") {", "frames share vector rectangle export");
    forbid_text(&export, "QUJD", "structured export must not embed a bitmap");
}

#[test]
fn canvas_fig_roundtrip_exports_and_restores_structured_design() {
    let mut app = CanvasModel::with_prompts(&["Hero", "Features", "Pricing", "Contact"]);

    app.set_fill_color("#f8fafc");
    app.draw("frame", (5.0, 5.0), (115.0, 30.0));
    app.draw("frame", (5.0, 40.0), (115.0, 70.0));
    app.set_fill_color("#dbeafe");
    app.draw("rectangle", (10.0, 10.0), (110.0, 25.0));
    app.add_layer();
    app.draw("rectangle", (10.0, 45.0), (110.0, 65.0));
    app.set_stroke_color("#0f172a");
    app.draw("text", (12.0, 12.0), (12.0, 12.0));
    app.draw("text", (12.0, 47.0), (12.0, 47.0));

    let frame_indices: Vec<usize> = app
        .elements
        .iter()
        .enumerate()
        .filter(|(_, el)| element_string(el, "type") == "frame")
        .map(|(index, _)| index)
        .collect();
    assert_eq!(frame_indices.len(), 2, "expected two landing-page frames");
    let first = &app.elements[frame_indices[0]];
    let second = &app.elements[frame_indices[1]];
    assert!(
        element_number(first, "y") < element_number(second, "y")
            && element_number(first, "width") == 110.0
            && element_number(second, "width") == 110.0,
        "frames were not drawn in the design canvas"
    );
    assert_eq!(app.layers.len(), 2, "expected two layers");
    let layer_ids: Vec<String> = app
        .elements
        .iter()
        .map(|el| element_string(el, "layer"))
        .collect();
    assert!(
        layer_ids.iter().any(|id| id == "layer_1") && layer_ids.iter().any(|id| id == "layer_2"),
        "blocks were not split across the two layers: {layer_ids:?}"
    );

    let blob = app.export_json("landing");
    assert_eq!(
        blob.mime, "application/json",
        "design file was not exported as structured JSON"
    );
    let design: Value = match serde_json::from_str(&blob.content) {
        Ok(value) => value,
        Err(error) => {
            assert!(false, "exported design did not parse: {error}");
            Value::Null
        }
    };
    let elements = match design.get("elements").and_then(Value::as_array) {
        Some(list) => list.clone(),
        None => {
            assert!(false, "exported design file lost elements");
            Vec::new()
        }
    };
    assert_eq!(elements.len(), 6, "exported design file lost elements");
    let exported_frames = elements
        .iter()
        .filter(|el| element_string(el, "type") == "frame")
        .count();
    assert_eq!(exported_frames, 2, "exported design file lost the frames");
    forbid_text(&blob.content, "QUJD", "design file is a structured document, not an image");

    let original = match serde_json::to_string(&Value::Array(elements.clone())) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "element serialization failed: {error}");
            String::new()
        }
    };
    app.set_canvas_elements(elements);
    let restored = match serde_json::to_string(&Value::Array(app.elements.clone())) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "restored serialization failed: {error}");
            String::new()
        }
    };
    assert_eq!(restored, original, "re-import did not restore the design");

    let restored_frames: Vec<&Value> = app
        .elements
        .iter()
        .filter(|el| element_string(el, "type") == "frame")
        .collect();
    assert_eq!(restored_frames.len(), 2, "re-import did not restore the frames");
    assert_eq!(
        element_number(restored_frames[0], "width"),
        110.0,
        "re-import did not restore the first frame size"
    );
    let restored_layers: Vec<String> = app
        .elements
        .iter()
        .map(|el| element_string(el, "layer"))
        .collect();
    assert!(
        restored_layers.iter().any(|id| id == "layer_2"),
        "re-import did not restore the layers"
    );
    assert_eq!(
        blob.download, "landing.json",
        "design file was not offered for download"
    );
    require_match(&blob.download, r"\.json$", "download keeps JSON extension");
}
