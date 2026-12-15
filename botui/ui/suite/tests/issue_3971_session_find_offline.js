#!/usr/bin/env node
"use strict";

/*
 * #3971 — Virtual Desktop: find and distinguish two similarly named sessions
 * before resuming them. Runs the committed rail/find modules against a fake
 * DOM and pins: one Find field with Current/Saved groups, a Running filter,
 * a device-local label that never renames the machine, last-used, explicit
 * resume, End outside the search flow, focus persistence, 10 catalogs, CSS.
 *
 * Run: node botui/ui/suite/tests/issue_3971_session_find_offline.js
 */
const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
const NEW_KEYS = [
  "vdi-find-label", "vdi-find-placeholder", "vdi-find-clear", "vdi-find-saved",
  "vdi-find-summary", "vdi-detail-title", "vdi-detail-close", "vdi-machine-name",
  "vdi-display-label", "vdi-display-label-hint", "vdi-save-label",
  "vdi-label-saved", "vdi-select-session", "vdi-select-connection",
];
let passed = 0;
function check(condition, label) {
  assert.ok(condition, label);
  passed += 1;
}
function read(rel) {
  return fs.readFileSync(path.join(ROOT, rel), "utf8");
}

/* ── Deterministic DOM ─────────────────────────────────────────────────── */
function escapeHtml(value) {
  return String(value)
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;");
}

class Element {
  constructor(id) {
    this.id = id || "";
    this._html = "";
    this._text = "";
    this._hasHtml = false;
    this._buttons = [];
    this.hidden = false;
    this.value = "";
    this.attrs = {};
    this.listeners = {};
    this.classList = {
      _set: new Set(),
      add(name) { this._set.add(name); },
      remove(name) { this._set.delete(name); },
      contains(name) { return this._set.has(name); },
      toggle(name, force) {
        const on = force === undefined ? !this._set.has(name) : !!force;
        if (on) this._set.add(name); else this._set.delete(name);
        return on;
      },
    };
  }
  set innerHTML(value) {
    this._html = String(value);
    this._hasHtml = true;
    this._buttons = [];
    const re = /data-select-(session|connection)="([^"]+)"/g;
    let match;
    while ((match = re.exec(this._html))) {
      this._buttons.push(button(match[1], match[2], this));
    }
  }
  get innerHTML() {
    return this._hasHtml ? this._html : escapeHtml(this._text);
  }
  set textContent(value) {
    this._text = value == null ? "" : String(value);
    this._hasHtml = false;
  }
  get textContent() { return this._text; }
  setAttribute(name, value) { this.attrs[name] = String(value); }
  getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; }
  hasAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name); }
  addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); }
  focus() { document.activeElement = this; }
  closest() { return null; }
  querySelectorAll(selector) { return selectButtons(selector).filter((b) => b.owner === this); }
  querySelector() { return null; }
  contains() { return false; }
  appendChild() {}
  remove() {}
}

const elements = new Map();
function el(id) {
  if (!elements.has(id)) elements.set(id, new Element(id));
  return elements.get(id);
}
["vdi-session-search", "vdi-session-filter", "vdi-find-clear", "vdi-find-results",
 "vdi-find-summary", "vdi-find-current-group", "vdi-find-saved-group",
 "vdi-find-current", "vdi-find-saved", "vdi-find-empty", "vdi-find-confirm",
 "vdi-find-detail", "vdi-session-detail", "vdi-session-confirm", "vdi-dashboard",
 "vdi-sessions-section", "vdi-session-list", "vdi-sessions-count",
 "vdi-display-label", "toast-container"].forEach(el);

function matchSelector(button, selector) {
  if (selector.indexOf("[data-select-session]") !== -1 &&
      selector.indexOf("[data-select-connection]") !== -1) return true;
  return button.kind === "session"
    ? selector.indexOf("[data-select-session]") !== -1
    : selector.indexOf("[data-select-connection]") !== -1;
}
function selectButtons(selector) {
  const all = [];
  elements.forEach((element) => element._buttons.forEach((b) => all.push(b)));
  return all.filter((button) => matchSelector(button, selector || ""));
}
function makeHolder(button) {
  return {
    attrs: button.kind === "session"
      ? { "data-session-id": button.id } : { "data-connection-id": button.id },
    hasAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name); },
    getAttribute(name) { return this.attrs[name]; },
  };
}
function button(kind, id, owner) {
  const stub = {
    kind, id, owner, focused: false,
    getAttribute(name) { return name === "data-select-" + kind ? id : null; },
    hasAttribute(name) { return name === "data-select-" + kind; },
    closest(selector) {
      if (selector.indexOf("data-select-" + kind) !== -1) return stub;
      if (selector.indexOf("[data-session-id]") !== -1) return makeHolder(stub);
      return null;
    },
    focus() { stub.focused = true; document.activeElement = stub; },
  };
  return stub;
}

const document = {
  activeElement: null,
  listeners: { click: [], keydown: [] },
  getElementById(id) { return elements.has(id) ? elements.get(id) : null; },
  createElement() { return new Element(); },
  addEventListener(type, fn) { (this.listeners[type] = this.listeners[type] || []).push(fn); },
  querySelectorAll(selector) { return selectButtons(selector); },
  querySelector(selector) { return selectButtons(selector)[0] || null; },
  dispatch(type, event) { (this.listeners[type] || []).forEach((fn) => fn(event)); },
};

/* ── Storage, session fixture and spies ───────────────────────────────── */
function memory() {
  const map = new Map();
  return {
    map,
    getItem(key) { return map.has(key) ? map.get(key) : null; },
    setItem(key, value) { map.set(key, String(value)); },
    removeItem(key) { map.delete(key); },
  };
}
const sessionStorage = memory();
const localStorage = memory();

const sessions = new Map();
function session(id, name, host, state) {
  sessions.set(id, {
    id, name, host, port: 5900, protocol: "vnc", state,
    connected: state === "ready",
  });
}
// 20 mock entries: duplicate titles, mixed protocols, states and hosts.
session("s1", "Design review", "studio-a.example", "ready");
session("s2", "Design review", "studio-b.example", "disconnected");
session("s3", "Finance weekly", "finance.example", "connecting");
session("s4", "Standup", "standup.example", "ready");
session("s5", "Design review", "studio-c.example", "ready");
for (let i = 6; i <= 20; i += 1) {
  session("s" + i, "Desk " + i, "desk-" + i + ".example",
    i % 3 === 0 ? "ready" : i % 3 === 1 ? "reconnecting" : "disconnected");
}
const connections = [
  { id: "c1", name: "Design review", host: "shared.example", port: 5901, protocol: "vnc",
    last_used_at: "2026-12-10T09:30:00Z" },
  { id: "c2", name: "Lab", host: "lab.example", port: 3389, protocol: "rdp" },
];
const toasts = [];
const spy = { resume: [], end: [], connect: [], help: [], switchView: [] };

const searchInput = el("vdi-session-search");
const filterSelect = el("vdi-session-filter");
filterSelect.value = "all";

const sandbox = {
  document,
  sessionStorage,
  localStorage,
  console,
  Map, Array, Number, JSON, String, Date,
  setTimeout(fn) { fn(); return 1; },
  clearTimeout() {},
  gbT(key, fallback, params) {
    let text = fallback == null ? key : fallback;
    Object.keys(params || {}).forEach((name) => {
      text = text.split("{" + name + "}").join(String(params[name]));
    });
    return text;
  },
  VDI: {
    sessions,
    sessionStateLabels: {
      connecting: "vdi-state-connecting",
      ready: "vdi-state-ready",
      reconnecting: "vdi-state-reconnecting",
      disconnected: "vdi-state-disconnected",
      ended: "vdi-state-ended",
    },
    dashboardQuery() {
      return (searchInput.value || "").trim().toLocaleLowerCase();
    },
    dashboardRunningOnly() {
      return filterSelect.value === "running";
    },
    getConnections() { return connections; },
    toast(message, type) { toasts.push({ message, type }); },
    resumeSession(id) { spy.resume.push(id); },
    confirmEnd(row) { spy.end.push(row.id); },
    connectSaved(id) { spy.connect.push(id); },
    askAboutSession(row) { spy.help.push(row.id); },
    switchView(view) { spy.switchView.push(view); },
  },
};
sandbox.window = sandbox;
sandbox.document = document;
const context = vm.createContext(sandbox);
vm.runInContext(read("botui/ui/suite/desktop/vdi-modules/06_session_rail.js"), context,
  { filename: "06_session_rail.js" });
vm.runInContext(read("botui/ui/suite/desktop/vdi-modules/08_session_find.js"), context,
  { filename: "08_session_find.js" });
const VDI = sandbox.VDI;

function renderAll() {
  VDI.renderSessions();
  VDI.renderFind();
}
function click(target) {
  document.dispatch("click", { target, preventDefault() {} });
}
function keydown(target, key) {
  let prevented = false;
  document.dispatch("keydown", {
    target, key,
    preventDefault() { prevented = true; },
  });
  return prevented;
}
function actionTarget(flag, extra) {
  const stub = {
    attrs: extra || {},
    getAttribute(name) { return this.attrs[name] == null ? null : this.attrs[name]; },
    hasAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name); },
    closest(selector) { return selector.indexOf(flag) !== -1 ? stub : null; },
    focus() { document.activeElement = stub; },
  };
  return stub;
}
function search(value, status) {
  searchInput.value = value;
  filterSelect.value = status || "all";
  renderAll();
}

/* ── Rail baseline ────────────────────────────────────────────────────── */
const railHtml = el("vdi-session-list").innerHTML;
check((railHtml.match(/data-session-id=/g) || []).length === 20,
  "the rail renders all 20 mock sessions");
check((railHtml.match(/Design review/g) || []).length >= 3,
  "duplicate titles are all rendered, not collapsed");
check(railHtml.includes("studio-b.example") && railHtml.includes("studio-c.example"),
  "duplicate titles stay distinguishable by host in the row meta");
check(el("vdi-find-results").hidden === true,
  "the grouped find panel stays closed until the user searches");
check(el("vdi-sessions-section").hidden === false,
  "current sessions stay in their own dashboard section without a query");
check(!railHtml.includes("data-session-end"),
  "rails rows carry no End action; End lives only in the selected detail");
check(railHtml.includes('data-select-session="s1"') &&
  railHtml.includes('aria-pressed="false"'),
  "each row exposes an explicit selection control");

/* ── Find by personal label without renaming the machine ──────────────── */
VDI.setDisplayLabel("session", "s2", "Weekly finance");
check(localStorage.getItem("vdi:display-labels").includes("session:s2"),
  "the personal label is stored locally, not sent to the server");
search("weekly finance");
const labelled = el("vdi-find-current").innerHTML;
check(labelled.includes("Weekly finance") && labelled.includes("Design review"),
  "searching the personal label shows it while the machine name stays visible");
check(labelled.includes("studio-b.example") && !labelled.includes('data-session-id="s1"'),
  "the label narrows the group to the chosen session only");
check(el("vdi-find-results").hidden === false && el("vdi-find-current-group").hidden === false,
  "a query opens the Current sessions result group");

/* ── Current + Saved groups and the Running filter ────────────────────── */
search("design review");
const findHtml = el("vdi-find-current").innerHTML;
check(findHtml.includes('data-session-id="s1"') && findHtml.includes('data-session-id="s2"') &&
  findHtml.includes('data-session-id="s5"'),
  "all duplicate-titled current sessions match one search");
check(el("vdi-find-saved").innerHTML.includes('data-select-connection="c1"'),
  "the same query lists matching saved connections in their own group");
check(el("vdi-find-summary").textContent === "3 current, 1 saved",
  "the summary reports both group counts");
check(el("vdi-find-saved").innerHTML.includes("Last used"),
  "saved results show authoritative last-used when the API supplies it");

search("", "running");
check((el("vdi-find-current").innerHTML.match(/data-session-id=/g) || []).length === 8,
  "the Running filter narrows to ready/connected sessions");
check(el("vdi-find-saved-group").hidden === true &&
  el("vdi-find-saved").innerHTML === "",
  "the Running filter hides saved connections that have no running state");
check(el("vdi-find-current").innerHTML.includes('data-state="ready"'),
  "running rows keep their state badge");

/* ── Clearing and Enter never connect, resume or end ──────────────────── */
search("design review");
click(actionTarget("#vdi-find-clear"));
check(searchInput.value === "" && filterSelect.value === "all",
  "Clear empties the field and resets the filter");
check(el("vdi-find-results").hidden === true,
  "Clear closes the grouped results");
check(spy.resume.length === 0 && spy.end.length === 0 && spy.connect.length === 0,
  "searching and clearing never starts, resumes or ends a session");

search("studio");
check(keydown(searchInput, "Enter") === true,
  "Enter in the Find field is handled, not submitted");
check(spy.resume.length === 0 && spy.end.length === 0 && spy.connect.length === 0,
  "Enter in Find cannot auto-connect or end anything");
check(VDI.selectedRow() && VDI.selectedRow().kind === "session" &&
  VDI.selectedRow().id === "s1",
  "Enter only selects the first result");
check(el("vdi-find-detail").innerHTML.includes("data-session-focus") &&
  spy.resume.length === 0 && spy.end.length === 0,
  "Enter opens a detail with explicit Show, never an automatic resume or end");

/* ── Selection, detail and refresh persistence ───────────────────────── */
const s2Button = selectButtons("[data-select-session]")
  .filter((b) => b.id === "s2")[0];
click(s2Button);
check(VDI.selectedRow().id === "s2" && VDI.sessionDetailOpen() === true,
  "clicking a row selects it and opens its detail");
const detail = el("vdi-find-detail").innerHTML;
check(detail.includes("Weekly finance") && detail.includes("Design review"),
  "the detail shows the personal label and the unchanged machine name");
check(detail.includes("Machine name") && detail.includes("data-session-end"),
  "the detail names the machine and keeps End separate from Find");
check(!detail.includes("Last used"),
  "a session without authoritative last-used data does not invent one");
check(sessionStorage.getItem("vdi:selected-row") === "session:s2",
  "the selected row survives a reload through session storage");
renderAll();
check(el("vdi-find-current").innerHTML.includes("is-selected") &&
  el("vdi-find-current").innerHTML.includes('aria-pressed="true"'),
  "a refresh keeps the selected row highlighted");
check(VDI.selectedRow().id === "s2",
  "a refresh keeps the selected row identity");
const close = actionTarget("[data-detail-close]");
click(close);
check(el("vdi-find-detail").classList.contains("hidden") &&
  VDI.sessionDetailOpen() === false,
  "dismissing the detail hides it");
check(document.activeElement && document.activeElement.id === "s2",
  "focus returns to the selected row after dismissing the detail");

/* ── Label editing is a deliberate save, never a search side effect ──── */
click(selectButtons("[data-select-session]").filter((b) => b.id === "s2")[0]);
el("vdi-display-label").value = 'Finance "Tuesday" <b>';
click(actionTarget("[data-label-save]", { "data-label-save": "session:s2" }));
check(VDI.displayLabel("session", "s2") === 'Finance "Tuesday" <b>' &&
  el("vdi-find-detail").innerHTML.includes('value="Finance &quot;Tuesday&quot; &lt;b&gt;"'),
  "saving the label stores it and escapes it as an attribute");
check(toasts.some((entry) => entry.message === "Label saved."),
  "saving the label confirms with a localized status toast");
check(sessions.get("s2").name === "Design review",
  "the remote machine name is never mutated by a personal label");

/* ── Row selection never triggers actions ────────────────────────────── */
check(spy.resume.length === 0 && spy.end.length === 0 && spy.connect.length === 0,
  "selection and label editing never connect, resume or end");
click(actionTarget("[data-session-resume]", { "data-session-resume": "s2" }));
check(spy.resume[0] === "s2", "Resume runs only from the explicit detail button");
check(spy.end.length === 0, "Resume does not end the session");
click(actionTarget("[data-session-end]", { "data-session-end": "s2" }));
check(spy.end[0] === "s2", "End runs only from its own detail button");
check(spy.connect.length === 0, "ending a session does not open a saved connection");

/* ── i18n catalogs: every new key in all ten locales ─────────────────── */
LOCALES.forEach((locale) => {
  const catalog = read("botlib/locales/" + locale + "/ui-apps.ftl");
  NEW_KEYS.forEach((key) => {
    const line = catalog.split("\n").filter((row) => row.startsWith(key + " = "));
    check(line.length === 1 && line[0].slice(key.length + 3).trim().length > 0,
      locale + " defines " + key + " exactly once with a value");
  });
});
check(read("botlib/locales/en/ui-apps.ftl").includes("vdi-find-label = Find a desktop"),
  "English carries the Find desktop copy");
check(read("botlib/locales/pt-BR/ui-apps.ftl").includes("vdi-find-label = Localizar um desktop") &&
  read("botlib/locales/pt-BR/ui-apps.ftl").includes("vdi-display-label = Seu rótulo"),
  "pt-BR carries the Find desktop copy and the personal label");

/* ── Markup, modules and design-system contracts ─────────────────────── */
const html = read("botui/ui/suite/desktop/vdi.html");
check(html.includes('data-i18n="vdi-find-label"') &&
  html.includes('data-i18n-placeholder="vdi-find-placeholder"'),
  "the Find field is declared with catalog keys");
check(html.includes('id="vdi-find-current"') && html.includes('id="vdi-find-saved"'),
  "markup provides separate Current and Saved result groups");
check(html.includes('id="vdi-find-clear"') &&
  html.includes('data-i18n="vdi-find-clear"'),
  "markup provides a localized Clear control");

const findModule = read("botui/ui/suite/desktop/vdi-modules/08_session_find.js");
const railModule = read("botui/ui/suite/desktop/vdi-modules/06_session_rail.js");
check(railModule.split("\n").length < 450 && findModule.split("\n").length < 450,
  "both session modules stay under the 450-line limit");
check(railModule.includes("function findActive") &&
  findModule.includes("VDI.renderFind = renderFind"),
  "both modules share one limit-clamped find state");

const css = read("botui/ui/suite/desktop/vdi-extras.css");
check(/\.vdi-session-row\.is-selected\s*\{[^}]*--id-selected-bg/.test(css) &&
  /\.vdi-session-row\.is-selected \.vdi-session-name\s*\{[^}]*--id-selected-text/.test(css),
  "the selected row uses the shared selected-state tokens");
check(/\.vdi-session-select:focus-visible\s*\{[^}]*box-shadow: var\(--id-focus\)/.test(css),
  "the selection control keeps the shared focus token");
check(/\.vdi-session-select\s*\{[^}]*min-block-size: 44px/.test(css),
  "touch targets are at least 44 px");
check(css.includes("@media (max-width: 600px)") &&
  /\.vdi-session-body\s*\{[^}]*min-inline-size: 0/.test(css),
  "the rail collapses correctly in a 550 px window");
check(css.includes("@media (max-width: 768px)") && css.includes("flex-wrap: wrap"),
  "rows wrap on a 390 px phone");
console.log("issue_3971: " + passed + " checks passed");
