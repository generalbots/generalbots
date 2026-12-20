//! Offline Canvas regression for issue #4484 (Fit to Screen).
//!
//! Executes the shipped Canvas state, render and tool modules inside QuickJS
//! with a minimal DOM/canvas harness. No browser, Node or external script runs.

use rquickjs::{Context, Runtime};

const STATE_JS: &str = include_str!("../../../../../botui/ui/suite/canvas/modules/01_canvas_state_events.js");
const RENDER_JS: &str = include_str!("../../../../../botui/ui/suite/canvas/modules/02_canvas_render.js");
const TOOLS_JS: &str = include_str!("../../../../../botui/ui/suite/canvas/modules/03_canvas_tools.js");

const SETUP_JS: &str = r##"
globalThis.window = globalThis;
globalThis.setTimeout = function () { return 0; };

function assert(condition, message) {
    if (!condition) throw new Error("assertion failed: " + message);
}

function near(a, b, tolerance) {
    return Math.abs(a - b) <= tolerance;
}

var ctx = {};
[
    "clearRect", "fillRect", "save", "restore", "translate", "scale",
    "beginPath", "moveTo", "lineTo", "bezierCurveTo", "stroke", "fill",
    "strokeRect", "ellipse", "fillText", "drawImage", "setLineDash",
    "rotate", "arc"
].forEach(function (name) { ctx[name] = function () {}; });
ctx.canvas = null;

var mainCanvas = {
    width: 800,
    height: 600,
    style: {},
    getContext: function () { return ctx; },
    addEventListener: function () {},
    getBoundingClientRect: function () {
        return { left: 0, top: 0, width: this.width, height: this.height };
    }
};
var container = { clientWidth: 800, clientHeight: 600, style: {} };
var propertiesPanel = {
    collapsed: false,
    classList: {
        toggle: function (name) {
            if (name === "collapsed") propertiesPanel.collapsed = !propertiesPanel.collapsed;
        }
    }
};
var elementsById = {
    "main-canvas": mainCanvas,
    "canvas-container": container,
    "zoom-level": { textContent: "" },
    "properties-panel": propertiesPanel,
    "layers-list": null,
    "mini-map-canvas": null
};
globalThis.document = {
    addEventListener: function () {},
    removeEventListener: function () {},
    getElementById: function (id) {
        return Object.prototype.hasOwnProperty.call(elementsById, id) ? elementsById[id] : null;
    },
    querySelectorAll: function () { return []; },
    querySelector: function () { return null; },
    createElement: function () { return { style: {}, classList: { add: function () {}, remove: function () {} } }; }
};
globalThis.document.activeElement = null;
"##;

const SCENARIO_JS: &str = r##"
var C = window._canvasApp;
C.canvas = mainCanvas;
C.ctx = ctx;

function resetViewport(width, height) {
    container.clientWidth = width;
    container.clientHeight = height;
    mainCanvas.width = width;
    mainCanvas.height = height;
}

function elementCorners(el) {
    var cx = el.x + el.width / 2;
    var cy = el.y + el.height / 2;
    var radians = ((el.rotation || 0) * Math.PI) / 180;
    var cos = Math.cos(radians);
    var sin = Math.sin(radians);
    return [
        [el.x, el.y],
        [el.x + el.width, el.y],
        [el.x + el.width, el.y + el.height],
        [el.x, el.y + el.height]
    ].map(function (point) {
        var dx = point[0] - cx;
        var dy = point[1] - cy;
        var rx = cx + dx * cos - dy * sin;
        var ry = cy + dx * sin + dy * cos;
        return [rx * C.zoom + C.panX, ry * C.zoom + C.panY];
    });
}

function assertInside(el, label) {
    var corners = elementCorners(el);
    corners.forEach(function (point, index) {
        assert(point[0] >= 0 && point[0] <= C.canvas.width,
            label + " corner " + index + " x=" + point[0] + " outside 0.." + C.canvas.width);
        assert(point[1] >= 0 && point[1] <= C.canvas.height,
            label + " corner " + index + " y=" + point[1] + " outside 0.." + C.canvas.height);
    });
}

function assertCentered(el, label) {
    var cx = el.x + el.width / 2;
    var cy = el.y + el.height / 2;
    var screenX = cx * C.zoom + C.panX;
    var screenY = cy * C.zoom + C.panY;
    assert(near(screenX, C.canvas.width / 2, 0.01),
        label + " not centered horizontally: " + screenX);
    assert(near(screenY, C.canvas.height / 2, 0.01),
        label + " not centered vertically: " + screenY);
}

// Issue reproduction: distant rectangle, Reset leaves it offscreen, Fit finds it.
resetViewport(800, 600);
C.layers = [{ id: "layer_1", name: "Layer 1", hidden: false, locked: false }];
C.elements = [{
    id: 1, type: "rectangle", x: 2000, y: 1400, width: 370, height: 270,
    rotation: 0, stroke: "#000000", fill: "#ffffff", strokeWidth: 2, layer: "layer_1"
}];
var historyBefore = JSON.stringify(C.history);
var elementsBefore = JSON.stringify(C.elements);
C.resetZoom();
assert(C.zoom === 1 && C.panX === 0 && C.panY === 0, "Reset keeps zoom 1 and origin pan");
assert(!elementCorners(C.elements[0]).every(function (p) {
    return p[0] >= 0 && p[0] <= 800 && p[1] >= 0 && p[1] <= 600;
}), "distant rectangle starts offscreen");
C.fitToScreen();
assert(C.zoom >= 0.1 && C.zoom <= 5, "fit zoom within supported limits: " + C.zoom);
assert(C.zoom > 1.5 && C.zoom < 2.2, "fit scales to viewport: " + C.zoom);
assertInside(C.elements[0], "distant rectangle");
assertCentered(C.elements[0], "distant rectangle");
var fittedZoom = C.zoom;
var fittedPanX = C.panX;
var fittedPanY = C.panY;
C.fitToScreen();
assert(C.zoom === fittedZoom && C.panX === fittedPanX && C.panY === fittedPanY, "repeated Fit is stable");
assert(JSON.stringify(C.history) === historyBefore, "Fit does not add drawing history");
assert(JSON.stringify(C.elements) === elementsBefore, "Fit does not change elements");

// Resizing the app window keeps an active Fit result inside the new viewport.
resetViewport(520, 380);
C.resizeCanvas();
assert(C.canvas.width === 520 && C.canvas.height === 380, "resize updates canvas dimensions");
assertInside(C.elements[0], "distant rectangle after shrink");
assertCentered(C.elements[0], "distant rectangle after shrink");
resetViewport(1200, 900);
C.resizeCanvas();
assert(C.canvas.width === 1200 && C.canvas.height === 900, "grow updates canvas dimensions");
assertInside(C.elements[0], "distant rectangle after grow");

// Reset still means zoom 1 / origin and disables automatic re-fit on resize.
C.resetZoom();
assert(C.zoom === 1 && C.panX === 0 && C.panY === 0, "Reset meaning is unchanged");
resetViewport(800, 600);
C.resizeCanvas();
assert(C.zoom === 1 && C.panX === 0 && C.panY === 0, "resize after Reset does not refit");

// Negative coordinates, rotation, multiple visible layers and hidden layers.
C.layers = [
    { id: "layer_1", name: "Layer 1", hidden: false, locked: false },
    { id: "layer_2", name: "Layer 2", hidden: false, locked: false },
    { id: "hidden", name: "Hidden", hidden: true, locked: false }
];
C.elements = [
    {
        id: 2, type: "rectangle", x: -500, y: -300, width: 200, height: 100,
        rotation: 45, strokeWidth: 2, layer: "layer_1"
    },
    {
        id: 3, type: "ellipse", x: -180, y: 120, width: 120, height: 80,
        rotation: -30, strokeWidth: 4, layer: "layer_2"
    },
    {
        id: 4, type: "rectangle", x: 9000, y: 9000, width: 100, height: 100,
        rotation: 0, strokeWidth: 2, layer: "hidden"
    }
];
var multiBefore = JSON.stringify(C.elements);
C.fitToScreen();
assert(C.zoom < 5, "fit scales down the visible union: " + C.zoom);
assert(C.zoom > 0.1, "hidden far layer does not force minimum zoom: " + C.zoom);
assertInside(C.elements[0], "negative rotated rectangle");
assertInside(C.elements[1], "multi-layer rotated ellipse");
assert(JSON.stringify(C.elements) === multiBefore, "multi-layer Fit does not mutate elements");

// Freehand points and line endpoints use their actual geometry.
C.layers = [{ id: "layer_1", name: "Layer 1", hidden: false, locked: false }];
C.elements = [
    { id: 5, type: "pencil", x: -200, y: -150, width: 0, height: 0,
      points: [{ x: -200, y: -150 }, { x: -80, y: -40 }], strokeWidth: 2, layer: "layer_1" },
    { id: 6, type: "arrow", x: 100, y: 80, width: 50, height: 30,
      x1: 100, y1: 80, x2: 150, y2: 110, strokeWidth: 2, layer: "layer_1" }
];
C.fitToScreen();
assert(C.zoom >= 0.1 && C.zoom <= 5, "freehand/line zoom supported");
C.elements[0].points.forEach(function (p) {
    var sx = p.x * C.zoom + C.panX;
    var sy = p.y * C.zoom + C.panY;
    assert(sx >= 0 && sx <= C.canvas.width && sy >= 0 && sy <= C.canvas.height,
        "pencil point outside viewport: " + sx + "," + sy);
});
[[100, 80], [150, 110]].forEach(function (p) {
    var sx = p[0] * C.zoom + C.panX;
    var sy = p[1] * C.zoom + C.panY;
    assert(sx >= 0 && sx <= C.canvas.width && sy >= 0 && sy <= C.canvas.height,
        "line endpoint outside viewport: " + sx + "," + sy);
});

// Empty board behaves like Reset without drawing history.
C.elements = [];
C.history = [];
C.historyIndex = -1;
C.zoom = 2.5;
C.panX = 40;
C.panY = -15;
C.fitToScreen();
assert(C.zoom === 1 && C.panX === 0 && C.panY === 0, "empty board Fit resets view");
assert(C.history.length === 0 && C.historyIndex === -1, "empty board Fit adds no history");

// A single point element is centered and remains inside the canvas.
C.elements = [{
    id: 7, type: "rectangle", x: 5000, y: -4000, width: 0, height: 0,
    rotation: 0, strokeWidth: 2, layer: "layer_1"
}];
C.fitToScreen();
assert(C.zoom >= 0.1 && C.zoom <= 5, "single point zoom supported");
assertInside(C.elements[0], "single point");
var pointX = 5000 * C.zoom + C.panX;
var pointY = -4000 * C.zoom + C.panY;
assert(near(pointX, 400, 0.01) && near(pointY, 300, 0.01),
    "single point centered at " + pointX + "," + pointY);

// Panel collapse updates the drawable viewport and re-fits while Fit is active.
C.elements = [{
    id: 8, type: "rectangle", x: 0, y: 0, width: 400, height: 300,
    rotation: 0, strokeWidth: 2, layer: "layer_1"
}];
C.fitToScreen();
container.clientWidth = 560;
C.togglePropertiesPanel();
assert(C.canvas.width === 560, "panel toggle ties canvas to drawable viewport: " + C.canvas.width);
assertInside(C.elements[0], "panel collapse");

globalThis.__CANVAS_OK__ = "ok";
"##;

#[test]
fn fit_to_screen_fits_visible_artwork_and_refits_on_resize() {
    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let result = context.with(|ctx| -> Result<String, String> {
        ctx.eval::<(), _>(SETUP_JS)
            .map_err(|error| format!("load harness: {error}"))?;
        ctx.eval::<(), _>(STATE_JS)
            .map_err(|error| format!("load canvas state: {error}"))?;
        ctx.eval::<(), _>(RENDER_JS)
            .map_err(|error| format!("load canvas render: {error}"))?;
        ctx.eval::<(), _>(TOOLS_JS)
            .map_err(|error| format!("load canvas tools: {error}"))?;
        ctx.eval::<(), _>(SCENARIO_JS)
            .map_err(|error| format!("run canvas scenarios: {error}"))?;
        ctx.eval::<String, _>("globalThis.__CANVAS_OK__ || ''")
            .map_err(|error| format!("read scenario result: {error}"))
    });
    assert_eq!(result.expect("quickjs scenarios"), "ok");
}
