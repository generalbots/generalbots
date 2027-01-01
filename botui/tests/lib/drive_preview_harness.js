"use strict";

/* Minimal DOM harness for the #4661 Drive preview-card module tests. */

const fs = require("fs");
const path = require("path");

class El {
  constructor(tag) {
    this.tagName = String(tag).toUpperCase();
    this.children = [];
    this.parentNode = null;
    this.attributes = {};
    this.className = "";
    this._text = "";
    this._html = "";
    this.dataset = {};
    this.style = {};
    this.listeners = {};
    this.hidden = false;
    this.open = false;
    this.id = "";
    this.classList = {
      add: name => { this.className = (this.className + " " + name).trim(); },
      remove: name => { this.className = (" " + this.className + " ").replace(" " + name + " ", " ").trim(); },
      toggle: (name, force) => {
        const has = (" " + this.className + " ").includes(" " + name + " ");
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
  insertAdjacentHTML() {}
  addEventListener(name, fn) { (this.listeners[name] = this.listeners[name] || []).push(fn); }
  removeEventListener() {}
  focus() {}
  querySelector() { return null; }
  querySelectorAll() { return []; }
  get firstChild() { return this.children[0] || null; }
  get textContent() {
    if (!this.children.length) return this._text;
    return this.children.map(child => child.textContent).join(" ");
  }
  set textContent(value) { this._text = String(value); this.children = []; this._html = ""; }
  get innerHTML() { return this._html; }
  set innerHTML(value) { this._html = String(value); }
}

function loadPreviewHarness() {
  const root = path.join(__dirname, "..", "..", "..");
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
    "08_preview.js"
  ];
  const source = modules.map(name => fs.readFileSync(path.join(suite, name), "utf8")).join("\n");
  const body = new El("body");
  const document = {
    body,
    createElement: tag => new El(tag),
    addEventListener() {},
    removeEventListener() {},
    getElementById(id) {
      let found = null;
      const walk = el => {
        if (found) return;
        if (el.id === id) { found = el; return; }
        for (const child of el.children) walk(child);
      };
      walk(body);
      return found;
    },
    querySelector() { return null; },
    querySelectorAll() { return []; }
  };
  const opened = [];
  const window = {
    matchMedia: () => ({ matches: false }),
    GBPanes: null,
    GBArtifactClassification: null
  };
  const gbT = (key, fallback) => fallback || key;
  const openFile = (pathName, bucket) => { opened.push([pathName, bucket]); };
  const formatFileSize = n => (n ? n + " B" : "0 B");
  const fakeURL = {
    createObjectURL: () => "blob:drive-preview-test",
    revokeObjectURL: () => {}
  };
  const harness = `\nwindow.__driveTest = { showPreviewModal: showPreviewModal, showOfficePreviewModal: showOfficePreviewModal };`;
  const fn = new Function(
    "window", "document", "URL", "navigator", "gbT", "formatFileSize", "openFile",
    "gbCopyText", "showNotification", "crypto", "TextDecoder", "setTimeout", "clearTimeout",
    source + harness
  );
  fn(
    window, document, fakeURL, { clipboard: { writeText: async () => {} } }, gbT,
    formatFileSize, openFile, () => Promise.resolve(true), () => {},
    globalThis.crypto, globalThis.TextDecoder, setTimeout, clearTimeout
  );
  function walk(rootEl, visitor) {
    if (visitor(rootEl) === false) return;
    for (const child of rootEl.children) walk(child, visitor);
  }
  function all(rootEl, predicate) {
    const out = [];
    walk(rootEl, el => { if (predicate(el)) out.push(el); });
    return out;
  }
  function closeModal() {
    const modal = document.getElementById("preview-modal");
    if (modal) modal.remove();
  }
  return {
    body,
    window,
    opened,
    registry: window.DriveFormatRegistry,
    showPreviewModal: (...args) => window.__driveTest.showPreviewModal(...args),
    showOfficePreviewModal: (...args) => window.__driveTest.showOfficePreviewModal(...args),
    all,
    closeModal
  };
}

module.exports = { El, loadPreviewHarness };
