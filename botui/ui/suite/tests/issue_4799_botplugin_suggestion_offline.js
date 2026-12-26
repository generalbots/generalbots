#!/usr/bin/env node
"use strict";
// #4799 synthetic DOM and event contract: not a live editor UAT.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const root = path.resolve(__dirname, "../../../..");
const read = file => fs.readFileSync(path.join(root, file), "utf8");
const testPath = "botui/ui/suite/js/botplugin-bridge.js";
assert.ok(fs.existsSync(path.join(root, testPath)), "shared install hint module must exist");
const js = read(testPath);
const flags = () => new Map();
function storage(values) {
  return { getItem(k) { return values.get(k) || null; }, setItem(k,v) { values.set(k,v); } };
}
function node(tag, select = []) {
  const n = {
    tagName: tag.toUpperCase(), children: [], attrs: new Map(), select,
    isConnected: true, hidden: false, style: {},
    appendChild(c) { c.parentNode = this; this.children.push(c); },
    remove() { this.isConnected = false; if (this.parentNode) this.parentNode.children = this.parentNode.children.filter(c => c !== this); },
    setAttribute(k,v) { this.attrs.set(k,v); },
    getAttribute(k) { return this.attrs.has(k) ? this.attrs.get(k) : null; },
    addEventListener(k, fn) { this[k] = fn; },
    closest(s) { return this.select.includes(s) ? this : null; },
    focus() { throw Error("the hint must not steal focus"); }
  };
  return n;
}
function fixture(app, opts = {}) {
  const routes = { docs:"docs/docs.html", sheet:"sheet/sheet.html", slides:"slides/slides.html" };
  const url = opts.url || "http://localhost:3000/suite/" + routes[app];
  const selectors = { docs:"[data-gb-app='docs'] article[contenteditable='true']", sheet:"[data-gb-app='sheets'] .virtual-grid", slides:"[data-gb-app='slides'] .sl-canvas" };
  const body = node("body");
  const el = node(app === "docs" ? "article" : "div", [selectors[app]]);
  const html = node("html");
  if (opts.present) html.setAttribute("data-gb-botplugin", "present");
  let presenceChanged;
  const local = opts.local || flags(), session = opts.session || flags();
  const head = node("head");
  const dialog = node("dialog");
  if (opts.hiddenPresenter) dialog.style.display = "none";
  const doc = {
    body, head, documentElement: html, readyState: opts.readyState || "complete",
    createElement: node,
    getElementById: k => k === "sd-presenter-mode" && (opts.presenter || opts.hiddenPresenter) ? dialog : null,
    querySelector: s => (opts.meta && s.startsWith("meta[")) || (opts.docsPresent && s === "body.docs-presenting") ? node("meta") : null,
    querySelectorAll: () => opts.modal ? [dialog] : [],
    get activeElement() { throw Error("do not read document focus or content"); }
  };
  const location = new URL(url);
  const context = vm.createContext({
    URL, document: doc, location, sessionStorage: storage(session), localStorage: storage(local),
    GBKeyboard: { commandAllowed: () => !opts.blocked },
    gbT: (k, fallback) => "[i18n]" + fallback,
    matchMedia: () => ({ matches: !!opts.print }),
    MutationObserver: class { constructor(callback) { presenceChanged = callback; } observe(el, opts) {} }
  });
  context.window = context;
  context.top = opts.frame ? {} : context;
  Object.defineProperty(context, "navigator", {get(){throw Error("clipboard access");}});
  Object.defineProperty(context, "fetch", {get(){throw Error("network access");}});
  vm.runInContext(js, context);
  let before = 0;
  const press = (key, extra = {}) => context.GBBotPluginBridge.consider(Object.assign({
    key, ctrlKey: true, metaKey: false, isTrusted: true, target: el,
    preventDefault() { before++; }, stopPropagation() { before++; }
  }, extra), app);
  return { context, el, html, press, body, local, session, before: () => before, presenceChanged };
}
for (const app of ["docs","sheet","slides"]) {
  for (const key of ["c","v","x"]) {
    const f = fixture(app);
    assert.equal(f.press(key), true, app + " Ctrl+" + key);
    assert.equal(f.before(), 0);
    assert.equal(f.body.children.length, 1);
    assert.equal(f.press(key), false);
    assert.equal(f.body.children.length, 1);
    const banner = f.body.children[0];
    assert.ok(banner.children.some(n => n.getAttribute("role") === "status" && n.getAttribute("aria-live") === "polite"));
    const links = banner.children.flatMap(n => n.children).filter(n => n.tagName === "A");
    assert.equal(links.length, 2);
    for (const link of links) {
      assert.ok(link.href.startsWith("https://github.com/generalbots/generalbots/releases/download/botplugin-latest/"));
      assert.equal(link.rel, "noopener noreferrer");
    }
    const dismiss = banner.children.flatMap(n => n.children).find(n => n.tagName === "BUTTON");
    dismiss.click();
    assert.equal(f.body.children.length, 0);
    const afterReload = fixture(app, { local: f.local, session: flags() });
    assert.equal(afterReload.press("v"), false);
  }
  const f = fixture(app);
  assert.equal(f.press("c", { ctrlKey:false, metaKey:true }), true);
  const sameSession = fixture(app, { session:f.session });
  assert.equal(sameSession.press("x"), false);
  for (const options of [{present:true},{meta:true},{blocked:true},{frame:true},{presenter:true},{docsPresent:true},{print:true},{modal:true},
    {readyState:"loading"},{url:"http://localhost:3000/default"},
    {url:"http://localhost:3000/suite/" + app + "/shared.html"}]) {
    const p = fixture(app, options);
    assert.equal(p.press("c"), false, app + JSON.stringify(options));
    assert.equal(p.body.children.length, 0);
  }
  const h = fixture(app, { hiddenPresenter:true });
  assert.equal(h.press("c"), true, "closed presenter must not prevent the prompt");
  h.html.setAttribute("data-gb-botplugin", "present");
  h.presenceChanged();
  assert.equal(h.body.children.length, 0, "late extension marker removes the hint");
  const p = fixture(app);
  for (const event of [
    { isComposing:true }, { keyCode:229 }, { isTrusted:false }, { repeat:true },
    { altKey:true }, { shiftKey:true }, { ctrlKey:false }, { target:node("input") }
  ]) assert.equal(p.press("c", event), false, app + JSON.stringify(event));
  for (const key of ["s","a","z","f","Enter"]) assert.equal(p.press(key), false);
  assert.equal(p.before(), 0);
}
for (const locale of ["en","it","ru","pt-BR","es","fr","de","ja","ko","zh-CN"]) {
  const f = read("botlib/locales/" + locale + "/office-botplugin.ftl");
  for (const key of ["office-botplugin-suggest","office-botplugin-firefox","office-botplugin-brave","office-botplugin-dismiss"]) {
    assert.match(f, new RegExp("^" + key + " = .+", "m"), locale + " " + key);
  }
}
for (const app of ["docs","sheet","slides"]) {
  assert.ok(read("botui/ui/suite/" + app + "/" + app + ".html").includes("/suite/js/botplugin-bridge.js"));
}
console.log("issue 4799 install hint contracts: PASS");
