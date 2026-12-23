#!/usr/bin/env node
"use strict";

/*
 * #4508 / #4514 / #4786 — standalone Vibe graph/outline and Project Info
 * modules must not call bare gbT/gbFormat* globals that only exist in the
 * desktop shell. With no globals they fall back to bundled English copy and
 * native Intl formatting instead of throwing ReferenceError at boot.
 * Run: node botui/ui/suite/tests/issue_4508_vibe_standalone_helpers_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");

const outline = read("botui/ui/suite/vibe/graph/05_graph_outline.js");
const projectInfo = read("botui/ui/suite/vibe/agents/03_project_info.js");

for (const [name, source] of [["05_graph_outline.js", outline], ["03_project_info.js", projectInfo]]) {
  assert.ok(!/(?<!window\.)(?<!typeof )\bgbT\s*\(/.test(source), `${name} has no bare gbT call`);
  assert.ok(/typeof window\.gbT === ["']function["']/.test(source), `${name} guards window.gbT`);
}
assert.ok(!/(?<!window\.)(?<!typeof )\bgbFormatDateTime\s*\(/.test(projectInfo), "project info guards gbFormatDateTime");
assert.ok(!/(?<!window\.)(?<!typeof )\bgbFormatNumber\s*\(/.test(projectInfo), "project info guards gbFormatNumber");

// Behaviour: initOutline works with window.gbT absent.
const outlineCtx = {
  console,
  window: null,
  document: {
    readyState: "complete",
    addEventListener() {},
    getElementById(id) { return id === "vibeGraphOutline" ? { id, hidden: false } : null; },
  },
};
outlineCtx.window = outlineCtx;
outlineCtx.window.VibeGraph = {
  canvas: null,
  nodes: [{ id: "n1", node_type: "run", label: "Run node" }],
  rawEdges: [],
  selectedId: null,
  nodeLabel(node) { return node.label; },
  wireOutlineToggle() {},
  wrapOutlineSync() {},
  selectNode() {},
  loadGraph() {},
  loadRunGraph() {},
};
outlineCtx.window.GBDiagramOutline = {
  create(options) {
    outlineCtx.window.__outlineTitle = options.title;
    outlineCtx.window.__outlineModel = options.getModel();
    return { refresh() {}, setSelected() {} };
  },
};
vm.runInNewContext(outline, outlineCtx, { filename: "05_graph_outline.js" });
outlineCtx.window.VibeGraph.initOutline();
assert.strictEqual(outlineCtx.window.__outlineTitle, "Diagram outline", "outline title uses bundled fallback");
assert.strictEqual(outlineCtx.window.__outlineModel.groups[0].label, "Nodes", "outline group uses bundled fallback");

// Behaviour: projectInfoHtml and Project Info history formatting work with no globals.
const infoCtx = {
  console,
  window: null,
  setTimeout,
  document: {
    readyState: "complete",
    addEventListener() {},
    getElementById() { return null; },
    createElement() { return { style: {}, className: "", textContent: "", innerHTML: "" }; },
  },
  sessionStorage: { getItem() { return null; } },
  localStorage: { getItem() { return null; } },
};
infoCtx.window = infoCtx;
infoCtx.esc = (s) => String(s == null ? "" : s);
vm.runInNewContext(projectInfo, infoCtx, { filename: "03_project_info.js" });
const html = infoCtx.projectInfoHtml({
  project_id: "p1",
  name: "Demo",
  created_at: "2026-12-23T12:00:00Z",
  payload: { checkout_failure: { message: "boom" } },
});
assert.ok(html.includes("Checkout error"), "project info uses bundled checkout-error label");
assert.ok(html.includes("Run count"), "project info uses bundled run-count label");
assert.ok(html.includes("Runtime limits"), "project info uses bundled runtime-limits label");
assert.ok(!html.includes("undefined"), "project info formats dates without raw undefined");
assert.strictEqual(infoCtx.projectInfoNumber(12345), "12,345", "number fallback uses en-US formatting");
assert.ok(infoCtx.projectInfoDateTime("2026-12-23T12:00:00Z").length > 0, "date fallback returns text");

console.log("issue 4508/4514/4786 Vibe standalone helper guards: PASS");
