"use strict";

/*
 * #4244 — VM harness for Settings → Sample workday UI (imported by
 * issue_4244_sample_workday_offline.js).
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const ui = read("botui/ui/suite/settings/settings-sample.js");
const catalog = JSON.parse(read("bottemplates/sample-workday/catalog.json"));

// --- VM simulation of the Settings workday UI ---
function makeElement(id) {
  return {
    id, textContent: "", innerHTML: "", hidden: false, checked: false, disabled: false,
    value: "", href: "", attrs: {}, dataset: {},
    classList: { toggle() {}, add() {}, remove() {} },
    setAttribute(name, value) { this.attrs[name] = String(value); },
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; },
    addEventListener(type, fn) { (this.listeners = this.listeners || {})[type] = fn; },
    querySelectorAll() { return []; }, closest() { return null; },
    scrollIntoView() {},
  };
}
const ids = [
  "sample-section", "sample-current-locale", "sample-error", "sample-global-retry",
  "sample-status", "sample-templates", "sample-filter-empty", "sample-preview-card",
  "sample-preview-name", "sample-preview-task", "sample-preview-items",
  "sample-preview-counts", "sample-apply-btn", "sample-cancel-btn", "sample-retry-btn",
  "sample-all-toggle", "sample-affected-apps", "sample-active-card",
  "sample-active-items", "sample-active-empty", "sample-active-locale",
  "sample-use-current-language", "sample-detail-card", "sample-detail-title",
  "sample-detail-body", "sample-detail-close", "sample-search-input",
  "sample-select-all", "sample-clear-all", "sample-workday-card",
  "sample-workday-company", "sample-workday-case", "sample-workday-locale",
  "sample-workday-summary", "sample-resume-btn", "sample-test-colleagues-btn",
  "sample-start-over-btn", "sample-turn-off-btn", "sample-colleague-link",
  "sample-reset-confirm", "sample-reset-confirm-btn", "sample-reset-cancel-btn",
  "sample-workday-status", "sample-workday-participants", "sample-credential-box",
  "sample-credential-email", "sample-credential-password", "sample-copy-email",
  "sample-copy-password", "sample-credential-expiry", "sample-credential-dismiss",
  "sample-workday-drive", "sample-workday-records",
];
const document = {
  readyState: "loading", _ids: {},
  getElementById(id) { return this._ids[id] || null; },
  querySelector() { return null; }, addEventListener() {}, dispatchEvent() {},
  createElement(tag) { return makeElement(tag); },
  body: { appendChild() {}, removeChild() {} },
};
ids.forEach((id) => { document._ids[id] = makeElement(id); });
const storage = {};
let eventSources = [];
const window = {
  i18n: { getLocale() { return "pt-BR"; }, translatePage() {} },
  location: { pathname: "/suite/settings/index.html", origin: "http://localhost", href: "http://localhost/suite/settings/index.html" },
  navigator: { language: "pt-BR", clipboard: { writeText() {} } },
  crypto: { randomUUID() { return "11111111-2222-3333-4444-555555555555"; } },
  localStorage: {
    getItem(key) { return Object.prototype.hasOwnProperty.call(storage, key) ? storage[key] : null; },
    setItem(key, value) { storage[key] = String(value); }, removeItem(key) { delete storage[key]; },
  },
  sessionStorage: { getItem() { return null; }, setItem() {}, removeItem() {}, key() { return null; }, length: 0 },
  addEventListener() {}, dispatchEvent() {},
  CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
  EventSource: function EventSource(url) {
    this.url = url; this.listeners = {};
    this.addEventListener = (name, fn) => { this.listeners[name] = fn; };
    this.close = () => {};
    eventSources.push(this);
  },
};
window.document = document;
window.window = window;

const availability = {};
for (const [group, apps] of Object.entries(catalog.app_groups)) {
  availability[group] = { id: group, available: true, enabled: true, apps: apps.map((id) => ({ id, name: id, available: true })) };
}
const runSummary = {
  id: "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee",
  template: "education", company: "Colégio Farol", case_id: "EDU-126",
  locale: "pt-BR", locale_label: "Português (Brasil)", reference_date: "2026-09-16",
  status: "active", revision: 1, enabled_groups: ["collaboration", "work", "billing", "utilities"],
  owner: { user_id: "owner-1", display_name: "Ana", role: "learner", address: "learner@run-aaaaaaaa.sample.invalid" },
  pack: { sha256: "f482f12bed5d57b3ffe17ecd8a501b3db0e5dba3192b27c6258b22532b1cde8d", bytes: 91144, source: "cache" },
  drive: {
    mirror_status: "mirrored", folders: ["Equipe", "Casos atuais", "Turmas"],
    files: [{ id: "f1", path: "Equipe/EDU-126 Revisão da turma.docx", filename: "EDU-126 Revisão da turma.docx", version: 1, size: 39131 }],
  },
  participants: [
    { id: "p-ops", role: "operations", display_name: "Clara Vale", job_title: "Operations Coordinator", email: "operations@run-aaaaaaaa.sample.invalid", active: true },
    { id: "p-rev", role: "review", display_name: "Raul Pina", job_title: "Reviewer", email: "review@run-aaaaaaaa.sample.invalid", active: true },
  ],
  records: { total: 12, by_app: { mail: 4, tasks: 4, approvals: 3, sheet: 1 } },
  app_outcomes: [{ app_id: "mail", state: "inserted" }, { app_id: "tasks", state: "inserted" }],
};
let serverState = {
  template: "education", groups: ["collaboration", "work", "billing", "utilities"], revision: 1,
  locale: "pt-BR", last_template: "education", group_availability: availability, templates: [],
  examples: [], run: runSummary,
};
const calls = [];
function jsonResponse(status, payload, headers) {
  return { ok: status >= 200 && status < 300, status, headers: { get(name) { return headers && headers[name] ? headers[name] : null; } }, async text() { return JSON.stringify(payload); } };
}
window.fetch = async function (url, init) {
  const method = (init && init.method) || "GET";
  const headers = (init && init.headers) || {};
  const body = init && init.body ? JSON.parse(init.body) : null;
  calls.push({ url, method, headers, body });
  if (url === "/api/settings/sample" && method === "GET") return jsonResponse(200, serverState);
  if (url === "/api/settings/sample" && method === "PUT") {
    const expected = Number(body && body.expected_revision);
    if (expected !== serverState.revision) return jsonResponse(409, Object.assign({}, serverState, { error: "conflict", current_revision: serverState.revision }));
    const off = !body.template;
    serverState = Object.assign({}, serverState, {
      template: body.template || null, groups: off ? [] : body.groups, revision: serverState.revision + 1,
      locale: off ? null : (headers["X-Locale"] || "pt-BR"),
      run: off ? Object.assign({}, runSummary, { status: "suspended", revision: serverState.revision + 1 }) : runSummary,
      examples: off ? [] : serverState.examples, affected_apps: off ? ["drive"] : ["drive", "mail"],
    });
    return jsonResponse(200, Object.assign({}, serverState, { state: { template: serverState.template, groups: serverState.groups, revision: serverState.revision, locale: serverState.locale, last_template: "education" } }));
  }
  if (/\/participants\/p-ops\/credentials$/.test(url) && method === "POST") {
    return jsonResponse(200, {
      ok: true, email: "operations@run-aaaaaaaa.sample.invalid", password: "Gb!oneTimeSecret9aA",
      expires_at: "2026-09-17T09:00:00Z", one_time_reveal: true,
      participant: { id: "p-ops", role: "operations", email: "operations@run-aaaaaaaa.sample.invalid" },
    }, { "Cache-Control": "no-store" });
  }
  if (/\/participants\/p-ops\/revoke$/.test(url) && method === "POST") return jsonResponse(200, { ok: true, revoked: true });
  if (/\/reset$/.test(url) && method === "POST") {
    return jsonResponse(200, {
      ok: true, revision: 2, run: Object.assign({}, runSummary, { revision: 2 }),
      state: { template: "education", groups: runSummary.enabled_groups, revision: 2, locale: "pt-BR", last_template: "education" },
    });
  }
  if (/\/events/.test(url)) throw new Error("EventSource handles stream");
  throw new Error(`unexpected fetch ${method} ${url}`);
};

const sandbox = {
  window, document, console, JSON, String, Number, Object, Array, Boolean, RegExp, Date,
  Error, Promise, Map, Set, isFinite, encodeURIComponent, decodeURIComponent, parseFloat,
  parseInt, setTimeout, clearTimeout, Blob: function Blob() {}, URL: { createObjectURL() { return "blob:x"; }, revokeObjectURL() {} },
  Uint8Array, atob: (s) => Buffer.from(s, "base64").toString("binary"),
};
vm.createContext(sandbox);
vm.runInContext(ui, sandbox, { filename: "settings-sample.js" });

async function run() {
  const api = window.GBSettingsSample;
  api.activate();
  await new Promise((resolve) => setTimeout(resolve, 10));
  await api.load();
  assert.strictEqual(document._ids["sample-workday-card"].hidden, false, "workday card visible after load");
  assert.strictEqual(document._ids["sample-workday-company"].textContent, "Colégio Farol");
  assert.ok(document._ids["sample-workday-participants"].innerHTML.includes("Clara Vale"));
  assert.ok(document._ids["sample-workday-participants"].innerHTML.includes("data-issue-credential"));
  assert.ok(document._ids["sample-workday-drive"].innerHTML.includes("Revisão da turma"));
  assert.ok(document._ids["sample-workday-records"].innerHTML.includes("mail"));
  assert.ok(eventSources.length === 1 && /\/runs\/aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee\/events/.test(eventSources[0].url));

  const issued = await api.issueCredential("p-ops", "operations@run-aaaaaaaa.sample.invalid");
  assert.strictEqual(issued, true);
  const credCall = calls.find((c) => /\/participants\/p-ops\/credentials$/.test(c.url));
  assert.strictEqual(credCall.method, "POST");
  assert.strictEqual(credCall.headers["Idempotency-Key"], "11111111-2222-3333-4444-555555555555");
  assert.strictEqual(document._ids["sample-credential-box"].hidden, false);
  assert.strictEqual(document._ids["sample-credential-password"].textContent, "Gb!oneTimeSecret9aA");
  api.render();
  assert.strictEqual(document._ids["sample-credential-password"].textContent, "Gb!oneTimeSecret9aA");
  document._ids["sample-credential-dismiss"].listeners.click();
  assert.strictEqual(document._ids["sample-credential-password"].textContent, "");
  assert.strictEqual(api.state.credential, null);
  assert.ok(!JSON.stringify(storage).includes("oneTimeSecret"), "password never persisted in localStorage");

  document._ids["sample-start-over-btn"].listeners.click();
  assert.strictEqual(api.state.showResetConfirm, true);
  assert.strictEqual(document._ids["sample-reset-confirm"].hidden, false);
  document._ids["sample-reset-confirm-btn"].listeners.click();
  await new Promise((resolve) => setTimeout(resolve, 0));
  const resetCall = calls.find((c) => /\/reset$/.test(c.url));
  assert.ok(resetCall && resetCall.body.confirm === true && resetCall.body.expected_revision === 1);
  assert.strictEqual(api.state.run.revision, 2);

  serverState.revision = 2;
  const off = await api.turnOff();
  assert.strictEqual(off, true);
  const offCall = calls.filter((c) => c.method === "PUT").pop();
  assert.strictEqual(offCall.body.template, null);
  assert.deepStrictEqual(Array.from(offCall.body.groups), []);
  assert.strictEqual(api.state.run.status, "suspended");

  serverState.revision = 3;
  serverState.state = undefined;
  const resumed = await api.resume();
  assert.strictEqual(resumed, true);
  const resumeCall = calls.filter((c) => c.method === "PUT").pop();
  assert.strictEqual(resumeCall.body.template, "education");
  assert.deepStrictEqual(Array.from(resumeCall.body.groups), ["collaboration", "work", "billing", "utilities"]);
  assert.ok(resumeCall.body.expected_revision === 3);

  // Live event triggers refresh and app broadcast; duplicate revisions are ignored safely.
  const before = calls.length;
  eventSources[eventSources.length - 1].listeners.sample({ data: JSON.stringify({ id: 9, revision: 4, kind: "record.transition", app_ids: ["approvals", "analytics"] }) });
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.ok(calls.length > before, "sample SSE event refetches run state");
  assert.ok(storage["gb-sample-refresh"], "sample SSE event broadcasts to open apps");

}

module.exports = { run };
