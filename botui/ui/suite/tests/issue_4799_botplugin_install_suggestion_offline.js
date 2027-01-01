#!/usr/bin/env node
"use strict";

/*
 * #4799 — BotPlugin install suggestion for Docs/Sheets/Slides clipboard shortcuts.
 * Offline VM + source contracts. Run:
 * node botui/ui/suite/tests/issue_4799_botplugin_install_suggestion_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const BRIDGE_REL = "botui/ui/suite/js/botplugin-bridge.js";
const BRIDGE = read(BRIDGE_REL);
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
function parseFtl(text) {
  const map = {};
  text.split(/\r?\n/).forEach((line) => {
    if (!line.trim() || line.trim().startsWith("#")) return;
    const at = line.indexOf("=");
    if (at < 0) return;
    map[line.slice(0, at).trim()] = line.slice(at + 1).trim();
  });
  return map;
}
const catalog = {};
for (const locale of LOCALES) {
  const rel = `botlib/locales/${locale}/botplugin-suggest.ftl`;
  assert.ok(fs.existsSync(path.join(ROOT, rel)), `missing locale file ${rel}`);
  catalog[locale] = parseFtl(read(rel));
}
const keys = Object.keys(catalog.en).sort();
assert.deepStrictEqual(keys, [
  "botplugin-suggest-body", "botplugin-suggest-brave",
  "botplugin-suggest-dismiss", "botplugin-suggest-firefox",
  "botplugin-suggest-region", "botplugin-suggest-title"
]);
for (const locale of LOCALES) {
  assert.deepStrictEqual(Object.keys(catalog[locale]).sort(), keys, `keys for ${locale}`);
  for (const key of keys) assert.ok(catalog[locale][key], `${locale}:${key} is blank`);
}
assert.notStrictEqual(catalog["pt-BR"]["botplugin-suggest-title"], catalog.en["botplugin-suggest-title"]);
assert.ok(BRIDGE.includes("Install for Firefox"), "bridge has English fallbacks");
for (const key of keys) assert.ok(BRIDGE.includes(key), `bridge references ${key}`);
for (const rel of [
  BRIDGE_REL,
  "botui/ui/suite/slides/modules/03a_clipboard_suggest.js"
]) {
  assert.ok(read(rel).replace(/\n$/, "").split("\n").length < 450, `${rel} is under 450 lines`);
}
for (const rel of [
  "botui/ui/suite/docs/modules/03_editor.js",
  "botui/ui/suite/sheet/js/modules-sheet-advanced/05_clipboard.js"
]) {
  const limit = rel.indexOf("05_clipboard.js") !== -1 ? 480 : 450;
  assert.ok(read(rel).replace(/\n$/, "").split("\n").length < limit, `${rel} is under ${limit} lines`);
}
assert.ok(!/preventDefault|stopPropagation|stopImmediatePropagation/.test(BRIDGE), "bridge never cancels native events");
assert.ok(!/navigator\.clipboard|clipboardData|readText\(/.test(BRIDGE), "bridge never reads the clipboard");
assert.ok(!/localStorage\.(setItem|getItem)\([^)]*(token|secret|credential|password)/i.test(BRIDGE), "no stored credentials");
for (const pattern of [/data-gb-botplugin/, /GB_BOTPLUGIN_READY/, /event\.origin !== expected/,
  /event\.source !== win/, /@media print/, /:focus-visible/, /--id-accent/]) {
  assert.match(BRIDGE, pattern);
}
assert.ok(!/(background|color|border):#[0-9a-f]{3,8}/i.test(BRIDGE), "bridge uses identity tokens");
const readme = read("botplugin/README.md");
for (const url of ["general-bots-botplugin-firefox.xpi", "general-bots-botplugin-brave.zip"]) {
  assert.ok(readme.includes(url), `README links ${url}`);
  assert.ok(BRIDGE.includes(url), `bridge links ${url}`);
}
const checks = [
  ["docs.html", "botui/ui/suite/docs/docs.html", "botui/ui/suite/docs/modules/03_editor.js",
    "03_editor.js", /GBBotPlugin\.onClipboardShortcut\(event, \{ app: "docs", surface: article \}\)/],
  ["sheet.html", "botui/ui/suite/sheet/sheet.html", "botui/ui/suite/sheet/js/modules-sheet-advanced/05_clipboard.js",
    "05_clipboard.js", /GBBotPlugin\.onClipboardShortcut\(e, \{ app: "sheets"/],
  ["slides.html", "botui/ui/suite/slides/slides.html", "botui/ui/suite/slides/modules/03a_clipboard_suggest.js",
    "03a_clipboard_suggest.js", /onClipboardShortcut\(event, \{ app: "slides"/]
];
for (const [label, htmlRel, jsRel, jsName, pattern] of checks) {
  const html = read(htmlRel);
  const bridgeAt = html.indexOf("/suite/js/botplugin-bridge.js");
  const jsAt = html.indexOf(jsName);
  assert.ok(bridgeAt >= 0, `${label} loads botplugin-bridge.js`);
  assert.ok(jsAt > bridgeAt, `${label} loads bridge before ${jsName}`);
  const jsSource = read(jsRel);
  assert.match(jsSource, pattern, `${jsName} calls the shared bridge`);
  const callLine = jsSource.split("\n").find((line) => line.includes("onClipboardShortcut")) || "";
  assert.ok(callLine && !/preventDefault/.test(callLine), `${jsName} suggestion call does not preventDefault`);
  if (jsName.startsWith("03a_")) assert.ok(!/preventDefault/.test(jsSource));
}
// Minimal DOM/storage/window harness for the bridge VM.
class Storage {
  constructor() { this.data = {}; }
  getItem(key) { return Object.prototype.hasOwnProperty.call(this.data, key) ? this.data[key] : null; }
  setItem(key, value) { this.data[key] = String(value); }
  removeItem(key) { delete this.data[key]; }
}
function parseSelector(part) {
  part = part.trim();
  if (!part) return null;
  const conds = [];
  let rest = part.replace(/\[([^\]]+)\]/g, (_, body) => {
    const m = /^([^\s=]+)(?:=['"]?([^'"]*)['"]?)?$/.exec(body.trim());
    conds.push({ name: m ? m[1] : body.trim(), value: m && m[2] !== undefined ? m[2] : null });
    return "";
  });
  let id = "";
  let cls = "";
  if (rest.includes("#")) {
    const m = /#([\w-]+)/.exec(rest);
    if (m) { id = m[1]; rest = rest.replace(m[0], ""); }
  }
  if (rest.includes(".")) {
    const m = /\.([\w-]+)/.exec(rest);
    if (m) { cls = m[1]; rest = rest.replace(m[0], ""); }
  }
  return { tag: rest.trim().toUpperCase(), id, cls, conds };
}
function matchesPart(el, part) {
  const sel = parseSelector(part);
  if (!sel || !el || el.nodeType !== 1) return false;
  if (sel.tag && el.tagName !== sel.tag) return false;
  if (sel.id && el.id !== sel.id) return false;
  if (sel.cls && !el.classList.contains(sel.cls)) return false;
  for (const cond of sel.conds) {
    const value = el.getAttribute(cond.name);
    if (value === null) return false;
    if (cond.value !== null && value !== cond.value) return false;
  }
  return true;
}
class El {
  constructor(tag, doc) {
    this.nodeType = 1;
    this.tagName = String(tag).toUpperCase();
    this.ownerDocument = doc;
    this.attributes = {};
    this.children = [];
    this.parentNode = null;
    this.id = "";
    this.className = "";
    this._text = "";
    this.style = {};
    this.hidden = false;
    this._listeners = {};
    const self = this;
    this.classList = {
      contains: (name) => (" " + self.className + " ").split(/\s+/).includes(name),
      add: (name) => { if (!this.classList.contains(name)) self.className = (self.className + " " + name).trim(); },
      remove: (name) => { self.className = (" " + self.className + " ").replace(" " + name + " ", " ").trim(); }
    };
  }
  set textContent(value) { this._text = String(value); }
  get textContent() { return this._text; }
  setAttribute(name, value) {
    this.attributes[name] = String(value);
    if (name === "id") this.id = String(value);
    if (name === "class") this.className = String(value);
  }
  getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attributes, name) ? this.attributes[name] : null; }
  appendChild(child) {
    if (child.parentNode) child.parentNode.removeChild(child);
    child.parentNode = this;
    this.children.push(child);
    this.ownerDocument._register(child);
    return child;
  }
  removeChild(child) {
    const at = this.children.indexOf(child);
    if (at >= 0) this.children.splice(at, 1);
    child.parentNode = null;
    this.ownerDocument._unregister(child);
    return child;
  }
  remove() { if (this.parentNode) this.parentNode.removeChild(this); }
  contains(node) {
    if (node === this) return true;
    return this.children.some((child) => child.contains(node));
  }
  addEventListener(type, fn) {
    this._listeners[type] = this._listeners[type] || [];
    this._listeners[type].push(fn);
  }
  fire(type, event) { (this._listeners[type] || []).slice().forEach((fn) => fn(event)); }
  closest(selector) {
    const parts = String(selector).split(",");
    let node = this;
    while (node && node.nodeType === 1) {
      if (parts.some((part) => matchesPart(node, part))) return node;
      node = node.parentNode;
    }
    return null;
  }
  findAll(out) {
    out.push(this);
    this.children.forEach((child) => child.findAll(out));
    return out;
  }
}
function makeEnv(opts) {
  opts = opts || {};
  const doc = {
    _ids: {}, _all: [], _dialogsListener: null,
    createElement: (tag) => new El(tag, doc),
    getElementById: (id) => doc._ids[id] || null,
    addEventListener() {}, removeEventListener() {},
    querySelector: (sel) => doc.querySelectorAll(sel)[0] || null,
    querySelectorAll: (sel) => {
      const parts = String(sel).split(",");
      const all = [];
      doc.documentElement.findAll(all);
      return all.filter((el) => parts.some((part) => {
        const p = part.trim();
        if (p === "dialog[open]") return el.tagName === "DIALOG" && el.getAttribute("open") !== null;
        return matchesPart(el, p);
      }));
    },
    _register(node) {
      if (node.nodeType !== 1) return;
      if (!doc._all.includes(node)) doc._all.push(node);
      if (node.id) doc._ids[node.id] = node;
      node.children.forEach((child) => doc._register(child));
    },
    _unregister(node) {
      if (node.nodeType !== 1) return;
      doc._all = doc._all.filter((el) => el !== node);
      if (node.id && doc._ids[node.id] === node) delete doc._ids[node.id];
      node.children.forEach((child) => doc._unregister(child));
    }
  };
  doc.documentElement = new El("html", doc);
  doc.head = new El("head", doc);
  doc.body = new El("body", doc);
  doc.documentElement.appendChild(doc.head);
  doc.documentElement.appendChild(doc.body);
  doc._register(doc.documentElement);
  const local = opts.localStorage || new Storage();
  const session = opts.sessionStorage || new Storage();
  const locale = opts.locale || "en";
  const listeners = {};
  const pings = [];
  const win = {
    location: { origin: opts.origin || "http://localhost:3000" },
    localStorage: local, sessionStorage: session, document: doc,
    gbT: (key, fallback) => catalog[locale][key] || fallback,
    addEventListener(type, fn) {
      listeners[type] = listeners[type] || [];
      listeners[type].push(fn);
    },
    postMessage(data, targetOrigin) { pings.push({ data, targetOrigin }); },
    matchMedia: opts.matchMedia || (() => ({ matches: false })),
    fireMessage(data, origin, source) {
      (listeners.message || []).forEach((fn) => fn({ data, origin, source }));
    },
    pings, local, session
  };
  win.window = win;
  win.self = win;
  win.top = opts.top || win;
  if (opts.GBKeyboard) win.GBKeyboard = opts.GBKeyboard;
  if (opts.GBInputMode) win.GBInputMode = opts.GBInputMode;
  const ctx = vm.createContext({
    window: win, document: doc, console, Object, Array, String, Number, Boolean,
    RegExp, JSON, Date, setTimeout, clearTimeout
  });
  vm.runInContext(BRIDGE, ctx, { filename: "botplugin-bridge.js" });
  return { win, doc, api: win.GBBotPlugin };
}
function makeSurface(doc, app) {
  const root = doc.createElement("div");
  root.setAttribute("data-gb-app", app);
  root.id = app === "docs" ? "docs-app" : (app === "sheets" ? "sheet-app" : "slides-app");
  root.setAttribute("id", root.id);
  doc.body.appendChild(root);
  const target = doc.createElement(app === "docs" ? "article" : "div");
  if (app === "docs") target.setAttribute("contenteditable", "true");
  root.appendChild(target);
  return { root, target };
}
function keyEvent(target, key, mod) {
  return {
    target, key, ctrlKey: mod !== "meta", metaKey: mod === "meta",
    _prevented: 0, _stopped: 0,
    preventDefault() { this._prevented += 1; },
    stopPropagation() { this._stopped += 1; }
  };
}
function findBox(doc) { return doc.getElementById("gb-botplugin-suggest"); }
function byClass(root, cls) {
  const all = [];
  root.findAll(all);
  return all.filter((el) => el.classList.contains(cls));
}
// No extension: each app shows once, without cancelling the native event.
for (const app of ["docs", "sheets", "slides"]) {
  const env = makeEnv({ locale: app === "docs" ? "en" : "pt-BR" });
  const surface = makeSurface(env.doc, app);
  const event = keyEvent(surface.target, app === "docs" ? "c" : (app === "sheets" ? "x" : "v"),
    app === "slides" ? "meta" : "ctrl");
  assert.strictEqual(env.api.isPresent(), false);
  assert.strictEqual(env.api.onClipboardShortcut(event, { app, surface: surface.root }), true, `${app} shows`);
  assert.strictEqual(event._prevented, 0, `${app} does not preventDefault`);
  assert.strictEqual(event._stopped, 0, `${app} does not stopPropagation`);
  const box = findBox(env.doc);
  assert.ok(box, `${app} renders the suggestion`);
  assert.strictEqual(box.getAttribute("role"), "status");
  assert.strictEqual(box.getAttribute("aria-live"), "polite");
  assert.strictEqual(byClass(box, "gb-botplugin-suggest-title")[0].textContent,
    catalog[app === "docs" ? "en" : "pt-BR"]["botplugin-suggest-title"]);
  const links = byClass(box, "gb-botplugin-suggest-link");
  assert.strictEqual(links.length, 2);
  assert.strictEqual(links[0].getAttribute("href"), env.api.installUrls.firefox);
  assert.strictEqual(links[1].getAttribute("href"), env.api.installUrls.brave);
  assert.strictEqual(links[0].getAttribute("rel"), "noopener noreferrer");
  assert.strictEqual(links[0].getAttribute("target"), "_blank");
  const dismissBtn = byClass(box, "gb-botplugin-suggest-dismiss")[0];
  assert.ok(dismissBtn.getAttribute("aria-label"), "dismiss button is labelled");
  assert.strictEqual(env.win.pings[0].data.type, "GB_BOTPLUGIN_PING");
  assert.strictEqual(env.win.pings[0].targetOrigin, "http://localhost:3000");
  const second = keyEvent(surface.target, "v", "ctrl");
  assert.strictEqual(env.api.onClipboardShortcut(second, { app, surface: surface.root }), false);
  assert.strictEqual(byClass(env.doc.body, "gb-botplugin-suggest").length, 1, "shown once");
  assert.strictEqual(env.api.isShown(), true);
}
// Dismissal persists in localStorage; same-session non-dismissed suppresses reload.
{
  const local = new Storage();
  const first = makeEnv({ localStorage: local });
  const s = makeSurface(first.doc, "docs");
  assert.strictEqual(first.api.onClipboardShortcut(keyEvent(s.target, "c", "ctrl"),
    { app: "docs", surface: s.root }), true);
  const box = findBox(first.doc);
  byClass(box, "gb-botplugin-suggest-dismiss")[0].fire("click", {});
  assert.strictEqual(findBox(first.doc), null, "dismiss removes the box");
  assert.strictEqual(local.getItem(first.api.storageKey), "1");
  const reload = makeEnv({ localStorage: local });
  const s2 = makeSurface(reload.doc, "docs");
  assert.strictEqual(reload.api.isDismissed(), true);
  assert.strictEqual(reload.api.onClipboardShortcut(keyEvent(s2.target, "v", "ctrl"),
    { app: "docs", surface: s2.root }), false);
  assert.strictEqual(findBox(reload.doc), null);
  const session = new Storage();
  const once = makeEnv({ localStorage: new Storage(), sessionStorage: session });
  const s3 = makeSurface(once.doc, "docs");
  assert.strictEqual(once.api.onClipboardShortcut(keyEvent(s3.target, "x", "ctrl"),
    { app: "docs", surface: s3.root }), true);
  const sameSession = makeEnv({ localStorage: new Storage(), sessionStorage: session });
  const s4 = makeSurface(sameSession.doc, "docs");
  assert.strictEqual(sameSession.api.onClipboardShortcut(keyEvent(s4.target, "c", "ctrl"),
    { app: "docs", surface: s4.root }), false);
  assert.strictEqual(findBox(sameSession.doc), null);
}
// Extension markers and handshake suppress the suggestion.
{
  const env = makeEnv({});
  env.doc.documentElement.setAttribute("data-gb-botplugin", "present");
  assert.strictEqual(env.api.isPresent(), true);
  const s = makeSurface(env.doc, "docs");
  assert.strictEqual(env.api.onClipboardShortcut(keyEvent(s.target, "c", "ctrl"),
    { app: "docs", surface: s.root }), false);
}
{
  const env = makeEnv({});
  const meta = env.doc.createElement("meta");
  meta.setAttribute("name", "gb-botplugin");
  meta.setAttribute("content", "present");
  env.doc.head.appendChild(meta);
  assert.strictEqual(env.api.isPresent(), true);
  const surf = makeSurface(env.doc, "sheets");
  assert.strictEqual(env.api.onClipboardShortcut(keyEvent(surf.target, "c", "ctrl"),
    { app: "sheets", surface: surf.root }), false);
}
{
  const env = makeEnv({});
  const s = makeSurface(env.doc, "docs");
  assert.strictEqual(env.api.onClipboardShortcut(keyEvent(s.target, "c", "ctrl"),
    { app: "docs", surface: s.root }), true);
  assert.ok(findBox(env.doc));
  env.win.fireMessage({ type: "GB_BOTPLUGIN_READY" }, "https://evil.example", env.win);
  assert.strictEqual(env.api.isPresent(), false, "cross-origin ready ignored");
  env.win.fireMessage({ type: "GB_BOTPLUGIN_READY" }, "http://localhost:3000", {});
  assert.strictEqual(env.api.isPresent(), false, "wrong source ignored");
  env.win.fireMessage({ type: "OTHER" }, "http://localhost:3000", env.win);
  assert.strictEqual(env.api.isPresent(), false, "other messages ignored");
  env.win.fireMessage({ type: "GB_BOTPLUGIN_READY", version: 1 }, "http://localhost:3000", env.win);
  assert.strictEqual(env.api.isPresent(), true);
  assert.strictEqual(findBox(env.doc), null, "handshake clears a visible hint");
}
// GBKeyboard precedence: IME, modal dialog, commandAllowed, unrelated fields.
{
  const env = makeEnv({ GBKeyboard: {
    isComposing: (e) => e.composing === true,
    topDialog: () => null,
    commandAllowed: (e) => e.kbAllowed !== false
  } });
  const s = makeSurface(env.doc, "docs");
  const opts = { app: "docs", surface: s.root };
  assert.strictEqual(env.api.onClipboardShortcut(Object.assign(keyEvent(s.target, "c", "ctrl"), {
    composing: true }), opts), false);
  assert.strictEqual(env.api.onClipboardShortcut(Object.assign(keyEvent(s.target, "c", "ctrl"), {
    kbAllowed: false }), opts), false);
  assert.strictEqual(env.api.isShown(), false, "excluded keys do not burn the one-time slot");
  assert.strictEqual(env.api.onClipboardShortcut(Object.assign(keyEvent(s.target, "c", "ctrl"), {
    keyCode: 229 }), opts), false);
  const outside = env.doc.createElement("input");
  env.doc.body.appendChild(outside);
  assert.strictEqual(env.api.onClipboardShortcut(keyEvent(outside, "v", "ctrl"), opts), false);
  assert.strictEqual(env.api.onClipboardShortcut(keyEvent(s.target, "v", "ctrl"), opts), true);
}
{
  const env = makeEnv({ GBKeyboard: { isComposing: () => false, topDialog: () => ({ id: "modal" }) } });
  const s = makeSurface(env.doc, "sheets");
  assert.strictEqual(env.api.onClipboardShortcut(keyEvent(s.target, "x", "ctrl"),
    { app: "sheets", surface: s.root }), false);
}
{
  const env = makeEnv({});
  const dialog = env.doc.createElement("div");
  dialog.setAttribute("role", "dialog");
  dialog.setAttribute("aria-modal", "true");
  env.doc.body.appendChild(dialog);
  const s = makeSurface(env.doc, "slides");
  assert.strictEqual(env.api.onClipboardShortcut(keyEvent(s.target, "c", "meta"),
    { app: "slides", surface: s.root }), false);
}
// Presenter/print/embed views never render the hint.
const exclusions = [
  ["docs-presenting", (env) => { env.doc.body.classList.add("docs-presenting"); }],
  ["slides-input-mode", (env) => { env.win.GBInputMode = { isActive: (n) => n === "slides-present" }; }],
  ["print-media", (env) => { env.win.matchMedia = (q) => ({ matches: q === "print" }); }],
  ["embedded-frame", (env) => { env.win.top = {}; }],
  ["presenter-root", (env) => {
    const p = env.doc.createElement("div");
    p.setAttribute("id", "sd-presenter-mode");
    p.id = "sd-presenter-mode";
    env.doc.body.appendChild(p);
  }]
];
for (const [name, setup] of exclusions) {
  const env = makeEnv({});
  setup(env);
  const s = makeSurface(env.doc, "slides");
  assert.strictEqual(env.api.onClipboardShortcut(keyEvent(s.target, "v", "ctrl"),
    { app: "slides", surface: s.root }), false, `${name} excludes suggestion`);
  assert.strictEqual(findBox(env.doc), null, `${name} renders no box`);
  assert.strictEqual(env.api.isShown(), false, `${name} does not consume the session slot`);
}
console.log("issue 4799 BotPlugin install suggestion offline: PASS");
