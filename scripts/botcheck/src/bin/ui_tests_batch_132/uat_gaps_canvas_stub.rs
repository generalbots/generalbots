use super::support::{find_index, read, require_text};
use std::collections::BTreeMap;

const CANVAS_STUB: &str = "botui/ui/suite/tests/webtest-uat-gaps/00_canvas_stub.js";

#[derive(Clone, Debug, PartialEq)]
struct FakeBlob {
    parts: Vec<String>,
    kind: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
struct RasterResult {
    width: u32,
    height: u32,
    data_url: String,
}

#[derive(Clone, Debug, Default)]
struct CanvasDocument {
    elements: BTreeMap<String, String>,
    links: Vec<String>,
    hidden_ids: Vec<String>,
}

impl CanvasDocument {
    fn install_hidden_ids() -> Self {
        Self::default()
    }

    fn get_element_by_id(&self, id: &str) -> Option<&String> {
        if self.hidden_ids.iter().any(|hidden| hidden == id) {
            return None;
        }
        self.elements.get(id)
    }

    fn create_element(&mut self, tag: &str) -> String {
        if tag.eq_ignore_ascii_case("a") {
            self.links.push("a".to_string());
        }
        tag.to_string()
    }
}

#[derive(Clone, Debug, PartialEq)]
enum CanvasEvent {
    SelectTool(String),
    MouseDown(i32, i32),
    MouseUp(i32, i32),
}

#[derive(Clone, Debug, Default)]
struct CanvasApp {
    events: Vec<CanvasEvent>,
}

impl CanvasApp {
    fn select_tool(&mut self, tool: &str) {
        self.events.push(CanvasEvent::SelectTool(tool.to_string()));
    }

    fn mouse_down(&mut self, x: i32, y: i32) {
        self.events.push(CanvasEvent::MouseDown(x, y));
    }

    fn mouse_up(&mut self, x: i32, y: i32) {
        self.events.push(CanvasEvent::MouseUp(x, y));
    }
}

fn draw(app: &mut CanvasApp, tool: &str, from: (i32, i32), to: (i32, i32)) {
    app.select_tool(tool);
    app.mouse_down(from.0, from.1);
    app.mouse_up(to.0, to.1);
}

fn rasterise(calls: &mut Vec<String>, svg: &str) -> RasterResult {
    calls.push(svg.to_string());
    RasterResult {
        width: 120,
        height: 80,
        data_url: "data:image/jpeg;base64,QUJD".to_string(),
    }
}

fn create_object_url(blobs: &mut Vec<FakeBlob>, blob: FakeBlob) -> String {
    blobs.push(blob);
    "blob:captured".to_string()
}

#[test]
fn uat_gaps_canvas_stub_declares_modules_and_factories() {
    let src = read(CANVAS_STUB);
    require_text(&src, r#"var env = require("./00_env");"#, "env dependency");
    for module in [
        "canvas/modules/01_canvas_state_events.js",
        "canvas/modules/02_canvas_render.js",
        "canvas/modules/03_canvas_tools.js",
        "canvas/modules/04_canvas_export_api.js",
    ] {
        require_text(&src, module, "canvas module loaded in order");
    }
    require_text(&src, "function makeCanvas(extra)", "canvas factory");
    require_text(&src, "function draw(ctx, tool, from, to)", "draw helper");
    require_text(&src, "makeCanvas: makeCanvas,", "makeCanvas exported");
    require_text(&src, "draw: draw,", "draw exported");
    require_text(&src, "module.exports = {", "module exports");
}

#[test]
fn uat_gaps_canvas_stub_fixture_dom_and_export_stubs() {
    let src = read(CANVAS_STUB);
    require_text(
        &src,
        "var doc = h.makeDocument({ readyState: \"complete\" });",
        "document created complete",
    );
    require_text(
        &src,
        "if (id === \"canvas-app-root\" || id === \"mini-map-canvas\") return null;",
        "optional canvas containers hidden",
    );
    require_text(
        &src,
        "if (String(tag).toLowerCase() === \"a\") links.push(el);",
        "anchor creation tracked",
    );
    require_text(&src, "var ctx = new Proxy({}, {", "canvas context proxy");
    require_text(&src, "function FakeBlob(parts, options) {", "fake Blob");
    require_text(&src, "this.type = options && options.type;", "blob type stored");
    require_text(
        &src,
        "createObjectURL: function (blob) { blobs.push(blob); return \"blob:captured\"; },",
        "object URL captures blob",
    );
    require_text(
        &src,
        "rasterise: function (svg, options) {",
        "artifact rasterise stub",
    );
    require_text(
        &src,
        "rasterCalls.push({ svg: svg, options: options });",
        "raster calls captured",
    );
    require_text(&src, "width: 120,", "raster width");
    require_text(&src, "height: 80,", "raster height");
    require_text(
        &src,
        "toDataURL: function () { return \"data:image/jpeg;base64,QUJD\"; },",
        "raster data URL",
    );
    require_text(
        &src,
        "if (extra) Object.keys(extra).forEach(function (key) { stubs[key] = extra[key]; });",
        "stub overrides applied",
    );
    let base_at = find_index(&src, "var sandbox = env.baseSandbox(doc, env.makeStore(), stubs);", "base sandbox");
    let app_at = find_index(&src, "sandbox._canvasApp = app;", "app exposure");
    let load_at = find_index(&src, "env.loadAll(sandbox, CANVAS_MODULES);", "module load");
    let assert_at = find_index(
        &src,
        "h.assert(!!app, \"canvas modules did not initialise _canvasApp\");",
        "canvas app assertion",
    );
    assert!(base_at < app_at && app_at < load_at && load_at < assert_at);
    require_text(
        &src,
        "var canvas = originalGet(\"main-canvas\");",
        "main canvas fetched from original document",
    );
    require_text(&src, "canvas.width = 120;", "canvas width set");
    require_text(&src, "canvas.height = 80;", "canvas height set");
    require_text(&src, "app.canvas = canvas;", "canvas attached to app");
    require_text(&src, "app.ctx = ctx;", "context attached to app");
    for field in ["app: app,", "doc: doc,", "sandbox: sandbox,", "blobs: blobs,", "links: links,", "rasterCalls: rasterCalls,"] {
        require_text(&src, field, "factory result field");
    }

    let mut doc = CanvasDocument::install_hidden_ids();
    doc.hidden_ids
        .push("canvas-app-root".to_string());
    doc.hidden_ids.push("mini-map-canvas".to_string());
    doc.elements
        .insert("main-canvas".to_string(), "CANVAS".to_string());
    assert!(doc.get_element_by_id("canvas-app-root").is_none());
    assert!(doc.get_element_by_id("mini-map-canvas").is_none());
    assert_eq!(
        doc.get_element_by_id("main-canvas").map(|value| value.as_str()),
        Some("CANVAS")
    );
    doc.create_element("a");
    doc.create_element("div");
    doc.create_element("A");
    assert_eq!(doc.links.len(), 2, "only anchor elements tracked");
    let mut blobs = Vec::new();
    let blob = FakeBlob {
        parts: vec!["{}".to_string()],
        kind: Some("application/json".to_string()),
    };
    let url = create_object_url(&mut blobs, blob.clone());
    assert_eq!(url, "blob:captured");
    assert_eq!(blobs, vec![blob]);
    let mut raster_calls = Vec::new();
    let result = rasterise(&mut raster_calls, "<svg/>");
    assert_eq!(raster_calls, vec!["<svg/>".to_string()]);
    assert_eq!((result.width, result.height), (120, 80));
    assert_eq!(result.data_url, "data:image/jpeg;base64,QUJD");
}

#[test]
fn uat_gaps_canvas_stub_draw_dispatches_tool_and_pointer_events() {
    let src = read(CANVAS_STUB);
    require_text(&src, "ctx.app.selectTool(tool);", "selectTool used");
    require_text(
        &src,
        "ctx.app.handleMouseDown({ button: 0, clientX: from[0], clientY: from[1] });",
        "mouse down uses button 0 and from coordinates",
    );
    require_text(
        &src,
        "ctx.app.handleMouseUp({ clientX: to[0], clientY: to[1] });",
        "mouse up uses to coordinates",
    );
    let mut app = CanvasApp::default();
    draw(&mut app, "frame", (5, 5), (115, 30));
    assert_eq!(
        app.events,
        vec![
            CanvasEvent::SelectTool("frame".to_string()),
            CanvasEvent::MouseDown(5, 5),
            CanvasEvent::MouseUp(115, 30),
        ]
    );
    let mut rectangle = CanvasApp::default();
    draw(&mut rectangle, "rectangle", (10, 10), (110, 25));
    assert_eq!(rectangle.events.len(), 3);
    assert_eq!(
        rectangle.events[0],
        CanvasEvent::SelectTool("rectangle".to_string())
    );
}
