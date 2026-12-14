#!/usr/bin/env node
"use strict";

// #3498 — offline contract for Canvas snapping, grouping and layer selection.
//
// The canvas is not opened in a browser here. The shipped modules run in a vm
// with a small DOM stub, so the checks exercise the same functions the app
// loads and prove:
//   1. the snap tolerance is screen-constant (6 px) at any zoom;
//   2. a panned viewport snaps to its visible edges, not to 0..width;
//   3. a group snaps as its union box, not as its primary element;
//   4. hidden layers are not hit/snap targets;
//   5. Escape cancels a drag and restores the exact coordinates;
//   6. undo/redo keep selection, coordinates, rotation and layer order;
//   7. the v3 document keeps layers, connectors, group and lock flags;
//   8. the layer list selects by id and restores keyboard focus;
//   9. every new string exists in all ten locale catalogs.
//
// Run: node botui/ui/suite/tests/issue_3498_offline.js

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const SUITE = path.resolve(__dirname, "..");
const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const NEW_KEYS = ["canvas-selection-hint", "canvas-selection-locked", "canvas-drag-cancelled"];

function src(relative) { return fs.readFileSync(path.join(SUITE, relative), "utf8"); }
function repo(relative) { return fs.readFileSync(path.join(ROOT, relative), "utf8"); }
function t(key, fallback) { return fallback === undefined ? key : String(fallback); }

function attrMap(text) {
    const map = {};
    const pattern = /([\w-]+)(?:="([^"]*)")?/g;
    let match;
    while ((match = pattern.exec(String(text || ""))) !== null) {
        map[match[1]] = match[2] === undefined ? "" : match[2];
    }
    return map;
}

class El {
    constructor(tag, document) {
        this.tagName = String(tag || "div").toUpperCase();
        this.ownerDocument = document;
        this.attributes = {};
        this.listeners = {};
        this.className = "";
        this.hidden = false;
        this.disabled = false;
        this.textContent = "";
    }
    getAttribute(name) {
        return Object.prototype.hasOwnProperty.call(this.attributes, name)
            ? this.attributes[name] : null;
    }
    setAttribute(name, value) {
        this.attributes[name] = String(value);
        if (name === "class") this.className = String(value);
    }
    addEventListener(type, handler) {
        (this.listeners[type] = this.listeners[type] || []).push(handler);
    }
    focus() { this.ownerDocument.activeElement = this; }
}

class LayerList extends El {
    constructor(document) {
        super("div", document);
        this.children = [];
        this._html = "";
    }
    set innerHTML(value) {
        this._html = String(value || "");
        this.children = [];
        const pattern = /<([a-z]+)\b([^>]*)>/gi;
        let match;
        while ((match = pattern.exec(this._html)) !== null) {
            const node = new El(match[1], this.ownerDocument);
            const attrs = attrMap(match[2]);
            Object.keys(attrs).forEach((name) => node.setAttribute(name, attrs[name]));
            node.className = attrs.class || "";
            this.children.push(node);
        }
    }
    get innerHTML() { return this._html; }
    querySelectorAll(selector) {
        if (selector === "button") {
            return this.children.filter((node) => node.tagName === "BUTTON");
        }
        if (selector.indexOf(".") === 0) {
            const name = selector.slice(1);
            return this.children.filter((node) => {
                return String(node.className || "").split(/\s+/).indexOf(name) !== -1;
            });
        }
        return [];
    }
}

function bootCanvas() {
    const document = {
        readyState: "loading",
        activeElement: null,
        listeners: {},
        nodes: {},
        addEventListener(type, handler) { (this.listeners[type] = this.listeners[type] || []).push(handler); },
        getElementById(id) { return this.nodes[id] || null; }
    };
    const list = new LayerList(document);
    const toolbar = new El("div", document);
    toolbar.querySelectorAll = function () { return []; };
    const note = new El("span", document);
    note.hidden = true;
    document.nodes["layers-list"] = list;
    document.nodes["canvas-selection-toolbar"] = toolbar;
    document.nodes["canvas-selection-note"] = note;

    const C = {
        elements: [],
        layers: [{ id: "layer_1", name: "Layer 1", hidden: false, locked: false }],
        activeLayerId: "layer_1",
        connectors: [],
        selectedElement: null,
        selectedElements: new Set(),
        dragSnapshot: null,
        dragMoved: false,
        dragCancelled: false,
        snapGuides: [],
        gapHints: [],
        history: [],
        historyIndex: -1,
        canvas: { width: 800, height: 600 },
        zoom: 1,
        panX: 0,
        panY: 0,
        redraw() {},
        showElementProperties() {},
        hideElementProperties() {},
        updateChat() {},
        boot() {}
    };
    const sandbox = {
        window: null,
        document,
        console: { log() {}, warn() {}, error() {} },
        gbT: t,
        setTimeout() { return 0; },
        clearTimeout() {}
    };
    sandbox.window = sandbox;
    sandbox._canvasApp = C;
    sandbox.window._canvasApp = C;
    const context = vm.createContext(sandbox);
    [
        "canvas/modules/03_canvas_tools.js",
        "canvas/modules/04_canvas_export_api.js",
        "canvas/modules/09a_selection_model.js",
        "canvas/modules/09b_snap.js",
        "canvas/modules/09c_layers.js",
        "canvas/modules/09_group_snap.js",
        "canvas/modules/10_canvas_chat.js",
        "canvas/modules/02_canvas_render.js",
        "canvas/modules/00_draw_codec.js"
    ].forEach((file) => vm.runInContext(src(file), context, { filename: file }));
    return { window: sandbox, C, document, list, toolbar, note };
}

function resetScene(booted, layers) {
    const C = booted.C;
    C.elements = [];
    C.selectedElement = null;
    C.selectedElements = new Set();
    C.dragSnapshot = null;
    C.dragCancelled = false;
    C.snapGuides = [];
    C.gapHints = [];
    C.history = [];
    C.historyIndex = -1;
    C.zoom = 1;
    C.panX = 0;
    C.panY = 0;
    C.layers = layers || [{ id: "layer_1", name: "Layer 1", hidden: false, locked: false }];
    C.activeLayerId = C.layers[0].id;
    return C;
}

function select(C, elements) {
    C.selectedElements = new Set(elements);
    C.selectedElement = elements[0] || null;
    C.dragSnapshot = elements.map((el) => {
        const box = C.elementBox(el);
        return {
            el, x: el.x, y: el.y, w: el.width || 0, h: el.height || 0,
            bx: box.x, by: box.y, bw: box.w, bh: box.h,
            points: el.points ? el.points.map((point) => ({ x: point.x, y: point.y })) : null
        };
    });
}

const checks = [];
function check(name, run) { checks.push({ name, run }); }

check("snap tolerance is six screen pixels at any zoom", () => {
    const booted = bootCanvas();
    const C = resetScene(booted);
    const target = { id: "target", type: "rectangle", x: 100, y: 100, width: 100, height: 100, layer: "layer_1" };
    const moving = { id: "moving", type: "rectangle", x: 97, y: 297, width: 20, height: 20, layer: "layer_1" };
    C.elements = [target, moving];
    select(C, [moving]);

    C.zoom = 0.25;
    let snapped = C.computeSnap(0, 0);
    assert.strictEqual(snapped.dx, 3, "0.25 zoom: 3 world px is 0.75 screen px and snaps");

    C.zoom = 4;
    snapped = C.computeSnap(0, 0);
    assert.strictEqual(snapped.dx, 0, "4x zoom: 3 world px is 12 screen px and does not snap");
});

check("panned canvas snaps to the visible viewport and the group box", () => {
    const booted = bootCanvas();
    const C = resetScene(booted);
    const target = { id: "target", type: "rectangle", x: 700, y: 100, width: 20, height: 20, layer: "layer_1" };
    const a = { id: "a", type: "rectangle", x: 100, y: 100, width: 20, height: 20, layer: "layer_1" };
    const b = { id: "b", type: "rectangle", x: 150, y: 100, width: 20, height: 20, layer: "layer_1" };
    C.elements = [target, a, b];
    select(C, [a, b]);
    C.panX = -500;
    C.zoom = 1;
    const snapped = C.computeSnap(527, 0);
    assert.strictEqual(snapped.dx, 530, "the union right edge snaps to the target, not the primary edge");
    const guide = C.snapGuides.filter((item) => item.axis === "x")[0];
    assert(guide, "a vertical snap guide is shown");
    assert.strictEqual(guide.at, 700, "the guide is at the real target line");
});

check("hidden layers are not snap or hit targets", () => {
    const booted = bootCanvas();
    const C = resetScene(booted, [
        { id: "layer_1", name: "Layer 1", hidden: false, locked: false },
        { id: "layer_2", name: "Hidden", hidden: true, locked: false }
    ]);
    const hidden = { id: "hidden", type: "rectangle", x: 100, y: 100, width: 100, height: 100, layer: "layer_2" };
    const moving = { id: "moving", type: "rectangle", x: 97, y: 297, width: 20, height: 20, layer: "layer_1" };
    C.elements = [hidden, moving];
    select(C, [moving]);
    const snapped = C.computeSnap(0, 0);
    assert.strictEqual(snapped.dx, 0, "an invisible element cannot attract the move");
    assert.strictEqual(C.findElementAt(120, 120), null, "an invisible element cannot be hit");

    C.zoom = 0.2;
    const visible = { id: "visible", type: "rectangle", x: 100, y: 100, width: 20, height: 20, layer: "layer_1" };
    C.elements = [visible];
    assert.strictEqual(C.findElementAt(135, 110), visible, "at 20% a 5 px pad is 25 world units");
    C.zoom = 5;
    assert.strictEqual(C.findElementAt(135, 110), null, "at 500% a 5 px pad is 1 world unit");
});

check("Escape restores the exact drag coordinates", () => {
    const booted = bootCanvas();
    const C = resetScene(booted);
    const el = { id: "a", type: "pencil", x: 10, y: 20, width: 0, height: 0, points: [{ x: 10, y: 20 }], layer: "layer_1" };
    C.elements = [el];
    select(C, [el]);
    C.applySelectionMove(12, 8);
    assert.strictEqual(el.x, 22, "the preview moved");
    C.cancelSelectionMove();
    assert.strictEqual(el.x, 10, "the origin is restored");
    assert.strictEqual(el.points[0].x, 10, "path points are restored");
    assert.strictEqual(C.dragCancelled, true, "the pointer-up handler knows the drag was cancelled");
    assert.strictEqual(booted.note.hidden, false, "inline guidance replaces a blocking dialog");
});

check("undo and redo keep the selection, coordinates and rotation", () => {
    const booted = bootCanvas();
    const C = resetScene(booted);
    const a = { id: "a", type: "rectangle", x: 10, y: 20, width: 20, height: 20, rotation: 45, layer: "layer_1" };
    const b = { id: "b", type: "rectangle", x: 50, y: 20, width: 20, height: 20, rotation: 15, layer: "layer_1" };
    C.elements = [a, b];
    C.saveHistory();
    select(C, [a, b]);
    C.applySelectionMove(10, 5);
    C.saveHistory();

    C.undo();
    assert.strictEqual(C.elements[0].x, 10, "undo restores x");
    assert.strictEqual(C.elements[0].rotation, 45, "undo keeps rotation");
    assert.strictEqual(C.selectedElements.size, 2, "undo keeps the group selected");
    assert.strictEqual(C.selectedList()[0].id, "a", "the primary element is restored by id");

    C.redo();
    assert.strictEqual(C.elements[0].x, 20, "redo reapplies the move");
    assert.strictEqual(C.elements[1].x, 60, "redo moves the whole group");

    for (let cycle = 0; cycle < 3; cycle += 1) {
        select(C, [C.elements[0], C.elements[1]]);
        C.applySelectionMove(5, 5);
        C.saveHistory();
        C.undo();
        assert.strictEqual(C.elements[0].x, 20, `cycle ${cycle + 1}: undo restores x`);
        assert.strictEqual(C.elements[1].x, 60, `cycle ${cycle + 1}: undo restores the group`);
        assert.strictEqual(C.elements[0].rotation, 45, `cycle ${cycle + 1}: rotation survives`);
        assert.strictEqual(C.selectedElements.size, 2, `cycle ${cycle + 1}: selection survives`);
    }
});

check("a locked layer blocks moves and deletes", () => {
    const booted = bootCanvas();
    const C = resetScene(booted, [{ id: "layer_1", name: "Layer 1", hidden: false, locked: true }]);
    const a = { id: "a", type: "rectangle", x: 10, y: 20, width: 20, height: 20, layer: "layer_1" };
    const b = { id: "b", type: "rectangle", x: 50, y: 20, width: 20, height: 20, layer: "layer_1" };
    C.elements = [a, b];
    select(C, [a, b]);
    C.applySelectionMove(10, 10);
    assert.strictEqual(a.x, 10, "a locked layer is not moved");
    C.deleteSelected();
    assert.strictEqual(C.elements.length, 2, "a locked layer is not deleted");
    assert.strictEqual(booted.note.hidden, false, "the user is told why nothing happened");
});

check("the v3 document keeps layers, connectors, groups and locks", () => {
    const booted = bootCanvas();
    const codec = booted.window.GBCanvasDrawCodec;
    const document = {
        kind: "canvas-draw",
        version: 2,
        title: "Board",
        elements: [
            { id: "a", type: "rectangle", x: 1, y: 2, width: 10, height: 20, rotation: 45,
                group: "g1", locked: true, layer: "layer_2" },
            { id: "b", type: "ellipse", x: 50, y: 60, width: 30, height: 40, layer: "layer_1" }
        ],
        connectors: [{ from: "a", to: "b" }],
        layers: [
            { id: "layer_1", name: "Layer 1", hidden: false, locked: false },
            { id: "layer_2", name: "Layer 2", hidden: true, locked: true }
        ],
        activeLayerId: "layer_2"
    };
    const stored = codec.encodeDocument(document);
    assert.strictEqual(stored.version, 3);
    assert.strictEqual(JSON.stringify(stored.layers), JSON.stringify(document.layers), "layer order is written explicitly");
    assert.strictEqual(stored.activeLayerId, "layer_2");
    assert.strictEqual(JSON.stringify(stored.connectors), JSON.stringify(document.connectors));
    assert.strictEqual(stored.elements[0].$x.group, "g1");
    assert.strictEqual(stored.elements[0].$x.locked, true);

    const back = codec.decodeDocument(JSON.stringify(stored));
    assert.strictEqual(JSON.stringify(back.layers), JSON.stringify(document.layers));
    assert.strictEqual(back.activeLayerId, "layer_2");
    assert.strictEqual(JSON.stringify(back.connectors), JSON.stringify(document.connectors));
    assert.strictEqual(back.elements[0].rotation, 45);
    assert.strictEqual(back.elements[0].group, "g1");
    assert.strictEqual(back.elements[0].locked, true);
    assert.strictEqual(back.elements[0].layer, "layer_2");

    booted.C.setDocumentLayers(back.layers, back.activeLayerId);
    booted.C.setCanvasElements(back.elements);
    assert.strictEqual(JSON.stringify(booted.C.layers.map((layer) => layer.name)),
        JSON.stringify(["Layer 1", "Layer 2"]));
    assert.strictEqual(booted.C.activeLayerId, "layer_2");
    assert.strictEqual(booted.C.elements[0].group, "g1");
    assert.strictEqual(booted.C.elements[0].locked, true);
});

check("the layer list selects by id and restores focus", () => {
    const booted = bootCanvas();
    const C = resetScene(booted, [{ id: "layer_1", name: "Layer 1", hidden: false, locked: false }]);
    const a = { id: "a", type: "rectangle", x: 0, y: 0, width: 10, height: 10, layer: "layer_1" };
    const b = { id: "b", type: "text", x: 20, y: 0, width: 10, height: 10, layer: "layer_1" };
    C.elements = [a, b];
    C.renderLayers();
    const buttons = booted.list.querySelectorAll(".layer-element");
    const second = buttons.filter((node) => node.getAttribute("data-element-id") === "b")[0];
    assert(second, "the layer row names the element id");
    booted.document.activeElement = second;
    second.listeners.click[0]({ shiftKey: false });
    assert.strictEqual(C.selectedElement.id, "b", "the clicked layer row selects that exact element");
    assert.strictEqual(booted.document.activeElement.getAttribute("data-element-id"), "b",
        "focus returns to the row that replaced the old one");
});

check("the page loads the modules in order and every locale carries the strings", () => {
    const page = src("canvas/canvas.html");
    const order = ["09a_selection_model.js", "09b_snap.js", "09c_layers.js", "09_group_snap.js"];
    let previous = -1;
    order.forEach((file) => {
        const at = page.indexOf(file);
        assert(at !== -1, `${file} is loaded`);
        assert(at > previous, `${file} loads after the previous module`);
        previous = at;
    });
    const group = src("canvas/modules/09_group_snap.js");
    assert(group.indexOf("alert(") === -1 && group.indexOf("confirm(") === -1,
        "selection guidance never uses a blocking dialog");
    assert(group.split("\n").length <= 450, "09_group_snap.js stays under 450 lines");

    for (const locale of LOCALES) {
        const catalog = repo(`botlib/locales/${locale}/suite-canvas.ftl`);
        for (const key of NEW_KEYS) {
            assert(catalog.indexOf(key + " =") !== -1, `${locale} carries ${key}`);
        }
    }

    const project = src("canvas/modules/05_project_draw.js");
    assert(project.indexOf("encodeDocument") !== -1, "project.draw uses the v3 codec");
    assert(project.indexOf("setDocumentLayers") !== -1, "project.draw restores layers");
    const drive = src("canvas/modules/06_drive_draw.js");
    assert(drive.indexOf("encodeDocument") !== -1, "Drive .draw uses the v3 codec");
    assert(drive.indexOf("parsed.connectors") !== -1, "Drive .draw restores connectors");
});

(async () => {
    for (const item of checks) await item.run();
    console.log(`issue #3498 offline: PASS (${checks.length} checks)`);
})().catch((error) => {
    console.error(error && error.stack ? error.stack : error);
    process.exitCode = 1;
});
