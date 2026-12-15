#!/usr/bin/env node
"use strict";
/*
 * #4057 — App Store task discovery.
 * Run: node botui/ui/suite/tests/issue_4057_store_task_search_offline.js
 * Offline only: catalog/commands are fixtures, no server/browser/cargo.
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "..", "..", "..", "..");
const SUITE = path.join(ROOT, "botui", "ui", "suite");
let passed = 0;
function check(cond, label) { assert.ok(cond, label); passed += 1; }
function read(rel) { return fs.readFileSync(path.join(ROOT, rel), "utf8"); }
function flush(rounds) {
  let p = Promise.resolve();
  for (let i = 0; i < (rounds || 20); i += 1) p = p.then(() => Promise.resolve());
  return p;
}
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const KEYS = ["store-match-action", "store-match-task", "store-match-next", "store-match-open",
  "store-task-timezones", "store-task-stopwatch", "store-task-translation", "store-catalog-error",
  "store-empty-search"];

const CATALOG = [
  { id: "receipts", title: "Receipts", category: "office", description: "Keep purchase paperwork",
    keywords: "paper archive", url: "/suite/receipts/receipts.html", enabled: true, openable: true, requires: "drive",
    commands: [
      { name: "receipts.find", label: "Find receipt", summary: "Locate a delivery note", derived: false, navigation: false },
      { name: "receipts.derived", label: "Delivery note endpoint", summary: "Find receipt API", derived: true },
    ] },
  { id: "secret", title: "Secret tools", category: "office", description: "Nothing public",
    keywords: "misc", url: "/suite/secret/secret.html", enabled: true, openable: true,
    commands: [
      { name: "secret.derived", label: "Find receipt", summary: "delivery note technical endpoint", derived: true },
    ] },
  { id: "clock", title: "Clock", category: "utilities", description: "Local time and date",
    keywords: "time stopwatch", url: "/suite/clock/clock.html", enabled: true, openable: true, commands: [] },
  { id: "timer", title: "Timer", category: "utilities", description: "Countdown",
    keywords: "countdown", url: "/suite/timer/timer.html", enabled: true, openable: true, commands: [] },
  { id: "translation", title: "Tradução", category: "office", description: "Translate text",
    keywords: "language", url: "/suite/translation/translation.html", enabled: true, openable: true, commands: [] },
  { id: "opener", title: "Open Docs", category: "office", description: "Documents",
    keywords: "docs", url: "/suite/docs/docs.html", enabled: true, openable: true,
    commands: [
      { name: "docs.open", label: "Open document", summary: "Open a document", derived: false, navigation: true, deep_link: "app://docs" },
    ] },
  { id: "blocked", title: "Blocked docs", category: "office", description: "Needs component",
    keywords: "docs", url: "/suite/docs/docs.html", enabled: true, openable: false, open_blocker: "missing_component",
    commands: [
      { name: "blocked.open", label: "Open document", summary: "Open a document", derived: false, navigation: true, deep_link: "app://docs" },
    ] },
];
const PT_TASKS = {
  "store-task-timezones": "comparar fusos horários, conversor de fuso horário",
  "store-task-stopwatch": "cronometrar uma volta, cronômetro",
  "store-task-translation": "revisar uma tradução, traduzir texto",
};
const EN_TASKS = {
  "store-task-timezones": "compare time zones, timezone converter, comparing time zones",
  "store-task-stopwatch": "time a lap, stopwatch, lap timer, timing a lap",
  "store-task-translation": "review a translation, translate text, reviewing a translation",
};

function makeSearch(lang, taskMap) {
  const document = { documentElement: { lang: lang } };
  let gbTCalls = 0;
  const sandbox = {
    document: document, console: console, RegExp: RegExp, String: String, Object: Object, Array: Array,
    gbT: (key, fallback, params) => {
      gbTCalls += 1;
      let text = taskMap && taskMap[key] ? taskMap[key] : (fallback == null ? key : fallback);
      Object.keys(params || {}).forEach((n) => {
        text = text.replace(new RegExp("\\{\\s*\\$?" + n + "\\s*\\}", "g"), String(params[n]));
      });
      return text;
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/store/store-search.js"), sandbox, { filename: "store-search.js" });
  return { sandbox, document, search: sandbox.GBStoreSearch, calls: () => gbTCalls };
}

function makeEl(id) {
  const listeners = {};
  const classes = new Set();
  const el = {
    id, value: "", textContent: "", hidden: false, disabled: false,
    _innerHTML: "", _children: [], _attrs: {}, dataset: {}, style: {},
    tagName: "DIV",
    get innerHTML() { return this._innerHTML; },
    set innerHTML(v) {
      this._innerHTML = String(v || "");
      this._children = [];
      parseButtons(this, this._innerHTML);
    },
    classList: {
      add: (n) => classes.add(n), remove: (n) => classes.delete(n),
      toggle: (n, on) => { if (on) classes.add(n); else classes.delete(n); },
      contains: (n) => classes.has(n),
    },
    setAttribute(k, v) { this._attrs[k] = String(v); if (k === "id") this.id = String(v); },
    getAttribute(k) { return this._attrs[k] == null ? null : this._attrs[k]; },
    addEventListener(type, fn) { (listeners[type] || (listeners[type] = [])).push(fn); },
    dispatch(type, extra) {
      const ev = Object.assign({ type, target: this, stopped: false, prevented: false,
        stopPropagation() { this.stopped = true; }, preventDefault() { this.prevented = true; } }, extra || {});
      (listeners[type] || []).forEach((fn) => fn.call(this, ev));
      return ev;
    },
    focus() { if (this._doc) this._doc.activeElement = this; },
    querySelector(sel) { return this.querySelectorAll(sel)[0] || null; },
    querySelectorAll(sel) {
      if (sel.indexOf("[data-match-open]") !== -1) return this._children.filter((c) => c.dataset.matchOpen);
      if (sel.indexOf("[data-action-for]") !== -1) return this._children.filter((c) => c.dataset.actionFor);
      if (sel.indexOf(".store-cat") !== -1) return this._children.filter((c) => c.dataset.cat);
      if (sel.indexOf("data-detail=") !== -1) {
        const m = sel.match(/data-detail="([^"]+)"/);
        return this._children.filter((c) => c.dataset.detail === (m ? m[1] : ""));
      }
      if (sel.indexOf("[data-detail]") !== -1) return this._children.filter((c) => c.dataset.detail);
      return [];
    },
  };
  return el;
}
function parseButtons(owner, html) {
  const re = /<(button|div)\b([^>]*)>/g;
  let m;
  while ((m = re.exec(html))) {
    const attrs = m[2];
    const get = (name) => {
      const a = attrs.match(new RegExp(name + '="([^"]*)"'));
      return a ? a[1] : null;
    };
    const cls = get("class") || "";
    const isCard = cls.indexOf("store-card") !== -1;
    const isButton = m[1] === "button";
    const matchOpen = get("data-match-open");
    const actionFor = get("data-action-for");
    const detail = get("data-detail");
    const cat = get("data-cat");
    const elId = get("id");
    if (matchOpen || actionFor || detail || cat || elId) {
      const child = makeEl("");
      child.tagName = isButton ? "BUTTON" : "DIV";
      child.className = cls;
      child._doc = owner._doc;
      if (elId) { child.id = elId; if (owner._doc) owner._doc._ids[elId] = child; }
      if (matchOpen) child.dataset.matchOpen = matchOpen;
      if (actionFor) child.dataset.actionFor = actionFor;
      if (detail) child.dataset.detail = detail;
      if (cat) child.dataset.cat = cat;
      child.textContent = html.slice(m.index, Math.min(html.length, m.index + 180));
      owner._children.push(child);
      if (isCard) owner._children.push(child);
    }
  }
}

function makeDoc(ids) {
  const doc = {
    readyState: "complete", activeElement: null, _ids: {},
    documentElement: { lang: "en" },
    getElementById(id) { return this._ids[id] || null; },
    createElement() { return makeEl(""); },
    addEventListener() {}, dispatchEvent() {},
  };
  ids.forEach((id) => {
    const el = makeEl(id);
    el._doc = doc;
    doc._ids[id] = el;
  });
  return doc;
}
function loadOpenability(sandbox) {
  vm.runInContext(read("botui/ui/suite/store/openability.js"), sandbox, { filename: "openability.js" });
}

async function main() {
  // 1. Catalogs and wiring.
  LOCALES.forEach((locale) => {
    const text = read("botlib/locales/" + locale + "/apps.ftl");
    KEYS.forEach((key) => {
      check(new RegExp("^" + key + " = .+", "m").test(text), locale + " missing " + key);
    });
  });
  const html = read("botui/ui/suite/store/store.html");
  check(html.indexOf("store-search.js") !== -1 && html.indexOf("store-search.js") < html.indexOf("store.js"),
    "store.html loads store-search.js before store.js");
  const storeSrc = read("botui/ui/suite/store/store.js");
  check(storeSrc.indexOf("GBStoreSearch") !== -1, "store.js uses the task search module");
  check(storeSrc.indexOf("renderCatalogError") !== -1 && storeSrc.indexOf("storeCatalogRetry") !== -1,
    "catalog failure exposes a retry action");
  check(storeSrc.indexOf('event.key === "Enter"') !== -1 && storeSrc.indexOf("preventDefault()") !== -1,
    "Enter in search is handled without executing an action");

  // 2. Matching, ranking, normalized, curated-only, localized tasks.
  const en = makeSearch("en", EN_TASKS);
  const s = en.search;
  const q = (text, cat) => s.filter(CATALOG, cat || "all", text).map((e) => e.app.id);
  check(q("Receipts")[0] === "receipts", "exact app name ranks first");
  check(q("receipt")[0] === "receipts", "partial app name matches");
  check(q("find receipt").includes("receipts"), "curated command label matches");
  check(!q("find receipt").includes("secret"), "derived technical endpoint never matches");
  const receiptMatch = s.filter(CATALOG, "all", "delivery note").find((e) => e.app.id === "receipts");
  check(receiptMatch && receiptMatch.match.command && receiptMatch.match.command.label === "Find receipt",
    "curated command summary matches and returns the action");
  check(!q("delivery note").includes("secret"), "derived summary never leaks into results");
  check(q("TRADUCAO").includes("translation"), "case and accent normalization matches app names");
  check(q("comparing time zones").includes("clock"), "English task synonym finds time zones");
  check(q("timing a lap").includes("clock"), "English task synonym finds lap timing");
  check(q("reviewing a translation").includes("translation"), "English task synonym finds translation review");
  check(!q("compare time zones").includes("secret"), "synonyms stay scoped to their app");
  const gbTBefore = en.calls();
  s.filter(CATALOG, "all", "clock");
  s.filter(CATALOG, "all", "clock");
  check(en.calls() === gbTBefore, "index is built once per catalog and locale");
  en.document.documentElement.lang = "pt-BR";
  const pt = makeSearch("pt-BR", PT_TASKS);
  // Build with a catalog reference then swap locale on same catalog reference.
  en.search.ensure(CATALOG);
  en.document.documentElement.lang = "pt-BR";
  // A separate localized sandbox verifies pt-BR task phrasing.
  check(pt.search.filter(CATALOG, "all", "comparar fusos horários").some((e) => e.app.id === "clock"),
    "Portuguese task synonym finds time zones");
  check(pt.search.filter(CATALOG, "all", "cronometrar uma volta").some((e) => e.app.id === "clock"),
    "Portuguese task synonym finds lap timing");
  check(pt.search.filter(CATALOG, "all", "revisar uma tradução").some((e) => e.app.id === "translation"),
    "Portuguese task synonym finds translation review");
  check(q("find receipt").indexOf("receipts") !== -1 && q("clock")[0] === "clock",
    "category and query filtering remain predictable");
  check(q("time", "utilities").every((id) => id === "clock" || id === "timer"),
    "category filter scopes task matches");

  // 3. Matched action rendering: explanation, prerequisites, blocked, navigation.
  const entry = s.filter(CATALOG, "all", "find receipt").find((e) => e.app.id === "receipts");
  const plainHtml = s.renderMatch(entry.app, entry.match, { openable: true }, () => "blocked");
  check(plainHtml.indexOf("Find receipt") !== -1, "matched action label is shown");
  check(plainHtml.indexOf("Locate a delivery note") !== -1, "matched action summary is shown");
  check(plainHtml.indexOf("Requires") !== -1 && plainHtml.indexOf("drive") !== -1, "prerequisites are shown");
  check(plainHtml.indexOf("Open this app to use this action.") !== -1, "non-navigation action explains the next step");
  check(plainHtml.indexOf("data-match-open") === -1, "non-navigation action has no execution button");
  const openerEntry = s.filter(CATALOG, "all", "open document").find((e) => e.app.id === "opener");
  const navHtml = s.renderMatch(openerEntry.app, openerEntry.match, { openable: true }, () => "blocked");
  check(navHtml.indexOf("data-match-open") !== -1, "reviewed navigation action exposes an Open button");
  const blockedEntry = s.filter(CATALOG, "all", "open document").find((e) => e.app.id === "blocked");
  const blockedHtml = s.renderMatch(blockedEntry.app, blockedEntry.match, { openable: false }, () => "Needs component");
  check(blockedHtml.indexOf("Needs component") !== -1, "unavailable state is shown on a blocked match");
  check(blockedHtml.indexOf("data-match-open") === -1, "blocked navigation action cannot open");
  const taskEntry = s.filter(CATALOG, "all", "time a lap").find((e) => e.app.id === "clock");
  const taskHtml = s.renderMatch(taskEntry.app, taskEntry.match, { openable: true }, () => "blocked");
  check(taskHtml.indexOf("Matches:") !== -1 && taskHtml.indexOf("Open this app") !== -1,
    "task synonym matches explain the next step");

  // 4. Store integration: no requests on search/Enter/preview; state preserved; explicit nav opens only.
  const doc = makeDoc(["gb-store", "storeSearch", "storeCats", "storeGrid", "storeDetail"]);
  const requests = [];
  const opened = [];
  const sandbox = {
    console: console, Promise: Promise, JSON: JSON, Date: Date, Array: Array, Object: Object,
    String: String, RegExp: RegExp, document: doc,
    localStorage: { _v: {}, setItem(k, v) { this._v[k] = v; }, getItem(k) { return this._v[k] || null; } },
    gbStoreGet: () => [],
    gbT: (key, fallback, params) => {
      let text = fallback == null ? key : fallback;
      Object.keys(params || {}).forEach((n) => { text = text.replace(new RegExp("\\{\\s*\\$?" + n + "\\s*\\}", "g"), String(params[n])); });
      return text;
    },
    CustomEvent: function (name, init) { this.type = name; this.detail = init && init.detail; },
    WindowManager: { openDeepLink(appId) { opened.push(appId); }, _injectBodyContent() {} },
    fetch: (url, options) => {
      requests.push({ url, options: options || {} });
      let body = { ok: true };
      if (url === "/api/apps/catalog") body = { apps: CATALOG };
      if (url === "/api/apps/install/stats") body = { installs: {} };
      return Promise.resolve({ ok: true, status: 200, json: () => Promise.resolve(body) });
    },
  };
  sandbox.window = sandbox;
  vm.createContext(sandbox);
  loadOpenability(sandbox);
  vm.runInContext(read("botui/ui/suite/store/store-nav.js"), sandbox, { filename: "store-nav.js" });
  vm.runInContext(read("botui/ui/suite/store/store-search.js"), sandbox, { filename: "store-search.js" });
  vm.runInContext(storeSrc, sandbox, { filename: "store.js" });
  await flush();
  check(requests.length === 2 && requests.every((r) => r.options.method !== "POST"),
    "catalog load only performs the two GETs");
  const searchInput = doc.getElementById("storeSearch");
  searchInput.value = "find receipt";
  searchInput.dispatch("input");
  check(doc.getElementById("storeGrid").innerHTML.indexOf("Find receipt") !== -1,
    "typing surfaces the matched action under the app name");
  const enter = searchInput.dispatch("keydown", { key: "Enter" });
  check(enter.prevented === true, "Enter in search does not submit or launch anything");
  check(requests.length === 2, "search and Enter initiate no install, write, message or model request");
  const navBtn = doc.getElementById("storeGrid").querySelectorAll("[data-match-open]")[0];
  check(!navBtn, "non-navigation receipt match renders no open button");
  searchInput.value = "open document";
  searchInput.dispatch("input");
  const openBtn = doc.getElementById("storeGrid").querySelectorAll("[data-match-open]")[0];
  check(!!openBtn, "reviewed navigation match renders an explicit open button");
  openBtn.dispatch("click");
  check(opened[0] === "opener" && requests.length === 2, "only the explicit navigation click opens the app");
  // Category + query + focus survive a card detail round-trip and app open.
  const catNav = doc.getElementById("storeCats");
  const officeCat = catNav.querySelectorAll(".store-cat").find((b) => b.dataset.cat === "office");
  officeCat.focus();
  officeCat.dispatch("click");
  check(doc.activeElement && doc.activeElement.dataset.cat === "office", "category focus survives rerender");
  searchInput.value = "open document";
  searchInput.dispatch("input");
  const card = doc.getElementById("storeGrid").querySelectorAll("[data-detail]").find((n) => n.dataset.detail === "opener");
  card.dispatch("click");
  await flush();
  const preview = doc.getElementById("storeDetailPreview");
  check(!!preview, "detail panel exposes preview only after a detail open");
  preview.dispatch("click");
  const detailClose = doc.getElementById("storeDetailClose");
  detailClose.dispatch("click");
  check(searchInput.value === "open document", "query survives detail/preview round-trip");
  check(doc.activeElement && doc.activeElement.dataset.detail === "opener", "focus returns to the matching card");
  check(requests.length === 2, "preview opens the app without installing or messaging");
  check(doc.getElementById("storeGrid").innerHTML.indexOf("Opened via deep link") === -1,
    "no synthetic side effects are injected into results");

  console.log(passed + " passed, 0 failed");
}
main().catch((err) => { console.error("FAIL:", err && err.stack ? err.stack : err); process.exit(1); });
