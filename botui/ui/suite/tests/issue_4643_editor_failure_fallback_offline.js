"use strict";
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const test = require("node:test");
const load = (path, context) => vm.runInNewContext(fs.readFileSync(require.resolve(path), "utf8"), context);

test("Vibe restores the source after a loader error and allows another attempt", () => {
    let script;
    const editorHost = { style: { display: "block" } };
    const textarea = { style: { display: "none" }, value: "user code" };
    const M = { editorHost, textarea };
    const window = { VibeDialogs: { __code: M } };
    const document = {
        getElementById() { return script; },
        createElement() { return { remove() { script = null; } }; },
        head: { appendChild(value) { script = value; } }
    };
    load("../vibe/dialog-code/02_editor_engine.js", { window, document });
    M.loadEditorEngine(ok => { if (!ok) M.useTextareaFallback(); });
    assert.match(script.src, /editor-engine-loader\.js$/);
    script.onerror();
    assert.equal(editorHost.style.display, "none");
    assert.equal(textarea.style.display, "block");
    assert.equal(M.getValue(), "user code");
    assert.equal(script, null);
    let ready = false;
    M.loadEditorEngine(ok => { ready = ok; });
    window.GBEditorEngine = {};
    script.onload();
    assert.equal(ready, true);
});

test("standalone Editor remains editable when the engine module fails", () => {
    const container = { style: {} };
    const textarea = { style: {}, value: "draft", removeAttribute() {} };
    const document = {
        nodeType: 9,
        querySelector(s) { return ({ "#gb-code-editor": container, "#text-editor": textarea })[s]; }
    };
    const window = { gbLoadEditorEngine(cb) { cb(false); } };
    load("../editor-inline.js", { window, document });
    window.initEditor(document);
    assert.equal(container.style.display, "none");
    assert.equal(textarea.style.display, "block");
    assert.equal(textarea.value, "draft");
});
