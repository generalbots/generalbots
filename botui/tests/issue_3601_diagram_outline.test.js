"use strict";

/*
 * #3601 — a searchable outline that can move through a graph without scanning
 * pixels.
 *
 * Two committed layers are covered offline: the Vibe graph adapter (repeated
 * names, cycles, a disconnected node, an unavailable target and viewport
 * preservation) and the shared ARIA tree widget (nested groups, filtering,
 * collapse, follow/back, unavailable links and a deleted selection).
 */

const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { createDocument } = require("./lib/mini_dom.js");

const ROOT = path.join(__dirname, "..", "..");
const TREE = path.join(ROOT, "botui/ui/suite/js/diagram-outline.js");
const VIBE = path.join(ROOT, "botui/ui/suite/vibe/graph/05_graph_outline.js");

let passed = 0;
let failed = 0;

function check(condition, label, extra) {
  if (condition) passed += 1;
  else {
    failed += 1;
    console.error("FAIL " + label + (extra === undefined ? "" : "\n  " + extra));
  }
}

const document = createDocument();
document.readyState = "loading";
const sandbox = {
  window: null,
  document,
  console,
  String,
  Object,
  Array,
  Math,
  Date,
  JSON,
  RegExp,
  Number,
};
sandbox.window = sandbox;
sandbox.gbT = (key, fallback, params) => {
  let text = fallback || key;
  if (params) {
    Object.keys(params).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]));
      text = text.split("{ $" + name + " }").join(String(params[name]));
      text = text.split("{$" + name + "}").join(String(params[name]));
    });
  }
  return text;
};
sandbox.GBSession = {};
vm.createContext(sandbox);
vm.runInContext(fs.readFileSync(TREE, "utf8"), sandbox, { filename: "diagram-outline.js" });
check(!!sandbox.GBDiagramOutline && typeof sandbox.GBDiagramOutline.create === "function",
  "shared outline module is available");

// ── Vibe graph adapter ────────────────────────────────────────────────────
sandbox.VibeGraph = {
  nodes: [
    { id: "node-aaaaaa1", label: "Checkout", node_type: "use_case", x: 10, y: 10 },
    { id: "node-bbbbbb2", label: "Checkout", node_type: "use_case", x: 20, y: 20 },
    { id: "node-cccccc3", label: "Pay run", node_type: "run", x: 30, y: 30 },
    { id: "node-dddddd4", label: "Email tool", node_type: "tool", x: 40, y: 40 },
  ],
  rawEdges: [
    { source: "node-aaaaaa1", target: "node-bbbbbb2", relationship: "then" },
    { source: "node-bbbbbb2", target: "node-aaaaaa1", relationship: "back" },
    { source: "node-aaaaaa1", target: "node-missing", relationship: "calls" },
  ],
  selectedId: "node-aaaaaa1",
  view: { k: 1.5, x: 10, y: 20 },
  canvas: { width: 800, height: 600 },
  nodeLabel(node) { return node.label; },
  selectNode(node) { this.selectedId = node.id; },
  revealNode(node) { this.revealed = node.id; },
  render() { this.rendered = (this.rendered || 0) + 1; },
  updateStatus() {},
  outline: { setSelected(id) { this.selected = id; } },
};
vm.runInContext(fs.readFileSync(VIBE, "utf8"), sandbox, { filename: "05_graph_outline.js" });
const vibe = sandbox.VibeGraph;

const model = vibe.outlineModel();
check(!!model && Array.isArray(model.groups) && model.groups.length === 1, "Vibe builds one outline root");
const items = model.groups[0].children
  .reduce((all, group) => all.concat(group.children || []), []);
check(items.length === 4, "every authorized node appears once, got " + items.length);
const checkouts = items.filter((item) => item.label.indexOf("Checkout") === 0);
check(checkouts.length === 2 && checkouts[0].label !== checkouts[1].label,
  "repeated node names get distinct outline labels");
check(/^Checkout \(/.test(checkouts[0].label) && /^Checkout \(/.test(checkouts[1].label),
  "the repeated name carries a stable id suffix");
check(items.some((item) => item.label === "Email tool" && item.kind === "tool"),
  "a disconnected node is still listed");

const outA = vibe.outlineLinks("node-aaaaaa1");
check(outA.outgoing.length === 2 && outA.incoming.length === 1,
  "incoming and outgoing links are both exposed");
check(outA.outgoing.some((link) => link.targetId === "node-bbbbbb2" && link.available === true),
  "an available cycle edge is followed by target id");
check(outA.incoming.some((link) => link.targetId === "node-bbbbbb2"),
  "a cycle keeps the reverse direction");
const missing = outA.outgoing.find((link) => link.targetId === "node-missing");
check(missing && missing.available === false && /unavailable/.test(missing.targetLabel),
  "an unavailable target is marked, not silently dropped");
const outD = vibe.outlineLinks("node-dddddd4");
check(outD.incoming.length === 0 && outD.outgoing.length === 0, "a disconnected node has no links");

vibe.view = { k: 1.5, x: 10, y: 20 };
vibe.revealNode(vibe.nodes[0]);
check(vibe.view.k === 1.5, "revealing a node keeps the zoom");
check(vibe.view.x === 400 - 10 * 1.5 && vibe.view.y === 300 - 10 * 1.5,
  "revealing centers the selected node without resetting the view");

vibe.selectedId = "node-aaaaaa1";
vibe.view = { k: 1.5, x: 10, y: 20 };
vibe.outlineFollow("node-bbbbbb2");
check(vibe.selectedId === "node-bbbbbb2", "following a link selects the connected node");
check(vibe.outlinePrevious && vibe.outlinePrevious.id === "node-aaaaaa1", "following remembers the previous node");
check(vibe.outlinePrevious.view.k === 1.5 && vibe.outlinePrevious.view.x === 10,
  "following stores the viewport for the return");
vibe.outlineSelect("node-aaaaaa1", "back");
check(vibe.selectedId === "node-aaaaaa1", "Back returns to the previous node");
check(vibe.view.k === 1.5 && vibe.view.x === 10 && vibe.view.y === 20,
  "Back restores the viewport and zoom");

// ── Shared ARIA tree widget ───────────────────────────────────────────────
let currentModel = {
  selectedId: "n1",
  groups: [{
    id: "g1",
    label: "Scene",
    type: "group",
    children: [
      {
        id: "g1a",
        label: "Act 1",
        type: "group",
        children: [
          { id: "n1", label: "Open", type: "item", kind: "slide" },
          { id: "n2", label: "Open", type: "item", kind: "slide" },
        ],
      },
      { id: "n3", label: "Disconnected", type: "item", kind: "slide" },
    ],
  }],
};
const followed = [];
const selected = [];
const outline = sandbox.GBDiagramOutline.create({
  host: document.createElement("div"),
  id: "test-outline",
  title: "Diagram outline",
  getModel: () => currentModel,
  linksFor: (id) => {
    if (id === "n1") {
      return {
        outgoing: [
          { id: "l1", label: "next", targetId: "n2", targetLabel: "Open" },
          { id: "l2", label: "calls", targetId: "gone", targetLabel: "Gone target", available: false },
        ],
        incoming: [{ id: "l3", label: "from", targetId: "n2", targetLabel: "Open" }],
      };
    }
    if (id === "n2") {
      return {
        outgoing: [{ id: "l4", label: "back", targetId: "n1", targetLabel: "Open" }],
        incoming: [{ id: "l5", label: "from", targetId: "n1", targetLabel: "Open" }],
      };
    }
    return {};
  },
  onSelect: (id, source) => selected.push(id + ":" + source),
  onFollow: (id) => followed.push(id),
});

check(!!outline, "the tree widget is created with a host");
check(outline.element.getAttribute("data-gb-outline") === "test-outline", "the host is marked as an outline");
const list = outline.element.querySelector(".gb-outline-list");
check(list && list.getAttribute("role") === "tree", "the list is a real ARIA tree");
check(list.getAttribute("aria-labelledby") === "test-outline-title", "the tree is named by its visible title");
outline.refresh();
const rows = () => list.querySelectorAll(".gb-outline-row");
check(rows().length >= 4, "nested groups and items are rendered, got " + rows().length);
const nested = list.querySelector('[data-row-id="g1a"]');
check(nested && nested.getAttribute("role") === "treeitem" && Number(nested.getAttribute("aria-level")) === 2,
  "a nested group keeps its tree level");
check(list.querySelector('[data-row-id="n1"]'), "an item inside a nested group is reachable");
check(!list.querySelector('[data-row-id="n3::links"]'), "a disconnected item adds no links group");

// Collapsing a group must actually remove its subtree from the tree, and a
// second toggle must bring it back (#3601).
check(list.querySelector('[data-row-id="g1a"]').getAttribute("aria-expanded") === "true",
  "a nested group starts expanded");
list.querySelector('[data-row-id="g1a"]').click();
check(list.querySelector('[data-row-id="g1a"]').getAttribute("aria-expanded") === "false",
  "clicking a group stores its collapsed state");
check(!list.querySelector('[data-row-id="n1"]') && !list.querySelector('[data-row-id="n2"]'),
  "a collapsed group hides its child rows");
list.querySelector('[data-row-id="g1a"]').click();
check(list.querySelector('[data-row-id="g1a"]').getAttribute("aria-expanded") === "true",
  "clicking a collapsed group expands it again");
check(!!list.querySelector('[data-row-id="n1"]'), "expanding a group restores its children");

// Touching/clicking an item selects it in the editor.
list.querySelector('[data-row-id="n1"]').click();
check(selected[selected.length - 1] === "n1:outline", "clicking an item selects it from the outline");

// Filtering exposes matching items and their named links.
outline.filter("open");
check(rows().filter((row) => row.getAttribute("data-row-id") === "n1" || row.getAttribute("data-row-id") === "n2").length === 2,
  "search keeps both items with the repeated name");
check(list.querySelector('[data-row-id="l1"]'), "a matching item exposes its outgoing links");
check(list.querySelector('[data-row-id="l3"]'), "a matching item exposes its incoming links");
check(rows().some((row) => row.classList.contains("gb-outline-row-link")), "links are rendered as their own rows");

const beforeFollow = followed.length;
list.querySelector('[data-row-id="l1"]').click();
check(followed.length === beforeFollow + 1 && followed[followed.length - 1] === "n2",
  "selecting an outgoing link follows it to the target");
list.dispatchEvent({ type: "keydown", key: "ArrowLeft", altKey: true, preventDefault() {}, stopPropagation() {} });
check(selected[selected.length - 1] === "n1:back", "Alt+Left returns to the previous node");

const beforeMissing = followed.length;
list.querySelector('[data-row-id="l2"]').click();
check(followed.length === beforeMissing, "an unavailable link is not followed");
check(/is not available/.test(list.parentNode.querySelector(".gb-outline-status").textContent),
  "an unavailable target is announced");

// Deleting the selected node: refresh keeps a valid active row and no ghost.
outline.setSelected("n2");
currentModel = {
  selectedId: "n2",
  groups: [{
    id: "g1", label: "Scene", type: "group", children: [
      { id: "n1", label: "Open", type: "item", kind: "slide" },
      { id: "n3", label: "Disconnected", type: "item", kind: "slide" },
    ],
  }],
};
outline.refresh();
check(!list.querySelector('[data-row-id="n2"]'), "a deleted node disappears from the outline");
const activeId = list.getAttribute("aria-activedescendant");
check(!!activeId && activeId.indexOf("n2") === -1, "the active row moves to a remaining node");
check(/n1|n3|g1/.test(activeId || ""), "the active row is a real remaining row, got " + activeId);

console.log(passed + " passed, " + failed + " failed");
if (failed) process.exitCode = 1;
