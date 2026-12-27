"use strict";
/* Offline checks for #4829: explicit Docs body insertion/deletion operations
 * keep their own draft marker, preview through the shared worker, and stay
 * independent of WASM availability. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const SUITE = path.resolve(__dirname, "..");
const BODY_EDIT = path.join(SUITE, "docs", "modules", "body-edit.js");
const WORKER = path.join(SUITE, "js", "office-body-edit-worker.js");

function makeNode(tag, doc, text) {
  const node = {
    nodeType: 1,
    tagName: String(tag).toUpperCase(),
    ownerDocument: doc,
    children: [],
    parentNode: null,
    dataset: {},
    attributes: {},
    textContent: text || "",
    _listeners: {},
    append(child) { child.parentNode = this; this.children.push(child); return child; },
    remove() {
      if (!this.parentNode) return;
      const index = this.parentNode.children.indexOf(this);
      if (index >= 0) this.parentNode.children.splice(index, 1);
      this.parentNode = null;
    },
    after(sibling) {
      if (!this.parentNode) return;
      const index = this.parentNode.children.indexOf(this);
      this.parentNode.children.splice(index + 1, 0, sibling);
      sibling.parentNode = this.parentNode;
    },
    contains(target) {
      if (target === this) return true;
      return this.children.some((child) => child.contains && child.contains(target));
    },
    closest(selector) {
      for (let current = this; current; current = current.parentNode) {
        if (matches(current, selector)) return current;
      }
      return null;
    },
    querySelectorAll(selector) {
      const out = [];
      const walk = (item) => {
        item.children.forEach((child) => {
          if (matches(child, selector)) out.push(child);
          walk(child);
        });
      };
      walk(this);
      return out;
    },
    querySelector(selector) { return this.querySelectorAll(selector)[0] || null; },
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null; },
    setAttribute(name, value) { this.attributes[name] = String(value); },
    addEventListener(type, fn) { (this._listeners[type] = this._listeners[type] || []).push(fn); }
  };
  Object.defineProperties(node, {
    nextElementSibling: {
      get() {
        if (!this.parentNode) return null;
        const list = this.parentNode.children;
        return list[list.indexOf(this) + 1] || null;
      }
    },
    previousElementSibling: {
      get() {
        if (!this.parentNode) return null;
        const list = this.parentNode.children;
        const index = list.indexOf(this);
        return index > 0 ? list[index - 1] : null;
      }
    }
  });
  if (text !== undefined) node.children = [];
  return node;
}

function matches(node, selector) {
  if (selector === "article[contenteditable]") return node.tagName === "ARTICLE" && node.attributes.contenteditable !== undefined;
  if (selector === "p[data-gb-body]") return node.tagName === "P" && typeof node.dataset.gbBody === "string";
  if (selector === "[data-gb-edit]") return typeof node.dataset.gbEdit === "string";
  if (selector === "td,th") return node.tagName === "TD" || node.tagName === "TH";
  return false;
}

function makeRange() {
  return {
    startContainer: null, startOffset: 0, endContainer: null, endOffset: 0,
    get collapsed() { return this.startOffset === this.endOffset; },
    cloneRange() {
      const copy = makeRange();
      copy.startContainer = this.startContainer;
      copy.startOffset = this.startOffset;
      copy.endContainer = this.endContainer;
      copy.endOffset = this.endOffset;
      return copy;
    },
    selectNodeContents(node) {
      this.startContainer = node;
      this.endContainer = node;
      this.startOffset = 0;
      this.endOffset = node.textContent.length;
    },
    setStart(node, offset) {
      this.startContainer = node;
      this.endContainer = node;
      this.startOffset = offset;
      this.endOffset = node.textContent.length;
    },
    toString() {
      const node = this.startContainer;
      const text = node ? node.textContent : "";
      return text.slice(this.startOffset, this.endOffset);
    }
  };
}

function createSandbox(options) {
  const opts = options || {};
  const doc = {
    _listeners: {},
    createElement(tag) { return makeNode(tag, doc); },
    addEventListener(type, fn) { (this._listeners[type] = this._listeners[type] || []).push(fn); }
  };
  const article = makeNode("article", doc);
  article.attributes.contenteditable = "true";
  article.isConnected = true;
  const p1 = makeNode("p", doc, "First paragraph");
  p1.dataset.gbBody = "7:p1";
  const p2 = makeNode("p", doc, "Second paragraph");
  p2.dataset.gbBody = opts.secondRevision || "7:p2";
  article.append(p1);
  article.append(p2);
  if (opts.virtual) article.__docsVirtualCtrl = { model: {} };

  const startOffset = opts.selectionOffset ?? p2.textContent.length;
  const endOffset = opts.selectionEndOffset ?? (opts.selectAll ? p2.textContent.length : startOffset);
  const selectionState = { node: opts.selectionNode || p2, offset: startOffset };
  const selection = {
    rangeCount: 1,
    getRangeAt() {
      const range = makeRange();
      range.startContainer = selectionState.node;
      range.startOffset = selectionState.offset;
      range.endContainer = opts.selectionEndNode || selectionState.node;
      range.endOffset = endOffset;
      return range;
    },
    collapse(node, offset) { selectionState.node = node; selectionState.offset = offset; }
  };

  const workers = [];
  class FakeWorker {
    constructor(url) {
      this.url = url;
      this.messages = [];
      this.terminated = false;
      workers.push(this);
    }
    postMessage(message) { this.messages.push(message); }
    terminate() { this.terminated = true; }
  }
  const events = [];
  class FakeInputEvent {
    constructor(type, init) { this.type = type; this.bubbles = !!init.bubbles; this.inputType = init.inputType; }
  }
  article.dispatchEvent = (event) => { events.push(event); };

  const context = {
    console, Promise, Number, String, Array, Object, setTimeout: () => 1, clearTimeout: () => {},
    document: doc,
    Worker: opts.noWorker ? undefined : FakeWorker,
    InputEvent: FakeInputEvent,
    getSelection: () => selection
  };
  context.window = context;
  vm.createContext(context);
  vm.runInContext(fs.readFileSync(BODY_EDIT, "utf8"), context, { filename: BODY_EDIT });
  return { context, doc, article, p1, p2, workers, selectionState, events };
}

function dispatchBeforeInput(doc, target, inputType, extra) {
  const event = Object.assign({
    inputType, target, isComposing: false, cancelable: true, defaultPrevented: false,
    prevented: false, preventDefault() { this.prevented = true; }
  }, extra || {});
  (doc._listeners.beforeinput || []).forEach((fn) => fn(event));
  return event;
}

function testInsertCreatesExplicitOperationAndPreview() {
  const sb = createSandbox();
  const event = dispatchBeforeInput(sb.doc, sb.p2, "insertParagraph");
  assert.equal(event.prevented, true, "insert at paragraph tail is owned by body-edit");
  assert.equal(sb.article.children.length, 3, "a fresh paragraph is inserted after the source");
  const inserted = sb.article.children[2];
  assert.equal(sb.article.children[1], sb.p2);
  assert.equal(inserted.tagName, "P");
  assert.equal(inserted.children.length, 1, "the new paragraph starts with a line break");
  assert.equal(inserted.children[0].tagName, "BR");
  assert.equal(inserted.dataset.gbEdit, "insert:7:p2");
  assert.equal(sb.selectionState.node, inserted);
  assert.equal(sb.selectionState.offset, 0);
  assert.equal(sb.workers.length, 1);
  assert.equal(sb.workers[0].url, "/suite/js/office-body-edit-worker.js");
  assert.equal(JSON.stringify(sb.workers[0].messages), JSON.stringify([{
    request: 1, revision: "7", operation: "insert:7:p2", rows: ["p1", "p2"]
  }]));
  assert.equal(sb.events.length, 0, "an empty insertion waits for real input before saving");
  assert.equal(sb.article.dataset.bodyPreview, "server");
  sb.workers[0].onmessage({ data: { request: 1, preview: 4 } });
  assert.equal(sb.article.dataset.bodyPreview, "4");
  assert.equal(sb.workers[0].terminated, true, "a settled preview terminates its worker");
}

function testDeleteCarriesOperationAndEmitsInput() {
  const sb = createSandbox({ selectionOffset: 0, selectAll: true });
  sb.selectionState.offset = 0;
  const event = dispatchBeforeInput(sb.doc, sb.p2, "deleteContentForward");
  assert.equal(event.prevented, true);
  assert.equal(sb.p2.parentNode, null, "the deleted paragraph is removed immediately");
  assert.equal(sb.p1.dataset.gbEdit, "delete:7:p2");
  assert.equal(sb.selectionState.node, sb.p1);
  assert.equal(sb.events.length, 1, "delete triggers the normal draft flush");
  assert.equal(sb.events[0].inputType, "deleteContentForward");
  assert.equal(sb.workers.length, 1);
  assert.equal(sb.workers[0].messages[0].operation, "delete:7:p2");
}

function testGuardsAndFallbacks() {
  const virtual = createSandbox({ virtual: true });
  assert.equal(dispatchBeforeInput(virtual.doc, virtual.p2, "insertParagraph").prevented, true);
  assert.equal(virtual.workers.length, 0, "the virtualized editor keeps the server preview");
  assert.equal(virtual.article.dataset.bodyPreview, "server");

  const composing = createSandbox();
  assert.equal(dispatchBeforeInput(composing.doc, composing.p2, "insertParagraph", { isComposing: true }).prevented, false);

  const middle = createSandbox({ selectionOffset: 2 });
  assert.equal(dispatchBeforeInput(middle.doc, middle.p2, "insertParagraph").prevented, false);
  assert.equal(middle.workers.length, 0, "edits inside a paragraph stay with the normal editor");

  const mixedRevision = createSandbox({ secondRevision: "8:p2" });
  assert.equal(dispatchBeforeInput(mixedRevision.doc, mixedRevision.p2, "insertParagraph").prevented, true);
  assert.equal(mixedRevision.workers.length, 0, "mixed source revisions force the server preview");
  assert.equal(mixedRevision.article.dataset.bodyPreview, "server");

  const noWorker = createSandbox({ noWorker: true });
  assert.equal(dispatchBeforeInput(noWorker.doc, noWorker.p2, "insertParagraph").prevented, true);
  assert.equal(noWorker.article.children[2].dataset.gbEdit, "insert:7:p2");
  assert.equal(noWorker.article.dataset.bodyPreview, "server", "the operation survives without WASM");
}

function testStaleWorkerResponseIsIgnored() {
  const sb = createSandbox();
  dispatchBeforeInput(sb.doc, sb.p2, "insertParagraph");
  const first = sb.article.children[2];
  delete first.dataset.gbEdit;
  delete sb.article.dataset.bodyPreview;
  sb.selectionState.node = sb.p2;
  sb.selectionState.offset = sb.p2.textContent.length;
  dispatchBeforeInput(sb.doc, sb.p2, "insertParagraph");
  assert.equal(sb.workers.length, 2);
  sb.workers[0].onmessage({ data: { request: 1, preview: 9 } });
  assert.notEqual(sb.article.dataset.bodyPreview, "9", "an older preview cannot paint a newer operation");
  sb.workers[1].onmessage({ data: { request: 2, preview: 5 } });
  assert.equal(sb.article.dataset.bodyPreview, "5");
}

function testWorkerSourceIsPreviewOnly() {
  const source = fs.readFileSync(WORKER, "utf8");
  assert.match(source, /Read-only preview\. The save endpoint always plans again/);
  assert.match(source, /gb_plan_body_edit/);
  assert.match(source, /gb_free/);
  assert.equal(source.includes("fetch(\"/api/"), false, "the worker never saves");
  const html = fs.readFileSync(path.join(SUITE, "docs", "docs.html"), "utf8");
  assert.match(html, /\/suite\/docs\/modules\/body-edit\.js/);
}

testInsertCreatesExplicitOperationAndPreview();
testDeleteCarriesOperationAndEmitsInput();
testGuardsAndFallbacks();
testStaleWorkerResponseIsIgnored();
testWorkerSourceIsPreviewOnly();
console.log("docs-body-edit-offline: OK");
