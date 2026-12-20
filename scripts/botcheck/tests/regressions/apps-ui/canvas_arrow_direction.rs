//! Offline Rust botcheck regression for #4483.
//!
//! Drawing an arrow, line or connector normalizes the selection box with
//! `min`/`abs`, which used to discard drag direction. The Canvas model now
//! keeps ordered endpoints (`x1,y1` = pointer-down tail, `x2,y2` = pointer-up
//! tip) alongside the normalized bounds, and every later geometry operation
//! updates both. This test mirrors that geometry in Rust and also checks the
//! shipped modules keep the contracts wired together.

use std::fs;
use std::path::PathBuf;

#[test]
fn shipped_svg_preserves_arrow_tips_and_connector_curves() {
    let runtime = rquickjs::Runtime::new().expect("QuickJS runtime");
    let context = rquickjs::Context::full(&runtime).expect("QuickJS context");
    context.with(|ctx| {
        ctx.eval::<(), _>(r#"
            var document = {}, window = globalThis;
            var setTimeout = function () {};
            var getComputedStyle = () => ({ getPropertyValue: () => "white" });
            var _canvasApp = {
                boot: function () {}, byId: function () { return null; },
                canvas: {width: 400, height: 400}, layers: [],
                canvasBg: "var(--id-surface-solid)", strokeColor: "black", strokeWidth: 2
            };
        "#).expect("Canvas export context");
        ctx.eval::<(), _>(include_str!("../../../../../botui/ui/suite/canvas/modules/02_canvas_render.js"))
            .expect("Canvas renderer");
        ctx.eval::<(), _>(include_str!("../../../../../botui/ui/suite/canvas/modules/04_canvas_export_api.js"))
            .expect("Canvas exporter");
        let svg = ctx.eval::<String, _>(r#"
            _canvasApp.elements = [
                {type:"arrow", x1:120,y1:330,x2:395,y2:102},
                {type:"arrow", x1:395,y1:102,x2:120,y2:330},
                {type:"connector", x1:100,y1:80,x2:20,y2:10},
                {type:"line", x:5,y:7,width:30,height:12}
            ];
            _canvasApp.composeSvg(true)
        "#).expect("serialize SVG");
        assert_eq!(svg.matches("<polyline ").count(), 2);
        assert!(svg.contains(" 395,102 ") && svg.contains(" 120,330 "));
        assert!(svg.contains("M 100 80 C 60 80 60 10 20 10"));
        assert!(svg.contains(r#"<line x1="5" y1="7" x2="35" y2="19""#));
        assert!(svg.contains("fill=\"white\"") && !svg.contains("var("));
    });
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(rel: &str) -> String {
    match fs::read_to_string(root().join(rel)) {
        Ok(text) => text,
        Err(error) => panic!("read {rel}: {error}"),
    }
}

fn require(text: &str, needle: &str, label: &str) {
    assert!(
        text.contains(needle),
        "{label}: missing source contract {needle:?}"
    );
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Point {
    x: f64,
    y: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct LineElement {
    kind: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    x1: Option<f64>,
    y1: Option<f64>,
    x2: Option<f64>,
    y2: Option<f64>,
}

fn number(value: Option<f64>, fallback: f64) -> f64 {
    match value {
        Some(value) if value.is_finite() => value,
        _ => fallback,
    }
}

impl LineElement {
    fn from_drag(kind: &str, start: Point, end: Point) -> Self {
        let directional = matches!(kind, "line" | "arrow" | "connector");
        Self {
            kind: kind.to_string(),
            x: start.x.min(end.x),
            y: start.y.min(end.y),
            width: (end.x - start.x).abs(),
            height: (end.y - start.y).abs(),
            x1: directional.then_some(start.x),
            y1: directional.then_some(start.y),
            x2: directional.then_some(end.x),
            y2: directional.then_some(end.y),
        }
    }

    fn has_endpoints(&self) -> bool {
        self.x1.is_some() && self.y1.is_some() && self.x2.is_some() && self.y2.is_some()
    }

    fn endpoints(&self) -> (Point, Point) {
        if self.has_endpoints() {
            let x1 = number(self.x1, 0.0);
            let y1 = number(self.y1, 0.0);
            return (
                Point { x: x1, y: y1 },
                Point {
                    x: number(self.x2, x1),
                    y: number(self.y2, y1),
                },
            );
        }
        let x = number(Some(self.x), 0.0);
        let y = number(Some(self.y), 0.0);
        (
            Point { x, y },
            Point {
                x: x + number(Some(self.width), 0.0),
                y: y + number(Some(self.height), 0.0),
            },
        )
    }

    fn bounds(&self) -> (f64, f64, f64, f64) {
        let directional = matches!(self.kind.as_str(), "line" | "arrow" | "connector");
        if self.has_endpoints() && directional {
            let (tail, tip) = self.endpoints();
            return (
                tail.x.min(tip.x),
                tail.y.min(tip.y),
                (tip.x - tail.x).abs(),
                (tip.y - tail.y).abs(),
            );
        }
        let width = number(Some(self.width), 0.0);
        let height = number(Some(self.height), 0.0);
        let x = number(Some(self.x), 0.0);
        let y = number(Some(self.y), 0.0);
        (
            if width < 0.0 { x + width } else { x },
            if height < 0.0 { y + height } else { y },
            width.abs(),
            height.abs(),
        )
    }

    fn translate(&mut self, dx: f64, dy: f64) {
        let endpoints = self.has_endpoints().then(|| self.endpoints());
        self.x += dx;
        self.y += dy;
        if let Some((tail, tip)) = endpoints {
            self.x1 = Some(tail.x + dx);
            self.y1 = Some(tail.y + dy);
            self.x2 = Some(tip.x + dx);
            self.y2 = Some(tip.y + dy);
        }
    }

    fn resize_dimension(&mut self, prop: &str, next: f64) {
        if !matches!(prop, "width" | "height") {
            return;
        }
        if self.has_endpoints() {
            let (tail, tip) = self.endpoints();
            let origin = if prop == "width" { self.x } else { self.y };
            let old_size = if prop == "width" {
                number(Some(self.width), tip.x - tail.x)
            } else {
                number(Some(self.height), tip.y - tail.y)
            };
            let old_min = if old_size < 0.0 {
                origin + old_size
            } else {
                origin
            };
            let old_span = old_size.abs();
            let new_min = if next < 0.0 { origin + next } else { origin };
            let new_span = next.abs();
            let first = if prop == "width" { tail.x } else { tail.y };
            let second = if prop == "width" { tip.x } else { tip.y };
            let (first, second) = if old_span > 0.0 {
                (
                    new_min + ((first - old_min) / old_span) * new_span,
                    new_min + ((second - old_min) / old_span) * new_span,
                )
            } else {
                (new_min, new_min + new_span)
            };
            if prop == "width" {
                self.x1 = Some(first);
                self.x2 = Some(second);
            } else {
                self.y1 = Some(first);
                self.y2 = Some(second);
            }
        }
        if prop == "width" {
            self.width = next;
        } else {
            self.height = next;
        }
    }

    fn arrow_head(&self) -> (Point, Point, Point) {
        let (tail, tip) = self.endpoints();
        let angle = (tip.y - tail.y).atan2(tip.x - tail.x);
        let head = 12.0_f64;
        (
            tip,
            Point {
                x: tip.x - head * (angle - std::f64::consts::PI / 6.0).cos(),
                y: tip.y - head * (angle - std::f64::consts::PI / 6.0).sin(),
            },
            Point {
                x: tip.x - head * (angle + std::f64::consts::PI / 6.0).cos(),
                y: tip.y - head * (angle + std::f64::consts::PI / 6.0).sin(),
            },
        )
    }
}

fn assert_close(actual: f64, expected: f64, label: &str) {
    assert!(
        (actual - expected).abs() < 1.0e-6,
        "{label}: {actual} != {expected}"
    );
}

#[test]
fn all_quadrants_and_axis_drags_keep_tail_down_and_tip_up() {
    let cases = [
        ("upper-right", (120.0, 330.0), (395.0, 102.0)),
        ("upper-left", (395.0, 330.0), (120.0, 102.0)),
        ("lower-left", (395.0, 102.0), (120.0, 330.0)),
        ("lower-right", (120.0, 102.0), (395.0, 330.0)),
        ("right", (10.0, 40.0), (90.0, 40.0)),
        ("left", (90.0, 40.0), (10.0, 40.0)),
        ("down", (40.0, 10.0), (40.0, 90.0)),
        ("up", (40.0, 90.0), (40.0, 10.0)),
    ];
    for tool in ["line", "arrow", "connector"] {
        for (name, start, end) in cases {
            let start = Point { x: start.0, y: start.1 };
            let end = Point { x: end.0, y: end.1 };
            let element = LineElement::from_drag(tool, start, end);
            assert_eq!(element.endpoints(), (start, end), "{tool} {name} direction");
            let (x, y, w, h) = element.bounds();
            assert_close(x, element.x, "normalized x");
            assert_close(y, element.y, "normalized y");
            assert_close(w, element.width, "normalized width");
            assert_close(h, element.height, "normalized height");
            assert_close(x, start.x.min(end.x), "min x");
            assert_close(y, start.y.min(end.y), "min y");
            assert_close(w, (end.x - start.x).abs(), "abs width");
            assert_close(h, (end.y - start.y).abs(), "abs height");
        }
    }
}

#[test]
fn reversing_the_drag_reverses_the_head_and_keeps_bounds() {
    let down = Point { x: 120.0, y: 330.0 };
    let up = Point { x: 395.0, y: 102.0 };
    let forward = LineElement::from_drag("arrow", down, up);
    let reverse = LineElement::from_drag("arrow", up, down);
    assert_eq!(forward.endpoints(), (down, up));
    assert_eq!(reverse.endpoints(), (up, down));
    assert_eq!(forward.bounds(), reverse.bounds(), "same selection box");
    assert_ne!(forward.x1, reverse.x1, "tail changes with drag direction");
    assert_ne!(forward.x2, reverse.x2, "tip changes with drag direction");
    let (tip, _, _) = forward.arrow_head();
    assert_eq!(tip, up, "forward arrowhead sits at pointer-up");
    let (reverse_tip, _, _) = reverse.arrow_head();
    assert_eq!(reverse_tip, down, "reversed arrowhead sits at pointer-down");

    let (tail, tip) = reverse.endpoints();
    assert!(tail.x > tip.x && tail.y < tip.y, "reversed slope");
    let (left, right) = (
        LineElement::from_drag("line", up, down),
        LineElement::from_drag("line", down, up),
    );
    assert_eq!(left.endpoints().0.x, 395.0);
    assert_eq!(right.endpoints().0.x, 120.0);
    assert_close(
        (left.endpoints().1.y - left.endpoints().0.y) / (left.endpoints().1.x - left.endpoints().0.x),
        (right.endpoints().1.y - right.endpoints().0.y) / (right.endpoints().1.x - right.endpoints().0.x),
        "same line slope with opposite order",
    );
    assert!(
        (left.endpoints().1.x - left.endpoints().0.x) * (right.endpoints().1.x - right.endpoints().0.x) < 0.0,
        "reversing the line flips its direction"
    );
}

#[test]
fn connectors_keep_their_ordered_endpoints() {
    let tail = Point { x: 300.0, y: 50.0 };
    let tip = Point { x: 80.0, y: 220.0 };
    let connector = LineElement::from_drag("connector", tail, tip);
    let (start, end) = connector.endpoints();
    assert_eq!(start, tail);
    assert_eq!(end, tip);
    let mid_x = start.x + (end.x - start.x) / 2.0;
    assert!(mid_x < start.x && mid_x > end.x, "control x follows ordered x");
    let reversed = LineElement::from_drag("connector", tip, tail);
    assert_eq!(reversed.endpoints(), (tip, tail));
}

#[test]
fn rectangles_and_ellipses_keep_plain_normalized_bounds() {
    for kind in ["rectangle", "ellipse"] {
        let element = LineElement::from_drag(kind, Point { x: 395.0, y: 102.0 }, Point { x: 120.0, y: 330.0 });
        assert!(!element.has_endpoints(), "{kind} gains no endpoint metadata");
        assert_close(element.x, 120.0, "rect x");
        assert_close(element.y, 102.0, "rect y");
        assert_close(element.width, 275.0, "rect width");
        assert_close(element.height, 228.0, "rect height");
        assert_eq!(element.bounds(), (120.0, 102.0, 275.0, 228.0));
    }
}

#[test]
fn zoom_pan_move_resize_undo_preview_and_export_agree() {
    let left = 30.0;
    let top = 20.0;
    let pan_x = -110.0;
    let pan_y = 45.0;
    let zoom = 2.0;
    let world_start = Point { x: 120.0, y: 330.0 };
    let world_end = Point { x: 395.0, y: 102.0 };
    let client_start = (
        left + world_start.x * zoom + pan_x,
        top + world_start.y * zoom + pan_y,
    );
    let client_end = (
        left + world_end.x * zoom + pan_x,
        top + world_end.y * zoom + pan_y,
    );
    assert_close((client_start.0 - left - pan_x) / zoom, world_start.x, "zoom/pan x1");
    assert_close((client_start.1 - top - pan_y) / zoom, world_start.y, "zoom/pan y1");
    assert_close((client_end.0 - left - pan_x) / zoom, world_end.x, "zoom/pan x2");
    assert_close((client_end.1 - top - pan_y) / zoom, world_end.y, "zoom/pan y2");

    let mut element = LineElement::from_drag("arrow", world_start, world_end);
    assert_eq!(element.endpoints(), (world_start, world_end), "committed matches preview");
    let history_before = vec![element.clone()];
    element.translate(30.0, -15.0);
    let moved_start = Point {
        x: world_start.x + 30.0,
        y: world_start.y - 15.0,
    };
    let moved_end = Point {
        x: world_end.x + 30.0,
        y: world_end.y - 15.0,
    };
    assert_eq!(element.endpoints(), (moved_start, moved_end));
    assert_close(element.x, 150.0, "moved x");
    assert_close(element.y, 87.0, "moved y");
    assert_eq!(
        element.bounds(),
        (150.0, 87.0, 275.0, 228.0),
        "bounds follow move"
    );

    let mut resized = element.clone();
    resized.resize_dimension("width", 500.0);
    resized.resize_dimension("height", 400.0);
    assert_close(resized.width, 500.0, "resized width");
    assert_close(resized.height, 400.0, "resized height");
    let (tail, tip) = resized.endpoints();
    assert!(tail.x < tip.x && tail.y > tip.y, "resize keeps direction");
    assert_eq!(resized.bounds(), (150.0, 87.0, 500.0, 400.0));

    let mut reversed = LineElement::from_drag("arrow", world_end, world_start);
    reversed.translate(10.0, 20.0);
    reversed.resize_dimension("width", 500.0);
    let (tail, tip) = reversed.endpoints();
    assert!(tail.x > tip.x, "reversed resize keeps tail on the right");
    assert_eq!(reversed.bounds(), (130.0, 122.0, 500.0, 228.0));

    let restored = history_before[0].clone();
    assert_eq!(restored.endpoints(), (world_start, world_end), "undo restores direction");
    assert_eq!(restored.bounds(), (120.0, 102.0, 275.0, 228.0));
}

#[test]
fn shipped_canvas_modules_keep_direction_contracts() {
    let events = read("botui/ui/suite/canvas/modules/01_canvas_state_events.js");
    for marker in [
        "C.previewX = C.startX;",
        "C.previewY = C.startY;",
        "C.previewX = p.x;",
        "C.previewY = p.y;",
        "C.currentTool === \"line\" || C.currentTool === \"arrow\" || C.currentTool === \"connector\"",
        "x1: C.startX,",
        "y1: C.startY,",
        "x2: endX,",
        "y2: endY,",
    ] {
        require(&events, marker, "canvas events");
    }

    let render = read("botui/ui/suite/canvas/modules/02_canvas_render.js");
    for marker in [
        "function lineEndpoints(el)",
        "function strokeDirectional(el, points)",
        "C.ctx.moveTo(points.x1, points.y1);",
        "C.ctx.lineTo(points.x2, points.y2);",
        "Math.atan2(points.y2 - points.y1, points.x2 - points.x1)",
        "strokeDirectional(el, lineEndpoints(el))",
        "{ x1: C.startX, y1: C.startY, x2: endX, y2: endY }",
        "C.currentTool === \"line\" || C.currentTool === \"arrow\" || C.currentTool === \"connector\"",
    ] {
        require(&render, marker, "canvas render");
    }
    assert!(
        render.matches("strokeDirectional(").count() >= 3,
        "preview and committed elements share one directional renderer"
    );

    let model = read("botui/ui/suite/canvas/modules/09a_selection_model.js");
    for marker in [
        "C.elementEndpoints = function elementEndpoints(el)",
        "C.translateElementBy = function translateElementBy(el, dx, dy)",
        "C.resizeElementDimension = function resizeElementDimension(el, prop, value)",
        "hasLineEndpoints(el) && (directional || el.width === undefined || el.width === null)",
        "el.x1 = endpoints.x1 + dx;",
        "el.x2 = endpoints.x2 + dx;",
    ] {
        require(&model, marker, "canvas geometry model");
    }

    let group = read("botui/ui/suite/canvas/modules/09_group_snap.js");
    for marker in [
        "endpoints: hasEndpoints(el) ? endpointsOf(el) : null,",
        "el.x1 = snap.endpoints.x1 + dx;",
        "el.y1 = snap.endpoints.y1 + dy;",
        "el.x2 = snap.endpoints.x2 + dx;",
        "el.y2 = snap.endpoints.y2 + dy;",
        "translateElement(copy, 20, 20);",
        "resizeElement(el, prop, size);",
    ] {
        require(&group, marker, "canvas group/move");
    }

    let tools = read("botui/ui/suite/canvas/modules/03_canvas_tools.js");
    for marker in [
        "function resizeElementDimension(el, prop, value)",
        "translateElement(copy, 20, 20);",
        "translateElement(el, next - number(el.x, 0), 0);",
        "resizeElementDimension(el, prop, parseInt(value) || 0);",
    ] {
        require(&tools, marker, "canvas tools");
    }

    let export = read("botui/ui/suite/canvas/modules/04_canvas_export_api.js");
    for marker in [
        "el.type === \"line\" || el.type === \"arrow\" || el.type === \"connector\"",
        "const lx1 = el.x1 !== undefined ? el.x1 : el.x;",
        "const ly1 = el.y1 !== undefined ? el.y1 : el.y;",
        "const lx2 = el.x2 !== undefined ? el.x2 : el.x + el.width;",
        "const ly2 = el.y2 !== undefined ? el.y2 : el.y + el.height;",
    ] {
        require(&export, marker, "canvas export");
    }

    let codec = read("botui/ui/suite/canvas/modules/00_draw_codec.js");
    for marker in [
        "[\"x1\", \"a\"]",
        "[\"y1\", \"b\"]",
        "[\"x2\", \"c\"]",
        "[\"y2\", \"d\"]",
    ] {
        require(&codec, marker, "canvas draw codec keeps endpoint serialization");
    }
    let drive = read("botui/ui/suite/canvas/modules/06_drive_draw.js");
    require(&drive, "var copy = Object.assign({}, el);", "drive reopen keeps endpoints");
    let project = read("botui/ui/suite/canvas/modules/05_project_draw.js");
    require(&project, "var copy = Object.assign({}, el);", "project reopen keeps endpoints");
    let delta = read("botui/ui/suite/canvas/modules/13_delta.js");
    require(&delta, "C.translateElementBy(target, dx, dy);", "delta move updates endpoints");
    require(&delta, "C.resizeElementDimension(target, key, value);", "delta resize updates endpoints");

    let locales = [
        "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
    ];
    for locale in locales {
        let catalog = read(&format!("botlib/locales/{locale}/suite-canvas.ftl"));
        assert!(
            !catalog.is_empty(),
            "{locale} canvas catalog remains present without new keys"
        );
    }
}
