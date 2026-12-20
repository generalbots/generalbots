"use strict";
const h = require("./shared_ui_harness");
const source = h.src("workspace/workspace-inline.js");

function fixture(fetch) {
  const nodes = new Map();
  function node() {
    return {
      dataset: {}, isConnected: true, children: [], handlers: {},
      classList: { add() {}, remove() {}, toggle() {} },
      setAttribute() {}, querySelectorAll() { return []; },
      querySelector() { return null; },
      addEventListener(name, fn) { this.handlers[name] = fn; },
      replaceChildren() { this.children = []; },
      appendChild(child) { this.children.push(child); },
    };
  }
  const root = node();
  const select = selector => {
    if (!nodes.has(selector)) nodes.set(selector, node());
    return nodes.get(selector);
  };
  root.querySelector = select;
  const document = {
    querySelector: () => root,
    createElement: node,
    getElementById: id => select("#" + id),
    addEventListener() {},
  };
  const window = node();
  new Function("window", "document", "fetch", "setTimeout", "clearTimeout", source)(
    window, document, fetch, () => 0, () => {},
  );
  return { open: window.openWorkspacePage, select };
}

const rich = { block_type: "text", content: { text: { segments: [{ text: "A", annotations: { bold: true } }] } } };
const response = id => ({ ok: true, json: async () => ({ id, title: id, blocks: [{ type: "text", content: "" }, rich] }) });

h.test("failed navigation save stays on source and retries the same blocks before switching", async () => {
  const writes = [];
  const { open, select } = fixture(async (url, options) => {
    if (options.method !== "PUT") return response(url.split("/")[4]);
    writes.push([url, JSON.parse(options.body)]);
    return { ok: writes.length > 1, json: async () => ({ ok: true }) };
  });
  await open("first");
  const blocks = select("#blocks-container");
  const item = blocks.children[0];
  item.innerText = "first\nsecond";
  blocks.handlers.input({ target: { closest: () => item } });
  await open("next");
  h.assert(select("#page-title").value === "first", "failed save keeps the current page selected");
  await open("next");
  h.assert(select("#page-title").value === "next", "successful retry completes navigation");
  h.assert(JSON.stringify(writes[0]) === JSON.stringify(["/api/ui/pages/first/editor", { blocks: [
    { type: "text", content: "first\nsecond" }, rich,
  ] }]), "first save serializes the edited block payload");
  h.assert(JSON.stringify(writes[1]) === JSON.stringify(writes[0]), "retry sends the same blocks");
});

h.test("late response from an older selection cannot replace the active editor", async () => {
  let release;
  const { open, select } = fixture(url => url.includes("/slow/")
    ? new Promise(resolve => { release = resolve; }) : response("fast"));
  const slow = open("slow");
  await Promise.resolve();
  await open("fast");
  release(response("slow"));
  await slow;
  h.assert(select("#page-title").value === "fast", "late response leaves the fast page active");
  h.assert(select("#page-content").inert === false, "active editor is usable after stale response");
});

h.finish();
