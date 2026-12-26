#!/usr/bin/env node
"use strict";

/*
 * #4244 — Settings → Sample must not be a static shell.
 *
 * Verifies the backend route registration + catalog/FTL coverage statically and
 * runs settings-sample.js in a tiny DOM/VM against the API contract our Rust
 * handlers return (GET state, GET preview, PUT revisioned selection).
 *
 * Run: node botui/ui/suite/tests/issue_4244_settings_sample_backend_offline.js
 */

const assert = require("assert");
const crypto = require("crypto");
const fs = require("fs");
const path = require("path");
const vm = require("vm");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const exists = (rel) => fs.existsSync(path.join(ROOT, rel));

// --- Static backend/route/UI checks ---------------------------------------
const apiSetup = read("botserver/src/main_module/routes/api_setup.rs");
assert.match(apiSetup, /"\/api\/settings\/sample",\s*get\(super::sample_settings::handle_get\)\.put\(super::sample_settings::handle_put\)/);
assert.match(apiSetup, /"\/api\/settings\/sample\/preview",\s*get\(super::sample_settings::handle_preview\)/);

const routesMod = read("botserver/src/main_module/routes/mod.rs");
assert.match(routesMod, /pub mod sample_settings;/);

const handler = read("botserver/src/main_module/routes/sample_settings.rs");
for (const expected of [
  "pub async fn handle_get",
  "pub async fn handle_preview",
  "pub async fn handle_put",
  "settings_sample_v1",
  "expected_revision",
  "try_write_pref",
  "include_str!(\"../../../../bottemplates/sample-workday/catalog.json\")",
  "preview_only",
  "group_availability",
]) {
  assert.ok(handler.includes(expected), `sample_settings.rs must include ${expected}`);
}
assert.ok(!handler.includes("bcrypt"), "no legacy password hashing");

const inventory = read("botserver/src/core/bot/endpoint_inventory_minutes/security_and_settings.rs");
assert.match(inventory, /path: "\/api\/settings\/sample"/);
assert.match(inventory, /path: "\/api\/settings\/sample\/preview"/);

const partial = read("botui/ui/suite/settings/partials/22_sample.html");
assert.ok(
  !/id="sample-current-locale"[^>]*data-i18n=/.test(partial),
  "dynamic locale chip must not be overwritten by a parameterless i18n pass"
);
for (const group of ["work", "creative", "development", "operations"]) {
  assert.ok(partial.includes(`data-sample-group="${group}"`), `partial renders ${group} group`);
}

const script = read("botui/ui/suite/settings/settings-sample.js");
for (const group of ["collaboration", "work", "xrm", "billing", "store", "support", "utilities", "creative", "development", "operations"]) {
  assert.ok(script.includes(`id: "${group}"`), `settings-sample.js defines ${group}`);
}
assert.match(script, /id: "education"[^\n]*groups: \["collaboration", "work", "billing", "utilities"\]/);

const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];
for (const locale of locales) {
  const ftl = read(`botlib/locales/${locale}/sample.ftl`);
  for (const key of [
    "sample-group-collaboration-name",
    "sample-group-work-name",
    "sample-group-creative-name",
    "sample-group-development-name",
    "sample-group-operations-name",
    "sample-current-language",
  ]) {
    assert.ok(new RegExp(`^${key} = `, "m").test(ftl), `${locale} defines ${key}`);
  }
}

// --- Catalog + asset integrity --------------------------------------------
const catalog = JSON.parse(read("bottemplates/sample-workday/catalog.json"));
assert.strictEqual(Object.keys(catalog.templates).length, 10, "catalog has ten templates");
assert.strictEqual(
  Object.values(catalog.app_groups).reduce((sum, apps) => sum + apps.length, 0),
  71,
  "catalog covers all 71 app IDs"
);
let assetCount = 0;
for (const [templateId, template] of Object.entries(catalog.templates)) {
  assert.strictEqual(template.staff.length, 5, `${templateId} has five colleagues`);
  assert.strictEqual(Object.keys(template.locales).length, 10, `${templateId} has ten locales`);
  for (const locale of locales) {
    const assets = template.locales[locale];
    assert.ok(assets, `${templateId}/${locale} exists in catalog`);
    for (const kind of ["brief", "tracker", "request", "meeting"]) {
      const asset = assets[kind];
      assert.ok(asset && asset.path && asset.sha256, `${templateId}/${locale}/${kind} metadata`);
      const file = path.join(ROOT, "bottemplates/sample-workday", asset.path);
      assert.ok(fs.existsSync(file), `missing ${asset.path}`);
      const digest = crypto.createHash("sha256").update(fs.readFileSync(file)).digest("hex");
      assert.strictEqual(digest, asset.sha256, `sha256 mismatch for ${asset.path}`);
      assetCount += 1;
    }
  }
}
assert.strictEqual(assetCount, 400, "catalog ships 400 verified workday assets");

// --- Tiny DOM + VM to exercise settings-sample.js -------------------------
function makeElement(id) {
  const el = {
    id,
    textContent: "",
    innerHTML: "",
    hidden: false,
    checked: false,
    disabled: false,
    value: "",
    attrs: {},
    dataset: {},
    classList: { toggle() {}, add() {}, remove() {} },
    setAttribute(name, value) { this.attrs[name] = String(value); },
    getAttribute(name) { return Object.prototype.hasOwnProperty.call(this.attrs, name) ? this.attrs[name] : null; },
    addEventListener() {},
    querySelectorAll() { return []; },
    closest() { return null; },
  };
  return el;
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
  "sample-select-all", "sample-clear-all",
];
const document = {
  readyState: "loading",
  _ids: {},
  getElementById(id) { return this._ids[id] || null; },
  querySelector() { return null; },
  addEventListener() {},
  dispatchEvent() {},
};
ids.forEach((id) => { document._ids[id] = makeElement(id); });

const storage = {};
const window = {
  i18n: { getLocale() { return "pt-BR"; }, translatePage() {} },
  location: { pathname: "/suite/settings/index.html", origin: "http://localhost", href: "http://localhost/suite/settings/index.html" },
  navigator: { language: "pt-BR" },
  localStorage: {
    getItem(key) { return Object.prototype.hasOwnProperty.call(storage, key) ? storage[key] : null; },
    setItem(key, value) { storage[key] = String(value); },
    removeItem(key) { delete storage[key]; },
  },
  sessionStorage: {
    getItem() { return null; },
    setItem() {},
    removeItem() {},
    key() { return null; },
    length: 0,
  },
  addEventListener() {},
  dispatchEvent() {},
  CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
};
window.document = document;
window.window = window;

const calls = [];
const previewResponse = {
  template: "education",
  template_name: "Educação",
  task: "Abra pastas de turma e revise o plano de aula.",
  locale: "pt-BR",
  groups: ["collaboration", "work", "billing", "utilities"],
  examples: [
    {
      group: "collaboration", title: "Colaboração",
      items: ["Turmas", "Materiais de aula", "EDU-126 Revisão da turma.docx"],
      counts: { items: 3, apps: 13, files: 4 },
      apps: [{ id: "drive", name: "Drive", available: true, reason: "" }],
    },
    {
      group: "work", title: "Trabalho",
      items: ["Tarefas", "Revisão da turma"],
      counts: { items: 2, apps: 9, files: 4 },
      apps: [{ id: "tasks", name: "tasks", available: true, reason: "" }],
    },
    {
      group: "billing", title: "Faturamento",
      items: ["Fatura de mensalidade em rascunho"],
      counts: { items: 1, apps: 5, files: 4 },
      apps: [{ id: "billing", name: "Faturamento", available: true, reason: "" }],
    },
    {
      group: "utilities", title: "Timer e Notepad",
      items: ["Rotina de preparação de aula"],
      counts: { items: 1, apps: 11, files: 4 },
      apps: [{ id: "timer", name: "Timer", available: true, reason: "" }],
    },
  ],
  company: "Colégio Farol",
  case_id: "EDU-126",
  staff: [{ name: "Clara Vale", role: "operations" }, { name: "Raul Pina", role: "review" }],
  next_meeting: "2026-09-16T11:00:00",
  reference_date: "2026-09-16",
  preview_only: true,
};
const availability = {};
for (const [group, apps] of Object.entries(catalog.app_groups)) {
  availability[group] = {
    id: group,
    available: true,
    enabled: true,
    reason: "",
    apps: apps.map((id) => ({ id, name: id, available: true, reason: "" })),
  };
}
const templatesPayload = [
  {
    id: "education", name: "Educação", task: previewResponse.task,
    company: "Colégio Farol", case_id: "EDU-126",
    staff: [{ name: "Clara Vale", role: "operations" }, { name: "Raul Pina", role: "review" }],
    next_meeting: "2026-09-16T11:00:00", next_meeting_time: "11:00",
  },
];
let serverState = {
  template: null,
  groups: [],
  revision: 0,
  locale: null,
  display_locale: "pt-BR",
  last_template: null,
  group_availability: availability,
  templates: templatesPayload,
};

function jsonResponse(status, payload) {
  return {
    ok: status >= 200 && status < 300,
    status,
    headers: { get() { return null; } },
    async text() { return JSON.stringify(payload); },
  };
}

window.fetch = async function (url, init) {
  const method = (init && init.method) || "GET";
  const headers = (init && init.headers) || {};
  const body = init && init.body ? JSON.parse(init.body) : null;
  calls.push({ url, method, headers, body });
  if (url === "/api/settings/sample" && method === "GET") {
    return jsonResponse(200, Object.assign({}, serverState, {
      examples: serverState.template ? previewResponse.examples : [],
    }));
  }
  if (url.startsWith("/api/settings/sample/preview")) {
    return jsonResponse(200, previewResponse);
  }
  if (url === "/api/settings/sample" && method === "PUT") {
    const expected = Number(body && body.expected_revision);
    if (expected !== serverState.revision) {
      return jsonResponse(409, Object.assign({}, serverState, {
        error: "conflict", message: "sample selection revision changed",
        current_revision: serverState.revision,
      }));
    }
    serverState = {
      template: body.template,
      groups: body.groups,
      revision: serverState.revision + 1,
      locale: headers["X-Locale"] || "en",
      last_template: body.template || serverState.last_template,
    };
    return jsonResponse(200, Object.assign({}, serverState, {
      group_availability: availability,
      templates: templatesPayload,
      examples: previewResponse.examples,
      affected_apps: ["drive", "docs", "approvals", "billing", "timer"],
      state: {
        template: serverState.template,
        groups: serverState.groups,
        revision: serverState.revision,
        locale: serverState.locale,
        last_template: serverState.last_template,
      },
    }));
  }
  throw new Error(`unexpected fetch ${method} ${url}`);
};

const sandbox = {
  window,
  document,
  console,
  JSON,
  String,
  Number,
  Object,
  Array,
  Boolean,
  RegExp,
  Date,
  Error,
  Promise,
  Map,
  Set,
  isFinite,
  encodeURIComponent,
  decodeURIComponent,
  parseFloat,
  parseInt,
  setTimeout,
  clearTimeout,
};
vm.createContext(sandbox);
vm.runInContext(script, sandbox, { filename: "settings-sample.js" });

(async () => {
  const api = window.GBSettingsSample;
  assert.ok(api, "GBSettingsSample exposed");
  assert.strictEqual(api.GROUP_IDS.length, 10, "ten independent groups exposed");
  assert.ok(api.GROUP_IDS.includes("work"));

  await api.load();
  assert.strictEqual(calls[0].method, "GET");
  assert.strictEqual(calls[0].url, "/api/settings/sample");
  assert.strictEqual(calls[0].headers["X-Locale"], "pt-BR");
  assert.strictEqual(calls[0].body, null, "GET load writes nothing");
  assert.strictEqual(api.state.error, null, "load clears the 404 error");
  assert.strictEqual(api.state.confirmed.revision, 0);
  assert.ok(
    document._ids["sample-templates"].innerHTML.includes('data-template-id="education"'),
    "server templates render instead of zero cards"
  );
  assert.ok(
    document._ids["sample-templates"].innerHTML.includes("Educação"),
    "localized template name from backend is rendered"
  );
  assert.ok(
    document._ids["sample-current-locale"].textContent.includes("Português (Brasil)"),
    "dynamic locale chip is filled rather than showing { $language }"
  );
  assert.ok(!document._ids["sample-current-locale"].textContent.includes("$language"));

  api.selectTemplate("education");
  await api.preview();
  const previewCall = calls.find((call) => call.url.startsWith("/api/settings/sample/preview"));
  assert.ok(previewCall, "preview calls backend");
  assert.match(previewCall.url, /template=education/);
  assert.match(previewCall.url, /groups=collaboration(%2C|,)work(%2C|,)xrm(%2C|,)billing(%2C|,)store(%2C|,)support(%2C|,)utilities(%2C|,)creative(%2C|,)development(%2C|,)operations/);
  assert.strictEqual(previewCall.headers["X-Locale"], "pt-BR");
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.ok(api.state.preview, "preview response stored");
  assert.strictEqual(api.state.preview.templateName, "Educação");
  assert.ok(api.state.preview.examples.some((example) => example.group === "work"));

  const applied = await api.apply();
  assert.strictEqual(applied, true, "apply succeeds against backend response");
  const putCall = calls.find((call) => call.method === "PUT");
  assert.ok(putCall, "apply sends PUT /api/settings/sample");
  assert.strictEqual(putCall.url, "/api/settings/sample");
  assert.strictEqual(putCall.body.template, "education");
  assert.deepStrictEqual(Array.from(putCall.body.groups), [
    "collaboration", "work", "xrm", "billing", "store",
    "support", "utilities", "creative", "development", "operations",
  ]);
  assert.strictEqual(putCall.body.expected_revision, 0);
  assert.strictEqual(putCall.headers["X-Locale"], "pt-BR");
  assert.strictEqual(api.state.confirmed.template, "education");
  assert.strictEqual(api.state.confirmed.revision, 1);
  assert.strictEqual(api.state.confirmed.locale, "pt-BR");
  assert.strictEqual(api.state.error, null);
  assert.ok(api.state.active.length === 4 && api.state.active[0].items.includes("Turmas"));
  const refresh = JSON.parse(storage["gb-sample-refresh"]);
  assert.strictEqual(refresh.revision, 1);
  assert.deepStrictEqual(Array.from(refresh.affectedApps), ["drive", "docs", "approvals", "billing", "timer"]);

  console.log("issue 4244 Settings Sample backend + preview + revisioned apply: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
