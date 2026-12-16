"use strict";

/*
 * #3425 — the canvas must bind pointer input as soon as #main-canvas exists.
 *
 * The real app loads 01-04 first and the optional layer/collaboration modules
 * later, while the canvas partial arrives asynchronously. Boot used to call the
 * optional renderers unguarded, so a missing module threw and left a styled but
 * dead canvas. This test loads only the core modules and asserts a first-open
 * bind, an idempotent second boot, and a bounded error state.
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const h = require("../ui/suite/tests/webtest-apps/00_harness");

const ROOT = path.join(__dirname, "..", "..");
const MODULES = [
    "botui/ui/suite/canvas/modules/01_canvas_state_events.js",
    "botui/ui/suite/canvas/modules/02_canvas_render.js",
    "botui/ui/suite/canvas/modules/03_canvas_tools.js",
    "botui/ui/suite/canvas/modules/04_canvas_export_api.js",
];
let failed = 0;

function check(condition, label) {
    if (condition) {
        console.log("PASS " + label);
    } else {
        failed++;
        console.error("FAIL " + label);
    }
}

function context2d() {
    return new Proxy({}, {
        get: function (target, prop) {
            return prop in target ? target[prop] : function () {};
        },
        set: function (target, prop, value) {
            target[prop] = value;
            return true;
        },
    });
}

function mount(visible) {
    const doc = h.makeDocument({
        readyState: "complete",
        missingIds: ["canvas-boot-error", "canvas-boot-retry"],
    });
    const canvas = doc.getElementById("main-canvas");
    canvas.getContext = context2d;
    canvas.toDataURL = function () { return "data:image/png;base64,QUJD"; };
    canvas.getBoundingClientRect = function () {
        return { top: 0, left: 0, right: 200, bottom: 120, width: 200, height: 120 };
    };
    const originalGet = doc.getElementById;
    doc.getElementById = function (id) {
        if (id === "main-canvas" && !visible.value) return null;
        if (id === "mini-map-canvas" || id === "collaborators-list") return null;
        return originalGet(id);
    };
    const sandbox = {
        console: console,
        document: doc,
        navigator: { onLine: true },
        localStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
        setTimeout: function () { return 0; },
        clearTimeout: function () {},
        setInterval: function () { return 0; },
        clearInterval: function () {},
        gbT: function (key, fallback) { return fallback === undefined ? key : fallback; },
        gbLog: { debug: function () {}, info: function () {}, warn: function () {}, error: function () {} },
        gbLogError: function () {},
    };
    sandbox.window = sandbox;
    sandbox.addEventListener = function () {};
    sandbox.removeEventListener = function () {};
    const context = vm.createContext(sandbox);
    MODULES.forEach(function (file) {
        vm.runInContext(fs.readFileSync(path.join(ROOT, file), "utf8"), context, { filename: file });
    });
    return { sandbox: sandbox, doc: doc, canvas: canvas, app: sandbox._canvasApp };
}

const first = mount({ value: true });
check(typeof first.app.renderLayers !== "function",
    "fixture keeps the optional layers module absent");
check(first.app._booted === true, "first open binds the mounted canvas");
check(first.app.canvas === first.canvas, "boot used the real #main-canvas");
check((first.canvas.listenerCount.pointerdown || []).length === 1,
    "pointerdown is attached exactly once");
first.app.boot();
first.app.boot();
check((first.canvas.listenerCount.pointerdown || []).length === 1,
    "repeated boot is idempotent and never duplicates handlers");

first.app.selectTool("rectangle");
first.app.handleMouseDown({ button: 0, clientX: 20, clientY: 20 });
first.app.handleMouseUp({ clientX: 80, clientY: 60 });
check(first.app.elements.length === 1 && first.app.elements[0].type === "rectangle",
    "a first-open drag creates a real element");

const waiting = mount({ value: false });
check(waiting.app._booted !== true, "boot waits while the async partial is absent");
waiting.app._bootAttempts = waiting.app._maxBootAttempts;
waiting.app.boot();
const root = waiting.doc.getElementById("canvas-app-root");
check(root.getAttribute("data-gb-state") === "error",
    "a bounded wait exposes an error state instead of retrying forever");
check(waiting.doc.getElementById("canvas-boot-error") &&
    waiting.doc.getElementById("canvas-boot-retry"),
    "the error state offers Retry");

if (failed) {
    console.error(`issue_3425_canvas_boot: ${failed} failed`);
    process.exit(1);
}
console.log("issue_3425_canvas_boot: all checks passed");
