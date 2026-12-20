"use strict";
const h = require("./shared_ui_harness");
const source = h.src("workspace/workspace-inline.js");

function fixture(fetch) {
  const nodes = new Map();
  function node() {
    const item = {
      dataset: {}, isConnected: true, children: [], handlers: {},
      className: "", classList: { add() {}, remove() {}, toggle() {}, contains(name) { return (" " + this.owner.className + " ").includes(" " + name + " "); }, owner: null },
      attributes: {}, setAttribute(key, value) { this.attributes[key] = value; }, getAttribute(key) { return this.attributes[key] || null; }, focus() {}, blur() {}, querySelectorAll() { return []; },
      querySelector() { return null; },
      addEventListener(name, fn) { this.handlers[name] = fn; },
      replaceChildren() { this.children = []; },
      appendChild(child) { this.children.push(child); },
    };
    item.classList.owner = item;
    return item;
  }
  const root = node();
  const select = selector => {
    if (!nodes.has(selector)) nodes.set(selector, node());
    return nodes.get(selector);
  };
  root.querySelector = select;
  const document = {
    querySelector: () => root,
    querySelectorAll(selector) {
      if (selector === "#blocks-container .block") {
        return select("#blocks-container").children.flatMap(child => child.children || []);
      }
      return [];
    },
    createElement: node,
    body: node(),
    getElementById: id => select("#" + id),
    addEventListener() {},
  };
  const window = node();
  new Function("window", "document", "fetch", "setTimeout", "clearTimeout", source)(
    window, document, fetch, () => 1, () => {},
  );
  const flush = async () => { for (let i = 0; i < 40; i += 1) await Promise.resolve(); };
  return { open: window.openWorkspacePage, select, flush };
}

const rich = { block_type: "text", content: { text: { segments: [{ text: "A", annotations: { bold: true } }] } } };
const response = id => ({ ok: true, json: async () => ({ id, title: id, blocks: [{ type: "text", content: "" }, rich] }) });

h.test("failed navigation save stays on source and retries the same blocks before switching", async () => {
  const writes = [];
  const { open, select, flush } = fixture(async (url, options) => {
    if (options.method !== "PUT") return response(url.split("/")[4]);
    writes.push([url, JSON.parse(options.body)]);
    return { ok: writes.length > 1, json: async () => ({ ok: true }) };
  });
  open("first");
  await flush();
  const blocks = select("#blocks-container");
  const item = blocks.children[0] && blocks.children[0].children[0];
  h.assert(Boolean(item), "page blocks render after a successful page response");
  item.textContent = "first\nsecond";
  blocks.handlers.input({ target: item });
  open("next");
  await flush();
  h.assert(select("#page-title").value === "first", "failed save keeps the current page selected");
  open("next");
  await flush();
  h.assert(select("#page-title").value === "next", "successful retry completes navigation");
  h.assert(JSON.stringify(writes[0]) === JSON.stringify(["/api/ui/pages/first/editor", { blocks: [
    { type: "text", content: "first\nsecond" }, rich,
  ] }]), "first save serializes the edited block payload");
  h.assert(JSON.stringify(writes[1]) === JSON.stringify(writes[0]), "retry sends the same blocks");
});

h.test("late response from an older selection cannot replace the active editor", async () => {
  let release;
  const { open, select, flush } = fixture(url => url.includes("/slow/")
    ? new Promise(resolve => { release = resolve; }) : response("fast"));
  open("slow");
  await flush();
  open("fast");
  await flush();
  release(response("slow"));
  await flush();
  h.assert(select("#page-title").value === "fast", "late response leaves the fast page active");
  h.assert(select("#page-content").getAttribute("aria-busy") === "false", "active editor is usable after stale response");
});

h.finish();
