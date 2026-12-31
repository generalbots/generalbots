"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const root = path.resolve(__dirname, "../../../../..");
const read = file => fs.readFileSync(path.join(root, file), "utf8");
const app = file => read("botui/ui/suite/canvas/" + file);
const server = file => read("botserver/crates/botcanvas/src/" + file);
const id = "70000000-0000-0000-0000-000000000001";
const picker = { options: [], appendChild(option) { this.options.push(option); } };
const nodes = { "canvas-open-board": picker, "canvas-name": {}, "save-status": {},
    "canvas-app-root": { dataset: {} } };
const C = {
    byId: key => nodes[key], elements: [], historyIndex: -1, selectedElements: new Set(),
    setDocumentLayers(layers) { this.layers = layers; },
    replaceCanvasElements(elements) { this.elements = elements; },
    layerFor(el) { return this.layers.find(layer => layer.id === el.layer); },
    hasLineEndpoints(el) { return el.x1 !== undefined; }
};
const board = { id, name: "Product Roadmap Board", elements: [
    { element_type: "text", x: 4, y: 10, width: 80, height: 20, properties: { text: "Roadmap" } }
] };
let versions = [], denied = false;
const calls = [];
async function fetch(url, options) {
    calls.push([url, options]);
    if (denied) return { ok: false, status: 403 };
    let data;
    if (url === "/api/canvas") data = [board];
    else if (url === "/api/canvas/" + id) data = board;
    else if (url.endsWith("/versions")) data = versions;
    else if (url.includes("/versions?")) {
        assert.equal(options.headers["X-CSRF-Token"], "test");
        data = { version_number: 2, canvas_id: id, elements_snapshot: JSON.parse(options.body).elements };
        versions = [data];
    } else throw new Error(url);
    return { ok: true, json: async () => data };
}
class Socket {
    connect(options) { this.options = options; this.docId = options.docId; this.connected = true; }
    send(type, body) { this.edit = { type, body }; }
}
C.saveHistory = function () {};
const window = { GBCollab: new Socket(), _canvasApp: C, location: { search: "" }, confirm: () => true };
const document = { cookie: "csrf_token=test", createElement: () => ({}), getElementById: C.byId };
const context = vm.createContext({ window, document, URLSearchParams, fetch });
for (const file of ["14_server_boards", "14_canvas_board_collab"]) {
    vm.runInContext(app("modules/" + file + ".js"), context);
}
async function open() {
    picker.value = id;
    await picker.onchange();
}
async function test() {
    C.initServerBoards();
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(picker.options[0].textContent, board.name);
    await open();
    assert.equal(C.elements[0].text, "Roadmap");
    window.GBModal = { confirm: async () => false };
    C.elements[0].text = "Uncommitted";
    await open();
    assert.equal(C.elements[0].text, "Uncommitted");
    assert.equal(picker.disabled, false);
    window.GBModal.confirm = async () => true;
    await open();
    assert.equal(C.elements[0].text, "Roadmap");
    C.layers = [{ id: "review", name: "Review", locked: true }];
    C.elements.push({ type: "connector", x1: 50, y1: 25, x2: 10, y2: 70,
        group: "g", layer: "review", locked: true });
    C.saveHistory();
    assert.equal(C._boardSocket.docId, id);
    assert.equal(C._boardSocket.edit.type, "edit");
    const remote = C._boardSocket.options.onEdit;
    remote({ canvas_id: "another", elements: [] });
    assert.equal(C.elements.length, 2);
    remote({ canvas_id: id, elements: C._boardSocket.edit.body.elements });
    assert.equal(C.elements[1].group, "g");
    assert.equal(await C.saveCanvasVersion(), true);
    await open();
    assert.equal(C.elements[1].width, -40);
    assert.equal(C.elements[1].group, "g");
    assert.equal(C.elements[1].locked, true);
    assert.equal(C.layers[0].name, "Review");
    assert.equal(C.layers[0].locked, true);
    versions[0].elements_snapshot = [];
    await open();
    assert.equal(C.elements.length, 0);
    assert.equal(nodes["save-status"].textContent, "Empty board");
    denied = true;
    assert.equal(await C.saveCanvasVersion(), false);
    assert.equal(nodes["save-status"].textContent, "Access denied");
    C._serverCanvasId = undefined;
    await open();
    const count = calls.length;
    assert.equal(await C.saveCanvasVersion(), false);
    assert.equal(calls.length, count, "failed loads must not overwrite a board");
    assert.ok(!calls.some(([url, opts]) => url === "/api/canvas" && opts.method === "POST"));

    // Exercise the actual importer against nodes parsed from the SVG fixture.
    const xml = require("node:child_process").execFileSync("python3", ["-c",
        "import json,sys,xml.etree.ElementTree as E; print(json.dumps([(n.tag.split('}')[-1],n.attrib,n.text) for n in E.fromstring(sys.stdin.read())]))"
    ], { input: app("fixtures/product-roadmap.svg") });
    const shapes = JSON.parse(xml).map(([nodeName, attrs, textContent]) => ({
        nodeName, textContent, getAttribute(key) { return attrs[key] || null; }
    }));
    context.DOMParser = class {
        parseFromString() {
            return { querySelector: () => null, documentElement: {
                nodeName: "svg", querySelector: () => null,
                querySelectorAll: tag => shapes.filter(n => tag === "*" || tag === n.nodeName)
            } };
        }
    };
    C.setCanvasElements = C.replaceCanvasElements;
    vm.runInContext(app("modules/06_svg_import.js"), context);
    window.GBCanvasSvgImport.importAsElements(app("fixtures/product-roadmap.svg"), { app: C });
    assert.equal(C.elements.length, 5);
    assert.equal(C.elements.find(el => el.type === "line").x2, 360);
    assert.equal(C.elements.filter(el => el.type === "text").map(el => el.text).join(","), "Q1,Q2");
    const seed = server("fixture/seed.rs");
    assert.match(seed, /conn\.transaction/);
    assert.match(seed, /sample_canvas_scope/);
    assert.match(seed, /if members.editor/);
    assert.match(seed, /board.created_by == scope.actor_id/);
    assert.match(server("fixture/plan.rs"), /Product Roadmap Board/);
    assert.doesNotMatch(seed, /INSERT INTO users/);
    assert.match(server("auth.rs"), /canonical_identity::canonical_user_id/);
    assert.match(server("auth.rs"), /b.id AS bot_id/);
    for (const locale of ["en","fr","it","de","ru","pt-BR","ja","ko","zh-CN","es"]) {
        const catalog = read("botlib/locales/" + locale + "/suite-canvas.ftl");
        for (const key of ["open-board","board-empty","board-failed","board-denied","board-replace","comment-resolve-failed"]) {
            assert.ok(catalog.includes("canvas-" + key + " = "), locale + " " + key);
        }
    }
    console.log("Canvas #4733 board open, version round trip, permissions and fixture contracts PASS");
}
test().catch(error => { console.error(error); process.exitCode = 1; });
