//! Port of `botui/ui/suite/tests/issue_4190_slides_canvas_scene_offline.js`.
use super::support::{find_index, require_text, suite};
use serde_json::{json, Map, Value};
const STATE_JS: &str = "slides/modules/01_state.js";
const HANDLES_JS: &str = "slides/modules/02_handles.js";
const CANVAS_JS: &str = "slides/modules/03_canvas.js";
const ZOOM_JS: &str = "slides/modules/04e_zoom.js";
const TOOLBAR_JS: &str = "slides/modules/08_toolbar.js";
#[derive(Clone, Debug, PartialEq)]
struct Element {
    id: &'static str,
    class_name: &'static str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    rotation: f64,
}
impl Element {
    fn editable() -> Self {
        Self {
            id: "el_1",
            class_name: "sl-element",
            x: 72.0,
            y: 115.0,
            width: 180.0,
            height: 40.0,
            rotation: 15.0,
        }
    }
    fn thumbnail() -> Self {
        Self {
            id: "el_1",
            class_name: "sl-element",
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            rotation: 0.0,
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
struct Changed {
    x: bool,
    y: bool,
    width: bool,
    height: bool,
    rotation: bool,
}
#[derive(Clone, Debug, PartialEq)]
struct HandlesGeometry {
    parent: &'static str,
    left: String,
    top: String,
    width: String,
    height: String,
    transform: String,
}
#[derive(Clone, Debug)]
struct ZoomModel {
    mode: String,
    zoom: f64,
    page_width: f64,
    page_height: f64,
    style_width: String,
    style_height: String,
    style_zoom: String,
    style_transform: String,
    style_transform_origin: String,
}
fn parse_px(value: Option<f64>) -> f64 {
    match value {
        Some(number) if number.is_finite() => number,
        _ => 0.0,
    }
}
fn element_by_id<'a>(
    active_canvas_elements: &'a [Element],
    id: &str,
) -> Option<&'a Element> {
    if id.is_empty() {
        return None;
    }
    active_canvas_elements.iter().find(|element| {
        let preview = format!(" {} ", element.class_name).contains(" sl-preview-element ");
        !preview && element.id == id
    })
}
fn doc_query_by_data_id<'a>(document_thumbnail: &'a Element, id: &str) -> Option<&'a Element> {
    if document_thumbnail.id == id {
        Some(document_thumbnail)
    } else {
        None
    }
}
fn persist_payload(
    element: &Element,
    changed: Changed,
    text: Option<&str>,
) -> Option<Value> {
    let mut has_change = text.is_some();
    let mut payload = Map::new();
    payload.insert(
        "presentation_id".to_string(),
        Value::String("deck-1".to_string()),
    );
    payload.insert("slide_id".to_string(), Value::String("0".to_string()));
    payload.insert(
        "element_id".to_string(),
        Value::String(element.id.to_string()),
    );
    if changed.x {
        payload.insert("x".to_string(), json!(element.x));
        has_change = true;
    }
    if changed.y {
        payload.insert("y".to_string(), json!(element.y));
        has_change = true;
    }
    if changed.width {
        payload.insert("width".to_string(), json!(element.width));
        has_change = true;
    }
    if changed.height {
        payload.insert("height".to_string(), json!(element.height));
        has_change = true;
    }
    if changed.rotation {
        payload.insert("rotation".to_string(), json!(element.rotation));
        has_change = true;
    }
    if let Some(value) = text {
        payload.insert("text".to_string(), Value::String(value.to_string()));
    }
    if !has_change {
        return None;
    }
    Some(Value::Object(payload))
}
fn sync_handles(element: &Element, overlay_parent: &'static str) -> HandlesGeometry {
    let x = parse_px(Some(element.x));
    let y = parse_px(Some(element.y));
    let width = if element.width.is_finite() {
        element.width
    } else {
        0.0
    };
    let height = if element.height.is_finite() {
        element.height
    } else {
        0.0
    };
    HandlesGeometry {
        parent: overlay_parent,
        left: format!("{x}px"),
        top: format!("{y}px"),
        width: format!("{width}px"),
        height: format!("{height}px"),
        transform: format!("rotate({}deg)", element.rotation),
    }
}
fn format_js_number(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        let text = format!("{value}");
        if text.ends_with('0') {
            text.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            text
        }
    }
}
fn clamp_zoom(value: f64, min: f64, max: f64) -> f64 {
    if !value.is_finite() {
        return 1.0;
    }
    value.max(min).min(max)
}
fn fit_scale(page_width: f64, page_height: f64, client_width: f64, client_height: f64) -> f64 {
    let pad = 48.0;
    let space_width = (client_width - pad).max(120.0);
    let space_height = (client_height - pad).max(90.0);
    (space_width / page_width)
        .min(space_height / page_height)
        .min(4.0)
        .max(0.1)
}
impl ZoomModel {
    fn new() -> Self {
        Self {
            mode: "fit".to_string(),
            zoom: 1.0,
            page_width: 720.0,
            page_height: 540.0,
            style_width: String::new(),
            style_height: String::new(),
            style_zoom: String::new(),
            style_transform: String::new(),
            style_transform_origin: String::new(),
        }
    }
    fn apply(&mut self, client_width: f64, client_height: f64) -> f64 {
        let scale = if self.mode == "fit" {
            fit_scale(self.page_width, self.page_height, client_width, client_height)
        } else {
            self.zoom
        };
        let scale = clamp_zoom(scale, 0.1, 4.0);
        if self.mode != "fit" {
            self.zoom = scale;
        }
        self.style_width = format!("{}px", format_js_number(self.page_width));
        self.style_height = format!("{}px", format_js_number(self.page_height));
        self.style_transform = "none".to_string();
        self.style_transform_origin = "top left".to_string();
        self.style_zoom = format_js_number(scale);
        scale
    }
    fn fit(&mut self, client_width: f64, client_height: f64) -> f64 {
        self.mode = "fit".to_string();
        self.apply(client_width, client_height)
    }
    fn set_zoom(&mut self, value: f64, client_width: f64, client_height: f64) -> f64 {
        self.mode = "manual".to_string();
        self.zoom = clamp_zoom(value, 0.1, 4.0);
        self.apply(client_width, client_height)
    }
    fn zoom_by(&mut self, factor: f64, client_width: f64, client_height: f64) -> f64 {
        let current = if self.mode == "fit" {
            fit_scale(self.page_width, self.page_height, client_width, client_height)
        } else {
            self.zoom
        };
        self.set_zoom(current * factor, client_width, client_height)
    }
}
#[test]
fn canvas_sources_target_focused_canvas_and_partial_handles_writes() {
    let state = suite(STATE_JS);
    let handles = suite(HANDLES_JS);
    let canvas = suite(CANVAS_JS);
    let zoom = suite(ZOOM_JS);
    let toolbar = suite(TOOLBAR_JS);
    require_text(
        &state,
        "document.querySelector(\".window-element-glass.window-focused, .window-element.window-focused\")",
        "active scope looks for the focused window",
    );
    require_text(&state, "activeScope: function ()", "target resolver scope");
    require_text(&state, "activeCanvas: function ()", "active canvas resolver");
    require_text(&state, "elementById: function (id)", "element resolver");
    require_text(&state, "sl-preview-element", "preview clones are skipped");
    require_text(
        &state,
        "var list = canvas.querySelectorAll(\".sl-element\");",
        "resolver scans the active canvas only",
    );
    require_text(&handles, "SlideCanvas.selectionCanvas = function (el)", "selection layer canvas");
    require_text(&handles, "container.className = \"sl-handles-container\";", "overlay class");
    require_text(&handles, "canvas.appendChild(container);", "overlay mounts on canvas");
    require_text(
        &handles,
        "container.style.transform = \"rotate(\" + rotation + \"deg)\";",
        "overlay tracks rotation",
    );
    require_text(&handles, "self.makeResizeHandler(hd, el);", "resize handles wired");
    require_text(
        &canvas,
        "if (nextLeft !== start.left) changed.x = true;",
        "drag records horizontal change only",
    );
    require_text(
        &canvas,
        "if (nextTop !== start.top) changed.y = true;",
        "drag records vertical change only",
    );
    require_text(&canvas, "if (all || changed.x)", "x serialized only when changed");
    require_text(&canvas, "if (all || changed.y)", "y serialized only when changed");
    require_text(&canvas, "if (all || changed.width)", "width serialized only when changed");
    require_text(&canvas, "if (all || changed.height)", "height serialized only when changed");
    require_text(&canvas, "if (!hasChange) return Promise.resolve();", "empty writes skipped");
    let changed_at = find_index(&canvas, "var changed = {};", "drag change set");
    let x_at = find_index(&canvas, "changed.x = true;", "horizontal change flag");
    let y_at = find_index(&canvas, "changed.y = true;", "vertical change flag");
    let persist_at = find_index(&canvas, "self.persistElement(el, null, changed, {", "commit");
    assert!(changed_at < x_at && x_at < y_at && y_at < persist_at);
    require_text(&zoom, "var pad = 48;", "fit keeps the canvas margin");
    require_text(
        &zoom,
        "Math.max(0.1, Math.min(space.width / page.width, space.height / page.height, 4))",
        "fit uses both viewport axes and clamped range",
    );
    require_text(&zoom, "canvas.style.transform = \"none\";", "zoom never overwrites transforms");
    require_text(&zoom, "window.GBSlidesZoom = {", "zoom module is exposed");
    require_text(
        &toolbar,
        "x-gb-pptx-fidelity",
        "export reads fidelity headers",
    );
    require_text(
        &toolbar,
        "before the browser starts the download",
        "fidelity is inspected before downloading",
    );
    require_text(&toolbar, "confirmDegradedDownload", "degraded downloads are confirmed");
    require_text(&toolbar, "exportFilename", "download uses the deck filename");
}
#[test]
fn canvas_target_resolution_prefers_focused_canvas_over_thumbnail() {
    let thumb = Element::thumbnail();
    let editable = Element::editable();
    let preview = Element {
        id: "el_1",
        class_name: "sl-element sl-preview-element",
        x: 999.0,
        ..editable.clone()
    };
    let canvas_elements = vec![preview, editable.clone()];
    let resolved = element_by_id(&canvas_elements, "el_1");
    assert_eq!(resolved.map(|el| el.x), Some(editable.x));
    assert_eq!(
        resolved.map(|el| el.class_name),
        Some("sl-element"),
        "focused canvas copy is editable, not a preview"
    );
    assert_eq!(
        doc_query_by_data_id(&thumb, "el_1").map(|el| el.x),
        Some(0.0),
        "precondition: document-wide lookup still finds the thumbnail first"
    );
    assert_eq!(element_by_id(&canvas_elements, ""), None);
}
#[test]
fn canvas_partial_move_writes_only_x_and_never_rounded_geometry() {
    let editable = Element::editable();
    let payload = persist_payload(
        &editable,
        Changed {
            x: true,
            ..Changed::default()
        },
        None,
    );
    let Some(body) = payload else {
        assert!(false, "horizontal drag must produce one write");
        return;
    };
    assert_eq!(body.get("x").and_then(Value::as_f64), Some(72.0));
    assert!(body.get("y").is_none(), "horizontal move must not send y");
    assert!(body.get("width").is_none(), "unchanged width not serialized");
    assert!(body.get("height").is_none(), "unchanged height not serialized");
    assert!(body.get("rotation").is_none(), "unchanged rotation not serialized");
    let both = persist_payload(
        &editable,
        Changed {
            x: true,
            y: true,
            ..Changed::default()
        },
        None,
    );
    let Some(body) = both else {
        assert!(false, "diagonal move must produce one write");
        return;
    };
    assert_eq!(body.get("x").and_then(Value::as_f64), Some(72.0));
    assert_eq!(body.get("y").and_then(Value::as_f64), Some(115.0));
    assert!(body.get("width").is_none());
}
#[test]
fn canvas_handles_mount_on_canvas_layer_with_stored_rectangle() {
    let editable = Element::editable();
    let geometry = sync_handles(&editable, "slide-canvas");
    assert_eq!(geometry.parent, "slide-canvas");
    assert_eq!(geometry.left, "72px");
    assert_eq!(geometry.width, "180px");
    assert_eq!(geometry.transform, "rotate(15deg)");
    assert_eq!(geometry.top, "115px");
    assert_eq!(geometry.height, "40px");
}
#[test]
fn canvas_fit_uses_authored_page_size_and_both_axes() {
    let mut zoom = ZoomModel::new();
    let scale = zoom.fit(408.0, 588.0);
    assert!(
        (scale - 0.5).abs() < 0.001,
        "Fit chooses min(width, height) ratio, got {scale}"
    );
    assert_eq!(zoom.style_width, "720px");
    assert_eq!(zoom.style_height, "540px");
    assert_eq!(zoom.style_zoom, "0.5");
    zoom.set_zoom(1.0, 408.0, 588.0);
    assert_eq!(zoom.style_zoom, "1");
    zoom.zoom_by(1.1, 408.0, 588.0);
    let displayed: f64 = match zoom.style_zoom.parse() {
        Ok(value) => value,
        Err(_) => 0.0,
    };
    assert!(
        (displayed - 1.1).abs() < 0.0001,
        "+ zooms from the displayed scale, got {displayed}"
    );
    assert_eq!(zoom.style_transform, "none");
    assert_eq!(zoom.style_transform_origin, "top left");
    let width_limited = fit_scale(720.0, 540.0, 408.0, 1000.0);
    let height_limited = fit_scale(720.0, 540.0, 2000.0, 300.0);
    assert!((width_limited - 0.5).abs() < 0.001);
    assert!((height_limited - 252.0 / 540.0).abs() < 0.001);
    assert!(
        height_limited < width_limited,
        "both viewport axes contribute to Fit"
    );
    assert!(height_limited >= 0.1 && width_limited <= 4.0);
}
