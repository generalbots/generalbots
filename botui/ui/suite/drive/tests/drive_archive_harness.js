"use strict";

/* Minimal DOM + module harness for #4663 Drive archive offline tests. */

const fs = require("fs");
const path = require("path");

class El {
  constructor(tag, text) {
    this.tagName = String(tag).toUpperCase();
    this.children = [];
    this.parentNode = null;
    this.attributes = {};
    this.className = "";
    this._text = text === undefined ? "" : String(text);
    this._html = "";
    this.dataset = {};
    this.style = {};
    this.listeners = {};
    this.hidden = false;
    this.disabled = false;
    this.checked = false;
    this.value = "";
    this.id = "";
    this.classList = {
      add: name => { if (!this.classList.contains(name)) this.className = (this.className + " " + name).trim(); },
      remove: name => { this.className = (" " + this.className + " ").replace(" " + name + " ", " ").trim(); },
      toggle: (name, force) => {
        const has = this.classList.contains(name);
        const next = force === undefined ? !has : !!force;
        if (next) this.classList.add(name); else this.classList.remove(name);
        return next;
      },
      contains: name => (" " + this.className + " ").includes(" " + name + " ")
    };
  }
  setAttribute(key, value) {
    this.attributes[key] = String(value);
    if (key === "class") this.className = String(value);
    if (key === "id") this.id = String(value);
    if (key.startsWith("data-")) {
      const prop = key.slice(5).replace(/-([a-z])/g, (_, c) => c.toUpperCase());
      this.dataset[prop] = String(value);
    }
  }
  getAttribute(key) {
    if (key === "class") return this.className || null;
    return Object.prototype.hasOwnProperty.call(this.attributes, key) ? this.attributes[key] : null;
  }
  removeAttribute(key) { delete this.attributes[key]; }
  appendChild(child) { child.parentNode = this; this.children.push(child); return child; }
  insertBefore(child, ref) {
    child.parentNode = this;
    const idx = this.children.indexOf(ref);
    if (idx === -1) this.children.push(child);
    else this.children.splice(idx, 0, child);
    return child;
  }
  removeChild(child) {
    const idx = this.children.indexOf(child);
    if (idx !== -1) this.children.splice(idx, 1);
    child.parentNode = null;
    return child;
  }
  remove() { if (this.parentNode) this.parentNode.removeChild(this); }
  addEventListener(name, fn) { (this.listeners[name] = this.listeners[name] || []).push(fn); }
  removeEventListener(name, fn) {
    if (!this.listeners[name]) return;
    this.listeners[name] = this.listeners[name].filter(item => item !== fn);
  }
  focus() { if (this.parentNode) this.parentNode._focused = this; }
  click() { this.trigger("click", {}); }
  trigger(name, event) {
    const source = event || {};
    const evt = Object.assign({
      target: this,
      preventDefault() {},
      stopPropagation() {}
    }, source);
    (this.listeners[name] || []).slice().forEach(fn => fn(evt));
  }
  querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
  querySelectorAll(selector) {
    const out = [];
    walk(this, node => {
      if (node !== this && matches(node, selector)) out.push(node);
    });
    return out;
  }
  get firstChild() { return this.children[0] || null; }
  get textContent() {
    if (!this.children.length) return this._text;
    return this.children.map(child => child.textContent).join(" ");
  }
  set textContent(value) { this._text = String(value); this.children = []; this._html = ""; }
  get innerHTML() { return this._html; }
  set innerHTML(value) { this._html = String(value); }
}

function matches(node, selector) {
  const text = String(selector || "").trim();
  if (!text) return false;
  if (text.startsWith("#") && node.id === text.slice(1)) return true;
  if (text.startsWith(".") && node.classList.contains(text.slice(1))) return true;
  if (text === "form" && node.tagName === "FORM") return true;
  const attr = /^\[name="?([^"\]]+)"?\]$/.exec(text);
  if (attr) {
    if (node.getAttribute("name") === attr[1]) return true;
  }
  const data = /^\[data-path="([^"]+)"\]$/.exec(text);
  if (data && node.dataset.path === data[1]) return true;
  return node.tagName === text.toUpperCase();
}

function walk(root, visitor) {
  if (visitor(root) === false) return;
  for (const child of root.children) walk(child, visitor);
}

function all(root, predicate) {
  const out = [];
  walk(root, node => { if (predicate(node)) out.push(node); });
  return out;
}

function loadArchiveHarness(options) {
  const opts = options || {};
  const root = path.join(__dirname, "..", "..", "..", "..", "..");
  const suite = path.join(root, "botui", "ui", "suite", "drive", "modules");
  const modules = [
    "08_format_registry_data.js",
    "08_format_registry.js",
    "08_format_registry_archive.js",
    "08_format_registry_lzma.js",
    "08_format_registry_7z_streams.js",
    "08_format_registry_7z.js",
    "08_format_registry_gzip.js",
    "08_format_registry_rar.js",
    "08_format_registry_archive_more.js",
    "08_format_registry_sniff.js",
    "08_format_registry_extract.js",
    "08_format_registry_facts.js",
    "08_format_registry_metadata.js",
    "08_preview_parse.js",
    "08_preview_render.js",
    "08_preview_media.js",
    "08_preview_metadata.js",
    "08_preview_archive.js",
    "08_preview.js",
    "08_drive_archive_api.js",
    "08_drive_archive_ui.js",
    "08_preview_archive_dialog.js",
    "08_preview_archive_actions.js"
  ];
  const source = modules.map(name => fs.readFileSync(path.join(suite, name), "utf8")).join("\n");
  const body = new El("body");
  const head = new El("head");
  const selectionActions = new El("div");
  selectionActions.className = "selection-actions";
  const closeSelection = new El("button");
  closeSelection.className = "close-selection";
  selectionActions.appendChild(closeSelection);
  body.appendChild(selectionActions);
  const document = {
    body,
    head,
    readyState: "complete",
    createElement: tag => new El(tag),
    createTextNode: text => new El("text", text),
    addEventListener() {},
    removeEventListener() {},
    getElementById(id) {
      let found = null;
      for (const rootNode of [body, head]) {
        walk(rootNode, node => { if (!found && node.id === id) found = node; });
      }
      return found;
    },
    querySelector(selector) {
      for (const rootNode of [body, head]) {
        const found = rootNode.querySelector(selector);
        if (found) return found;
      }
      return null;
    },
    querySelectorAll(selector) {
      return body.querySelectorAll(selector);
    }
  };
  const notifications = [];
  const loadedFolders = [];
  const gbT = opts.gbT || ((key, fallback) => fallback || key);
  const openFile = () => true;
  const formatFileSize = n => (n ? n + " B" : "0 B");
  const fakeURL = {
    createObjectURL: () => "blob:drive-archive-test",
    revokeObjectURL: () => {}
  };
  let fetchHandler = opts.fetch || (async () => new Response(JSON.stringify({}), { status: 200 }));
  const fetch = (...args) => fetchHandler(...args);
  const state = {
    currentPath: opts.currentPath || "",
    currentBucket: opts.currentBucket || "main.gbai",
    currentScope: "user",
    selectedFiles: new Set()
  };
  const win = {
    matchMedia: () => ({ matches: false }),
    GBPanes: null,
    GBArtifactClassification: null,
    gbT
  };
  const prelude = `
    var currentPath = __state.currentPath;
    var currentBucket = __state.currentBucket;
    var currentScope = __state.currentScope;
    var selectedFiles = __state.selectedFiles;
    function getEffectiveBucket() { return currentBucket; }
    function loadFiles(path, bucket) { __loadedFolders.push([path, bucket]); return Promise.resolve(); }
    function showNotification(message, type) { __notifications.push([message, type]); }
    function driveAuthHeaders(defaults) { return Object.assign({ "X-Test": "1" }, defaults || {}); }
    window.__driveTest = {
      showPreviewModal: showPreviewModal,
      closeDrivePreview: closeDrivePreview,
      actions: window.DriveArchiveActions,
      dialog: window.DriveArchiveDialog,
      api: window.DriveArchiveApi,
      ui: window.DriveArchiveUi
    };
  `;
  const fn = new Function(
    "window", "document", "URL", "navigator", "gbT", "formatFileSize", "openFile",
    "gbCopyText", "showNotification", "crypto", "TextDecoder", "setTimeout", "clearTimeout",
    "fetch", "Response", "API_BASE", "__state", "__notifications", "__loadedFolders", "Blob",
    source + prelude
  );
  fn(
    win, document, fakeURL, { clipboard: { writeText: async () => {} } }, gbT,
    formatFileSize, openFile, () => Promise.resolve(true), () => {},
    globalThis.crypto || {}, globalThis.TextDecoder, setTimeout, clearTimeout,
    fetch, globalThis.Response, "/api/files", state, notifications, loadedFolders, globalThis.Blob
  );
  function walkAll(predicate) { return all(body, predicate); }
  function byClass(className) {
    return walkAll(node => node.classList.contains(className));
  }
  function closeModal() {
    const modal = document.getElementById("preview-modal");
    if (modal) modal.remove();
  }
  return {
    window: win,
    document,
    body,
    state,
    notifications,
    loadedFolders,
    setFetch(handler) { fetchHandler = handler; },
    showPreviewModal: (...args) => win.__driveTest.showPreviewModal(...args),
    test: win.__driveTest,
    all,
    walkAll,
    byClass,
    closeModal,
    trigger: (node, name, event) => node.trigger(name, event)
  };
}

module.exports = { El, loadArchiveHarness };
