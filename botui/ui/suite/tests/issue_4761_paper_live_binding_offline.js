#!/usr/bin/env node
"use strict";
/* #4761 — Paper core must bind to the live visible DOM across partial swaps,
   ignore out-of-order document loads, and reject saves when the visible
   editor is missing or no longer matches the captured content. */
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const root = path.resolve(__dirname, "../../../../");
const source = fs.readFileSync(path.join(root, "botui/ui/suite/paper/modules/01_paper_core.js"), "utf8");

function makeClassList(el) {
  const values = new Set();
  return {
    add(name) { values.add(name); },
    remove(name) { values.delete(name); },
    contains(name) { return values.has(name); },
    toggle(name, force) {
      const on = force === undefined ? !values.has(name) : !!force;
      if (on) values.add(name); else values.delete(name);
      return on;
    },
    _values: values,
  };
}

function stripHtml(html) {
  return String(html || "")
    .replace(/<br\s*\/?>/gi, "\n")
    .replace(/<\/p>/gi, "\n")
    .replace(/<[^>]+>/g, "")
    .replace(/&lt;/g, "<").replace(/&gt;/g, ">")
    .replace(/&amp;/g, "&").replace(/&quot;/g, '"').replace(/&#39;/g, "'")
    .trim();
}

function createEnvironment(options) {
  options = options || {};
  const all = [];
  let currentScript = null;

  function matches(el, selector) {
    selector = String(selector || "").trim();
    if (!selector) return false;
    if (selector.includes(",")) {
      return selector.split(",").some((part) => matches(el, part));
    }
    if (selector.includes(" ")) {
      const parts = selector.split(/\s+/).filter(Boolean);
      const last = parts.pop();
      if (!matches(el, last)) return false;
      let ancestor = el.parentElement;
      for (let i = parts.length - 1; i >= 0; i -= 1) {
        while (ancestor && !matches(ancestor, parts[i])) ancestor = ancestor.parentElement;
        if (!ancestor) return false;
        ancestor = ancestor.parentElement;
      }
      return true;
    }
    if (selector.startsWith("#")) return el.id === selector.slice(1);
    if (selector.startsWith(".")) {
      const m = /^\.([A-Za-z0-9_-]+)(?:\[([A-Za-z0-9_-]+)(?:="([^"]*)")?\])?$/.exec(selector);
      if (!m) return false;
      if (!el.classList.contains(m[1])) return false;
      if (m[2]) {
        const value = el.getAttribute(m[2]);
        if (value === null) return false;
        if (m[3] !== undefined && value !== m[3]) return false;
      }
      return true;
    }
    const attr = /^\[([A-Za-z0-9_-]+)(?:="([^"]*)")?\]$/.exec(selector);
    if (attr) {
      const value = el.getAttribute(attr[1]);
      if (value === null) return false;
      return attr[2] === undefined ? true : value === attr[2];
    }
    const tag = /^([a-z][a-z0-9-]*)$/i.exec(selector);
    if (tag) return String(el.tagName || "").toUpperCase() === tag[1].toUpperCase();
    return false;
  }

  function walk(node, visit) {
    (node.children || []).forEach((child) => {
      visit(child);
      walk(child, visit);
    });
  }

  class FakeElement {
    constructor(tag, id) {
      this.nodeType = 1;
      this.tagName = String(tag || "div").toUpperCase();
      this.id = id || "";
      this.attrs = id ? { id } : {};
      this.dataset = {};
      this.style = {
        top: "", left: "", display: "", visibility: "",
        setProperty(name, value) { this[name] = value; },
      };
      this.classList = makeClassList(this);
      this.children = [];
      this.parentNode = null;
      this.listeners = {};
      this._innerHTML = "";
      this._textContent = "";
      this.isConnected = false;
      this.ownerDocument = document;
      this.hasAttribute = (name) => Object.prototype.hasOwnProperty.call(this.attrs, name);
      all.push(this);
    }
    get parentElement() { return this.parentNode && this.parentNode.nodeType === 1 ? this.parentNode : null; }
    get className() { return Array.from(this.classList._values).join(" "); }
    set className(value) {
      this.classList._values.clear();
      String(value || "").split(/\s+/).filter(Boolean).forEach((name) => this.classList.add(name));
    }
    get innerHTML() { return this._innerHTML; }
    set innerHTML(value) { this._innerHTML = String(value == null ? "" : value); this._textContent = stripHtml(this._innerHTML); }
    get textContent() { return this._textContent; }
    set textContent(value) { this._textContent = String(value == null ? "" : value); this._innerHTML = this._textContent; }
    get innerText() { return this._textContent || stripHtml(this._innerHTML); }
    set innerText(value) { this.textContent = value; }
    getAttribute(name) {
      if (name === "class") return this.className;
      return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null;
    }
    setAttribute(name, value) {
      this.attrs[name] = String(value);
      if (name === "id") this.id = String(value);
      if (name === "class") this.className = value;
    }
    removeAttribute(name) { delete this.attrs[name]; }
    addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); }
    removeEventListener(type, fn) {
      const list = this.listeners[type] || [];
      this.listeners[type] = list.filter((entry) => entry !== fn);
    }
    appendChild(child) {
      if (child.parentNode) {
        child.parentNode.children = child.parentNode.children.filter((entry) => entry !== child);
      }
      child.parentNode = this;
      this.children.push(child);
      setConnected(child, this.isConnected);
      return child;
    }
    removeChild(child) {
      this.children = this.children.filter((entry) => entry !== child);
      child.parentNode = null;
      setConnected(child, false);
      return child;
    }
    remove() { if (this.parentNode) this.parentNode.removeChild(this); }
    insertBefore(child, ref) {
      const idx = ref ? this.children.indexOf(ref) : -1;
      child.parentNode = this;
      if (idx === -1) this.children.push(child);
      else this.children.splice(idx, 0, child);
      setConnected(child, this.isConnected);
      return child;
    }
    contains(node) {
      let cur = node;
      while (cur) {
        if (cur === this) return true;
        cur = cur.parentNode;
      }
      return false;
    }
    querySelectorAll(selector) {
      const found = [];
      walk(this, (node) => { if (matches(node, selector)) found.push(node); });
      return found;
    }
    querySelector(selector) {
      const list = this.querySelectorAll(selector);
      return list.length ? list[0] : null;
    }
    closest(selector) {
      let cur = this;
      while (cur && cur.nodeType === 1) {
        if (matches(cur, selector)) return cur;
        cur = cur.parentElement;
      }
      return null;
    }
    focus() { this.focused = (this.focused || 0) + 1; }
    dispatchEvent(event) {
      event.target = event.target || this;
      const list = (this.listeners[event.type] || []).slice();
      list.forEach((fn) => fn.call(this, event));
      if (event.bubbles && this.parentNode && this.parentNode !== document) this.parentNode.dispatchEvent(event);
      else if (event.bubbles && this.parentNode === document) document.dispatchEvent(event);
    }
  }

  function setConnected(node, value) {
    node.isConnected = !!value;
    (node.children || []).forEach((child) => setConnected(child, value));
  }

  class FakeEvent {
    constructor(type, init) {
      this.type = type;
      Object.assign(this, init || {});
      this.bubbles = !!(init && init.bubbles);
      this.target = null;
      this.defaultPrevented = false;
    }
    preventDefault() { this.defaultPrevented = true; }
  }

  const docListeners = {};
  const document = {
    nodeType: 9,
    body: null,
    documentElement: null,
    readyState: "complete",
    currentScript: null,
    listeners: docListeners,
    createElement(tag) { return new FakeElement(tag); },
    createTextNode(text) { return { nodeType: 3, nodeValue: String(text), textContent: String(text) }; },
    getElementById(id) {
      let found = null;
      walk(this, (node) => { if (!found && node.id === id && node.isConnected) found = node; });
      return found;
    },
    querySelectorAll(selector) { return this.body ? this.body.querySelectorAll(selector) : []; },
    querySelector(selector) { const list = this.querySelectorAll(selector); return list.length ? list[0] : null; },
    contains(node) {
      let cur = node;
      while (cur) { if (cur === this.body || cur === this) return true; cur = cur.parentNode; }
      return false;
    },
    addEventListener(type, fn) { (docListeners[type] = docListeners[type] || []).push(fn); },
    removeEventListener(type, fn) {
      const list = docListeners[type] || [];
      docListeners[type] = list.filter((entry) => entry !== fn);
    },
    dispatchEvent(event) {
      const list = (docListeners[event.type] || []).slice();
      list.forEach((fn) => fn.call(document, event));
      return !event.defaultPrevented;
    },
  };
  document.currentScript = currentScript;
  const body = new FakeElement("body");
  document.body = body;
  document.documentElement = body;
  document.children = [body];
  body.parentNode = document;
  body.isConnected = true;
  document.contains = (node) => {
    let cur = node;
    while (cur) { if (cur === body) return true; cur = cur.parentNode; }
    return false;
  };

  const storage = new Map();
  const localStorage = {
    getItem(key) { return storage.has(key) ? storage.get(key) : null; },
    setItem(key, value) { storage.set(key, String(value)); },
    removeItem(key) { storage.delete(key); },
  };

  const timers = new Map();
  let timerSeq = 0;
  const setTimeoutStub = (fn, delay) => {
    timerSeq += 1;
    timers.set(timerSeq, { fn, delay });
    return timerSeq;
  };
  const clearTimeoutStub = (id) => { timers.delete(id); };

  const calls = [];
  let fetchImpl = null;
  const fetchStub = function (url, opts) {
    const call = { url: String(url), opts: opts || {}, body: null };
    try { call.body = opts && opts.body ? JSON.parse(opts.body) : null; } catch (error) { call.body = opts && opts.body; }
    calls.push(call);
    if (fetchImpl) {
      const handled = fetchImpl(call);
      if (handled) return handled;
    }
    if (/\/api\/ui\/paper\/list/.test(url)) {
      return Promise.resolve({
        ok: true, status: 200,
        text: () => Promise.resolve(""),
        json: () => Promise.resolve({}),
      });
    }
    const saved = call.body || {};
    return Promise.resolve({
      ok: true, status: 200,
      text: () => Promise.resolve(""),
      json: () => Promise.resolve(saved),
    });
  };

  const win = {
    document,
    localStorage,
    setTimeout: setTimeoutStub,
    clearTimeout: clearTimeoutStub,
    console,
    Event: FakeEvent,
    gbT(key, fallback) { return fallback; },
    getSelection() { return null; },
  };
  win.window = win;

  const context = {
    window: win,
    document,
    localStorage,
    setTimeout: setTimeoutStub,
    clearTimeout: clearTimeoutStub,
    console,
    Event: FakeEvent,
    fetch: fetchStub,
    Promise,
    Array,
    Object,
    String,
    Number,
    Math,
    Date,
    RegExp,
    JSON,
  };

  function el(tag, id, attrs) {
    const node = new FakeElement(tag, id);
    Object.keys(attrs || {}).forEach((key) => node.setAttribute(key, attrs[key]));
    return node;
  }

  function buildPaper() {
    const windowBody = el("div", "window-body-paper", { "data-gb-window-app": "paper" });
    body.appendChild(windowBody);
    const app = el("div", "paper-app", { "data-gb-app": "paper" });
    windowBody.appendChild(app);
    const sidebar = el("aside", "paper-sidebar");
    const list = el("div", "paper-list");
    sidebar.appendChild(list);
    app.appendChild(sidebar);
    const main = el("main", "paper-main", { class: "paper-main" });
    app.appendChild(main);
    const canvas = el("div", "paper-canvas-slot");
    main.appendChild(canvas);
    const title = el("div", "paper-title", { contenteditable: "true" });
    const editor = el("div", "editor-content", { contenteditable: "true" });
    canvas.appendChild(title);
    canvas.appendChild(editor);
    const slash = el("div", "slash-menu", { class: "slash-menu hidden" });
    main.appendChild(slash);
    const ai = el("div", "ai-panel", { class: "ai-panel hidden" });
    app.appendChild(ai);
    const statusBar = el("div", "paper-status-bar");
    const word = el("span", "word-count");
    const chars = el("span", "char-count");
    const status = el("span", "save-status", { "data-state": "saved" });
    const edited = el("span", "last-edited");
    statusBar.appendChild(word); statusBar.appendChild(chars); statusBar.appendChild(status); statusBar.appendChild(edited);
    app.appendChild(statusBar);
    return { windowBody, app, main, canvas, sidebar, list, title, editor, slash, ai, word, chars, status, edited };
  }

  function replaceCanvas(ui) {
    const title = el("div", "paper-title", { contenteditable: "true" });
    const editor = el("div", "editor-content", { contenteditable: "true" });
    while (ui.canvas.children.length) {
      const old = ui.canvas.children[ui.canvas.children.length - 1];
      ui.canvas.removeChild(old);
    }
    ui.canvas.appendChild(title);
    ui.canvas.appendChild(editor);
    ui.title = title;
    ui.editor = editor;
    return { title, editor };
  }

  function fireDocument(type, init) {
    const event = new FakeEvent(type, init);
    (docListeners[type] || []).slice().forEach((fn) => fn(event));
    return event;
  }

  function fireElement(target, type, init) {
    const event = new FakeEvent(type, Object.assign({ bubbles: true }, init || {}));
    target.dispatchEvent(event);
    return event;
  }

  const api = {
    context,
    document,
    window: win,
    body,
    calls,
    storage,
    timers,
    el,
    buildPaper,
    replaceCanvas,
    fireDocument,
    fireElement,
    setFetch(impl) { fetchImpl = impl; },
    loadCore() {
      vm.runInNewContext(source, context);
      return win.__gbPaper;
    },
    flush() { return new Promise((resolve) => setImmediate(resolve)); },
  };
  return api;
}

async function testStaleSwapAndSaveUsesLiveDom() {
  const env = createEnvironment();
  const ui = env.buildPaper();
  const oldEditor = ui.editor;
  const oldTitle = ui.title;
  const app = env.loadCore();
  app.boot();
  assert.equal(typeof app.saveDocument, "function", "core boots against a live editor");

  const swapped = env.replaceCanvas(ui);
  assert.equal(oldEditor.isConnected, false, "old editor is detached by the partial swap");
  assert.equal(oldTitle.isConnected, false, "old title is detached by the partial swap");
  env.fireDocument("htmx:afterSwap", { detail: { target: ui.canvas } });

  app.applyDocument({ id: "doc-live", title: "Live Title", content: "Live body words", updated_at: null });
  assert.equal(ui.title.textContent, "Live Title", "loaded title renders in the live visible title");
  assert.ok(ui.editor.innerHTML.includes("Live body words"), "loaded content renders in the live visible editor");
  assert.equal(oldTitle.textContent, "", "detached title is never written");
  assert.equal(oldEditor.innerHTML, "", "detached editor is never written");
  assert.ok(ui.word.textContent.includes("3"), "word count follows the live visible editor");

  ui.title.textContent = "Typed Title";
  env.fireElement(ui.title, "input");
  ui.editor.innerHTML = '<p>Typed live <b>bold</b></p>';
  env.fireElement(ui.editor, "input");

  env.calls.length = 0;
  app.saveDocument();
  await env.flush();
  await env.flush();
  const save = env.calls.find((call) => call.url === "/api/ui/paper/save");
  assert.ok(save, "Save issues a request");
  assert.equal(save.body.title, "Typed Title", "Save posts the live visible title");
  assert.equal(save.body.content, '<p>Typed live <b>bold</b></p>', "Save posts the live visible rich editor HTML");
  assert.equal(ui.status.getAttribute("data-state"), "saved", "successful save reports saved on the live status node");
}

async function testDuplicateCanvasLoadRestoresDraft() {
  const env = createEnvironment();
  const ui = env.buildPaper();
  const app = env.loadCore();
  app.boot();
  app.applyDocument({ id: "doc-race", title: "Race Doc", content: "Doc alpha words", updated_at: null });
  assert.ok(ui.editor.innerHTML.includes("Doc alpha words"));

  const swapped = env.replaceCanvas(ui);
  assert.equal(swapped.editor.innerHTML, "", "late duplicate partial starts blank");
  env.fireDocument("htmx:afterSwap", { detail: { target: ui.canvas } });
  assert.equal(ui.title.textContent, "Race Doc", "reconcile restores the title into the new live title");
  assert.ok(ui.editor.innerHTML.includes("Doc alpha words"), "reconcile restores loaded content into the new live editor");

  env.calls.length = 0;
  app.saveDocument();
  await env.flush();
  await env.flush();
  const save = env.calls.find((call) => call.url === "/api/ui/paper/save");
  assert.ok(save && save.body.content.includes("Doc alpha words"),
    "Save after the late swap posts the restored live editor, not empty content");
}

async function testOutOfOrderDocumentLoad() {
  const env = createEnvironment();
  const ui = env.buildPaper();
  const app = env.loadCore();
  app.boot();
  const pending = {};
  env.setFetch((call) => {
    const match = /\/api\/ui\/paper\/([^/]+)$/.exec(call.url);
    if (!match || match[1] === "list") return null;
    return new Promise((resolve) => {
      pending[match[1]] = (doc) => resolve({
        ok: true, status: 200,
        json: () => Promise.resolve(doc),
      });
    });
  });
  const older = app.openDocument("older-doc");
  const newer = app.openDocument("newer-doc");
  pending["newer-doc"]({ id: "newer-doc", title: "Newer", content: "Newer content", updated_at: null });
  await newer;
  await env.flush();
  assert.equal(ui.app.getAttribute("data-note-id"), "newer-doc");
  assert.equal(ui.title.textContent, "Newer");
  pending["older-doc"]({ id: "older-doc", title: "Older", content: "Older content", updated_at: null });
  await older;
  await env.flush();
  assert.equal(ui.app.getAttribute("data-note-id"), "newer-doc", "stale open response cannot replace the active document");
  assert.equal(ui.title.textContent, "Newer");
  assert.ok(ui.editor.innerHTML.includes("Newer content"));
}

async function testReloadSwapReplacesInstance() {
  const env = createEnvironment();
  const first = env.buildPaper();
  let app = env.loadCore();
  app.boot();
  app.applyDocument({ id: "doc-first", title: "First", content: "First content", updated_at: null });
  const oldWindow = env.document.getElementById("window-body-paper");
  env.body.removeChild(oldWindow);
  const second = env.buildPaper();
  app = env.loadCore();
  app.boot();
  app.applyDocument({ id: "doc-second", title: "Second", content: "Second content", updated_at: null });
  assert.equal(second.title.textContent, "Second", "reloaded Paper binds the new live title");
  assert.ok(second.editor.innerHTML.includes("Second content"), "reloaded Paper binds the new live editor");
  assert.equal(first.title.textContent, "First", "previous detached Paper title is never touched");
  assert.ok(first.editor.innerHTML.includes("First content"), "previous detached Paper editor is never touched");
  second.editor.innerHTML = "<p>Second edited</p>";
  env.fireElement(second.editor, "input");
  env.calls.length = 0;
  app.saveDocument();
  await env.flush();
  await env.flush();
  const save = env.calls.find((call) => call.url === "/api/ui/paper/save");
  assert.ok(save, "save works after a full Paper reload");
  assert.equal(save.body.id, "doc-second");
  assert.equal(save.body.content, "<p>Second edited</p>");
}

async function testSaveFailsHonestlyWithoutEditor() {
  const env = createEnvironment();
  const ui = env.buildPaper();
  const app = env.loadCore();
  app.boot();
  app.applyDocument({ id: "doc-missing", title: "Kept Draft", content: "Unsaved visible text", updated_at: null });
  env.fireElement(ui.editor, "input");

  const canvasParent = ui.editor.parentNode;
  canvasParent.removeChild(ui.editor);
  assert.equal(ui.editor.isConnected, false);
  env.calls.length = 0;
  app.saveDocument();
  await env.flush();
  const save = env.calls.find((call) => call.url === "/api/ui/paper/save");
  assert.equal(save, undefined, "Save must not post when the visible editor cannot be resolved");
  const status = env.document.getElementById("save-status");
  assert.equal(status.getAttribute("data-state"), "error", "missing editor reports an error state, not saved");
  assert.notEqual(status.textContent, "Saved");
  assert.notEqual(status.textContent, "Salvo");
  const draft = env.storage.get("gb-paper-local:doc-missing");
  assert.ok(draft && draft.includes("Unsaved visible text"), "draft is kept locally when the editor disappears");
}

async function testSaveRejectsContentMismatch() {
  const env = createEnvironment();
  const ui = env.buildPaper();
  const app = env.loadCore();
  app.boot();
  app.applyDocument({ id: "doc-mismatch", title: "Mismatch", content: "Before save", updated_at: null });
  env.fireElement(ui.editor, "input");

  let release = null;
  env.setFetch((call) => {
    if (call.url !== "/api/ui/paper/save") return null;
    return new Promise((resolve) => {
      release = () => resolve({ ok: true, status: 200, json: () => Promise.resolve(call.body || {}) });
    });
  });
  env.calls.length = 0;
  app.saveDocument();
  await env.flush();
  const save = env.calls.find((call) => call.url === "/api/ui/paper/save");
  assert.ok(save, "first save posts the captured visible content");
  assert.ok(save.body.content.includes("Before save"));

  ui.editor.innerHTML = "<p>Changed in the live editor</p>";
  release();
  await env.flush();
  await env.flush();
  const status = env.document.getElementById("save-status");
  assert.equal(status.getAttribute("data-state"), "error", "visible editor changed during save: report error, not saved");
  assert.notEqual(status.textContent, "Saved");
  assert.notEqual(status.textContent, "Salvo");
  const draft = env.storage.get("gb-paper-local:doc-mismatch");
  assert.ok(draft && draft.includes("Changed in the live editor"), "changed live draft is kept locally");

  // Synchronous mismatch: the visible editor changes between capture and send.
  const env2 = createEnvironment();
  const ui2 = env2.buildPaper();
  const app2 = env2.loadCore();
  app2.boot();
  app2.applyDocument({ id: "doc-sync", title: "Sync", content: "Initial", updated_at: null });
  env2.fireElement(ui2.editor, "input");
  let reads = 0;
  let mutable = "Snapshot content";
  Object.defineProperty(ui2.editor, "innerHTML", {
    configurable: true,
    get() {
      reads += 1;
      return reads <= 1 ? mutable : "Different visible content";
    },
    set(value) { mutable = String(value); },
  });
  env2.calls.length = 0;
  app2.saveDocument();
  await env2.flush();
  const save2 = env2.calls.find((call) => call.url === "/api/ui/paper/save");
  assert.equal(save2, undefined, "Save rejects a mismatch between captured and visible editor content");
  const status2 = env2.document.getElementById("save-status");
  assert.equal(status2.getAttribute("data-state"), "error");
  assert.notEqual(status2.textContent, "Saved");
  assert.notEqual(status2.textContent, "Salvo");
}

(async function main() {
  await testStaleSwapAndSaveUsesLiveDom();
  await testDuplicateCanvasLoadRestoresDraft();
  await testOutOfOrderDocumentLoad();
  await testReloadSwapReplacesInstance();
  await testSaveFailsHonestlyWithoutEditor();
  await testSaveRejectsContentMismatch();
  console.log("issue 4761 Paper live visible binding, load race and save mismatch guard: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
