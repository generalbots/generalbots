#!/usr/bin/env node
"use strict";

/*
 * #4244 — offline regression for the recorded UAT gaps:
 * role-filtered records, suspended stale links, sample Drive leak, localized
 * colleague page, mixed locale switch, Full workday/Customize modes, card
 * metadata and normal-app sample panels.
 *
 * Run: node botui/ui/suite/tests/issue_4244_sample_uat_gaps_offline.js
 */

const assert = require("assert");
const fs = require("fs");
const path = require("path");
const vm = require("vm");
const { makeNode } = require("./support/issue_4244_sample_uat_gaps_dom.js");

const ROOT = path.resolve(__dirname, "../../../..");
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), "utf8");
const locales = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

// --- 1. Backend fixes: role filter, stale links, Drive isolation, metadata ---
const routes = read("botserver/src/main_module/routes/sample_settings/workday_routes.rs");
assert.match(routes, /if run\.status != "active"[\s\S]*sample run is not active/, "owner stale links are denied");
const work = read("botserver/src/main_module/routes/sample_settings/workday_store_work.rs");
for (const fragment of [
  "list_records_for_actor", "record_visible_to_actor", "payload_role_matches",
  "payload_address_matches", 'eq_ignore_ascii_case("Drafts")', 'eq_ignore_ascii_case("INBOX")',
  "required_role", "attendees", "messages",
]) {
  assert.ok(work.includes(fragment), `role filter contains ${fragment}`);
}
const recordsRoute = read("botserver/src/main_module/routes/sample_settings/workday_route_records.rs");
assert.ok(recordsRoute.includes("list_records_for_actor"), "records handler uses role filter");
assert.ok(recordsRoute.includes("actor.email()"), "records handler passes the colleague address");
assert.ok(!recordsRoute.includes("list_records(&state.conn"), "records handler no longer dumps the whole run");
assert.ok(!recordsRoute.includes("list_records_for_actor(&state.conn, run.id, &groups, query.app.as_deref())"),
  "still supplies actor scope");
for (const endpoint of [
  "/api/settings/sample/runs/:run/participants/:id/credentials",
  "/api/settings/sample/runs/:run/participants/:id/revoke",
  "/api/settings/sample/runs/:run/reset",
]) {
  assert.ok(read("botserver/crates/botsecurity-auth/src/auth_api/public_routes.rs").includes(endpoint),
    `public route declaration admits handler auth: ${endpoint}`);
  assert.ok(read("botserver/crates/botsecurity-auth/src/rbac_middleware/routes_public.rs").includes(endpoint),
    `RBAC admits handler-level 403: ${endpoint}`);
}
const ops = read("botserver/src/main_module/routes/sample_settings/workday_ops.rs");
assert.ok(ops.includes('".sample/{}/{}/{}"'), "sample mirror lives outside ordinary users/<owner>/ tree");
assert.ok(ops.includes("remove_stale_mirror_key"), "legacy visible mirror copies are removed on relocation");
const listFiles = read("botserver/crates/botdrive/src/drive_handlers/list_files.rs");
const searchFiles = read("botserver/crates/botdrive/src/drive_handlers/search_files.rs");
assert.ok(listFiles.includes("pub(super) fn is_sample_key") && listFiles.includes("is_sample_key(&o.key)"),
  "ordinary listing hides reserved sample mirror keys");
assert.ok(searchFiles.includes("is_sample_key(&key)") && searchFiles.includes("is_sample_key"),
  "ordinary search hides reserved sample mirror keys");
assert.ok(searchFiles.includes("sample_mirror_keys_are_hidden_but_real_sample_folders_survive"),
  "Drive visibility regression test covers hidden mirrors and real Sample folders");

// #4633 — the Settings Sample store group drives branch-scoped botsampledata POS rows.
const posPack = read("botserver/src/main_module/routes/sample_settings/workday_pos_pack.rs");
for (const fragment of [
  "sync_store_group", "store_group_enabled", "enable_module", "disable_module",
  "resolve_scope", "owner_scope", "other_active_store_run",
]) {
  assert.ok(posPack.includes(fragment), `POS sample sync contains ${fragment}`);
}
for (const rel of [
  "botserver/src/main_module/routes/sample_settings/workday_ops_apply.rs",
  "botserver/src/main_module/routes/sample_settings/workday_ops_lifecycle.rs",
]) {
  assert.ok(read(rel).includes("sync_store_group"), `${rel} toggles the branch POS pack on apply/off/reset`);
}
const branchMod = read("botserver/crates/botsampledata/src/branch/mod.rs");
assert.ok(branchMod.includes("pub use pos_pack::{disable_module, enable_module};"));
const branchPos = read("botserver/crates/botsampledata/src/branch/pos_pack.rs");
for (const fragment of [
  "ensure_pos_schema", "enable_module", "disable_module", "purge_module",
  "CREATE TABLE IF NOT EXISTS pos_products", "CREATE TABLE IF NOT EXISTS pos_orders",
]) {
  assert.ok(branchPos.includes(fragment), `botsampledata POS pack contains ${fragment}`);
}
const branchStore = read("botserver/crates/botsampledata/src/branch/store.rs");
assert.ok(branchStore.includes("pub(super) fn purge_module"));
assert.ok(branchStore.includes("module_filter.is_some_and"));
assert.ok(branchStore.includes("DELETE FROM {table} WHERE {key_column} = $1"),
  "clear deletes registered rows through the table key column");
assert.ok(!branchStore.includes("DELETE FROM pos_products"), "clear never scans a business table by name");
const branchSeed = read("botserver/crates/botsampledata/src/branch/seed.rs");
assert.ok(branchSeed.includes("pos_products") && branchSeed.includes("pos_orders"));
assert.ok(branchSeed.includes('format!("{MARKER}-{suffix}-{code}")'), "POS sample SKUs follow the documented gb-sample contract");
const posSeedSection = branchSeed.slice(branchSeed.indexOf("fn seed_pos"), branchSeed.indexOf("fn seed_products"));
assert.ok(!posSeedSection.includes("sample-1") && !posSeedSection.includes("SAMPLE-1"), "no POS synthetic sample-1 IDs");
assert.ok(posSeedSection.includes("pos_products") && posSeedSection.includes("pos_orders"));
const preview = read("botserver/src/main_module/routes/sample_settings/preview.rs");
for (const field of ['"staff"', '"next_meeting"', '"next_meeting_time"']) {
  assert.ok(preview.includes(field), `template metadata exposes ${field}`);
}
assert.ok(read("botserver/src/main_module/routes/sample_settings.rs").includes('"display_locale"'),
  "state payload tells the UI which locale its cached template names use");
for (const rel of [
  "botserver/src/main_module/routes/sample_settings/workday_store_work.rs",
  "botserver/src/main_module/routes/sample_settings/workday_ops.rs",
  "botserver/src/main_module/routes/sample_settings.rs",
  "botui/ui/suite/settings/sample-colleague.js",
  "botui/ui/suite/settings/settings-sample.js",
  "botui/ui/suite/js/sample-app-bridge.js",
  "botui/ui/suite/js/sample-app-bridge-render.js",
]) {
  if (rel.endsWith("settings-sample.js")) continue; // pre-existing large Settings module
  const lines = read(rel).split("\n").length;
  assert.ok(lines <= 450, `${rel} stays <= 450 lines (${lines})`);
}

// --- 2. Locale catalogs: all new keys and placeholders in all 10 locales ---
const newKeys = read("botlib/locales/en/sample.ftl").split("\n")
  .filter((line) => /^sample-(mode|start-workday|card|participant-|colleague-(document|drive|checked|new|save|records|approve|return|resubmit|complete|reply|enter|signing|invalid|wrong|credential|signin|workspace|action|already|saved|workbook|signed|revision|status|file)|app-)/.test(line))
  .map((line) => line.split("=")[0].trim());
const catalogs = {};
for (const locale of locales) {
  const ftl = read(`botlib/locales/${locale}/sample.ftl`);
  const entries = {};
  for (const line of ftl.split("\n")) {
    const match = line.match(/^([A-Za-z0-9_-]+)\s*=\s*(.*)$/);
    if (match) entries[match[1]] = match[2];
  }
  catalogs[locale] = entries;
  for (const key of newKeys) assert.ok(entries[key], `${locale} defines ${key}`);
}
for (const locale of locales) {
  assert.deepStrictEqual(Object.keys(catalogs[locale]).sort(), Object.keys(catalogs.en).sort(), `${locale} key parity`);
  for (const key of newKeys) {
    const placeholders = (value) => (value.match(/\$\s*[A-Za-z0-9_]+\s*\}/g) || []).map((v) => v.replace(/\s+/g, "")).sort();
    assert.deepStrictEqual(placeholders(catalogs[locale][key]), placeholders(catalogs.en[key]), `${locale} ${key} placeholders`);
  }
}
// Every sample key referenced by the colleague page, Settings and the normal-app
// panel must exist (with matching placeholders) in every locale catalog, not
// only the keys added in one commit.
const allCatalogKeys = {};
for (const locale of locales) {
  const entries = {};
  const dir = path.join(ROOT, `botlib/locales/${locale}`);
  for (const file of fs.readdirSync(dir).filter((name) => name.endsWith(".ftl"))) {
    for (const line of fs.readFileSync(path.join(dir, file), "utf8").split("\n")) {
      const match = line.match(/^([A-Za-z0-9_-]+)\s*=\s*(.*)$/);
      if (match) entries[match[1]] = match[2];
    }
  }
  allCatalogKeys[locale] = entries;
}
const uiSources = [
  "botui/ui/suite/settings/sample-colleague.js",
  "botui/ui/suite/settings/sample-colleague.html",
  "botui/ui/suite/settings/settings-sample.js",
  "botui/ui/suite/settings/partials/22_sample.html",
  "botui/ui/suite/js/sample-app-bridge.js",
  "botui/ui/suite/js/sample-app-bridge-render.js",
];
const referencedKeys = new Set();
for (const rel of uiSources) {
  const source = read(rel);
  for (const match of source.matchAll(/(?:t|gbT)\(\s*["'](sample-[A-Za-z0-9_-]+)["']/g)) referencedKeys.add(match[1]);
  for (const match of source.matchAll(/data-i18n(?:-[a-z-]+)?="(sample-[A-Za-z0-9_-]+)"/g)) referencedKeys.add(match[1]);
}
const placeholdersOf = (value) => (String(value || "").match(/\$\s*[A-Za-z0-9_]+\s*\}/g) || []).map((v) => v.replace(/\s+/g, "")).sort();
for (const key of referencedKeys) {
  assert.ok(allCatalogKeys.en[key], `en defines referenced key ${key}`);
  for (const locale of locales) {
    assert.ok(allCatalogKeys[locale][key], `${locale} defines referenced key ${key}`);
    assert.deepStrictEqual(placeholdersOf(allCatalogKeys[locale][key]), placeholdersOf(allCatalogKeys.en[key]),
      `${locale} placeholders for ${key}`);
  }
}

function translateMap(locale) {
  const entries = catalogs[locale];
  return (key, fallback, params) => {
    let text = entries[key] || fallback || key;
    if (params) {
      Object.keys(params).forEach((name) => {
        text = text.replace(new RegExp("\\{\\s*\\$?\\s*" + name + "\\s*\\}", "g"), String(params[name]));
      });
    }
    return text;
  };
}
function makeElement(id) {
  return {
    id, value: "", textContent: "", innerHTML: "", hidden: false, className: "", attrs: {}, dataset: {},
    classList: { _s: {}, add(c) { this._s[c] = true; }, remove(c) { this._s[c] = false; }, toggle(c, f) { this._s[c] = f == null ? !this._s[c] : !!f; }, contains(c) { return !!this._s[c]; } },
    setAttribute(k, v) { this.attrs[k] = String(v); },
    getAttribute(k) { return Object.prototype.hasOwnProperty.call(this.attrs, k) ? this.attrs[k] : null; },
    addEventListener(type, fn) { (this.listeners = this.listeners || {})[type] = fn; },
    querySelector() { return null; }, querySelectorAll() { return []; }, closest() { return null; }, scrollIntoView() {},
  };
}

// --- 3. Colleague page localization and live locale switch ---
const colleagueHtml = read("botui/ui/suite/settings/sample-colleague.html");
assert.ok(colleagueHtml.includes('data-i18n-document-title="sample-colleague-document-title"'));
assert.ok(colleagueHtml.includes('i18n.js'));
(async () => {
  let locale = "pt-BR";
  const ids = {};
  ["sign-in-card", "workspace-card", "workspace-title", "workspace-role", "workspace-summary",
    "workspace-status", "workspace-error", "sign-in-error", "sign-in-status", "run-id",
    "sign-in-email", "sign-in-password", "sign-in-btn", "sign-out-btn", "workspace-drive",
    "workspace-records"].forEach((id) => { ids[id] = makeElement(id); });
  ids["run-id"].value = "run-1";
  ids["sign-in-email"].value = "review@run-1.sample.invalid";
  ids["sign-in-password"].value = "Gb!oneTimeSecret9aA";
  const listeners = {};
  const document = {
    readyState: "complete", getElementById(id) { return ids[id] || null; }, querySelector() { return null; },
    addEventListener(type, fn) { (listeners[type] = listeners[type] || []).push(fn); },
    createElement() { return { click() {}, setAttribute() {} }; }, body: { appendChild() {}, removeChild() {} },
  };
  const session = {};
  const fetchCalls = [];
  const window = {
    location: { search: "?run=run-1" }, navigator: {},
    i18n: { getLocale: () => locale, translatePage() {} },
    gbT: (key, fallback, params) => translateMap(locale)(key, fallback, params),
    sessionStorage: { getItem: (k) => session[k] || null, setItem: (k, v) => { session[k] = String(v); }, removeItem: (k) => { delete session[k]; } },
    localStorage: { getItem: () => locale, setItem() {}, removeItem() {} },
    EventSource: function EventSource(url) { this.url = url; this.close = () => {}; this.addEventListener = () => {}; },
    addEventListener(type, fn) { (listeners["win:" + type] = listeners["win:" + type] || []).push(fn); },
    prompt() { return "Corrigir"; }, atob: (s) => Buffer.from(s, "base64").toString("binary"),
    Blob: function Blob() {}, URL: { createObjectURL() { return "blob:x"; }, revokeObjectURL() {} },
  };
  window.document = document;
  window.window = window;
  window.fetch = async (url, init) => {
    const method = (init && init.method) || "GET";
    fetchCalls.push({ url, method, headers: (init && init.headers) || {}, body: init && init.body ? JSON.parse(init.body) : null });
    const payload = (status, data) => ({ ok: status >= 200 && status < 300, status, async text() { return JSON.stringify(data); } });
    if (url === "/api/settings/sample/sign-in" && method === "POST") return payload(200, { ok: true, token: "gbs_token", run_id: "run-1", role: "review" });
    if (url.endsWith("/status")) return payload(200, { ok: true, role: "review", run: { id: "run-1", company: "Colégio Farol", case_id: "EDU-126", status: "active", revision: 2 } });
    if (url.endsWith("/drive")) return payload(200, { ok: true, enabled: true, folders: ["Turmas"], files: [{ path: "Turmas/planilha.xlsx", filename: "planilha.xlsx", version: 1, size: 99 }] });
    if (url.endsWith("/records")) return payload(200, { ok: true, role: "review", records: [{ id: "r1", app_id: "approvals", key: "pending", payload: { title: "Revisão", status: "pending" } }, { id: "r2", app_id: "tasks", key: "delegated", payload: { title: "Tarefa", status: "todo" } }] });
    throw new Error(`unexpected ${method} ${url}`);
  };
  const sandbox = { window, document, console, JSON, String, Number, Object, Array, Boolean, RegExp, Date, Error, Promise, Map, Set, isFinite, encodeURIComponent, decodeURIComponent, parseFloat, parseInt, setTimeout, clearTimeout, URLSearchParams, Uint8Array, Buffer };
  vm.createContext(sandbox);
  vm.runInContext(read("botui/ui/suite/settings/sample-colleague.js"), sandbox, { filename: "sample-colleague.js" });
  (listeners.click || []).forEach((fn) => fn({ target: { closest: (sel) => sel === "#sign-in-btn" ? {} : null } }));
  await new Promise((r) => setTimeout(r, 30));
  assert.ok(ids["workspace-drive"].innerHTML.includes("Cópias de trabalho no Drive"), "pt-BR drive title");
  assert.ok(ids["workspace-drive"].innerHTML.includes("Célula verificada"), "pt-BR checked cell");
  assert.ok(ids["workspace-drive"].innerHTML.includes("Salvar célula"), "pt-BR save cell");
  assert.ok(ids["workspace-records"].innerHTML.includes("Registros da jornada"), "pt-BR records heading");
  assert.ok(ids["workspace-records"].innerHTML.includes("Aprovar"), "pt-BR approve action");
  assert.ok(ids["workspace-records"].innerHTML.includes("Concluir"), "pt-BR complete action");
  assert.ok(!ids["workspace-drive"].innerHTML.includes("Drive working copies"), "no hardcoded English drive title");
  locale = "zh-CN";
  (listeners["win:localeChanged"] || []).forEach((fn) => fn({ detail: { locale } }));
  await new Promise((r) => setTimeout(r, 30));
  assert.ok(ids["workspace-drive"].innerHTML.includes("Drive 工作副本"), "zh-CN drive title after switch");
  assert.ok(ids["workspace-drive"].innerHTML.includes("保存单元格"), "zh-CN save cell after switch");
  assert.ok(ids["workspace-records"].innerHTML.includes("工作日记录"), "zh-CN records heading after switch");
  assert.ok(ids["workspace-records"].innerHTML.includes("批准"), "zh-CN approve action after switch");

  // --- 4. Settings Sample modes, metadata and mixed-locale switch ---
  let settingsLocale = "pt-BR";
  const settingsIds = {};
  [
    "sample-section", "sample-current-locale", "sample-error", "sample-global-retry", "sample-status",
    "sample-templates", "sample-filter-empty", "sample-preview-card", "sample-preview-name",
    "sample-preview-meta", "sample-preview-task", "sample-preview-items", "sample-preview-counts",
    "sample-apply-btn", "sample-cancel-btn", "sample-retry-btn", "sample-all-toggle",
    "sample-affected-apps", "sample-active-card", "sample-active-items", "sample-active-empty",
    "sample-active-locale", "sample-use-current-language", "sample-detail-card", "sample-detail-title",
    "sample-detail-body", "sample-detail-close", "sample-search-input", "sample-select-all",
    "sample-clear-all", "sample-mode-full", "sample-mode-customize",
  ].forEach((id) => { settingsIds[id] = makeElement(id); });
  const settingsListeners = {};
  const settingsDocument = {
    readyState: "loading", getElementById(id) { return settingsIds[id] || null; },
    querySelector() { return null; }, addEventListener() {}, dispatchEvent() {},
  };
  const settingsWindow = {
    i18n: { getLocale: () => settingsLocale, translatePage() {} },
    gbT: (key, fallback, params) => translateMap(settingsLocale)(key, fallback, params),
    location: { pathname: "/suite/settings/index.html", origin: "http://localhost", href: "http://localhost/suite/settings/index.html" },
    navigator: { language: "pt-BR" },
    localStorage: { getItem: () => settingsLocale, setItem() {}, removeItem() {} },
    sessionStorage: { getItem: () => null, setItem() {}, removeItem() {}, key() { return null; }, length: 0 },
    addEventListener(type, fn) { (settingsListeners[type] = settingsListeners[type] || []).push(fn); },
    dispatchEvent() {}, CustomEvent: function CustomEvent(type, init) { this.type = type; this.detail = init && init.detail; },
  };
  settingsWindow.document = settingsDocument;
  settingsWindow.window = settingsWindow;
  const availability = {};
  for (const group of ["collaboration", "work", "xrm", "billing", "store", "support", "utilities", "creative", "development", "operations"]) {
    availability[group] = { id: group, available: true, enabled: true, reason: "", apps: [] };
  }
  const previewFor = (loc) => ({
    template: "education", template_name: catalogs[loc]["sample-template-education-name"],
    task: catalogs[loc]["sample-template-education-task"], locale: loc,
    groups: Object.keys(availability), examples: [], company: "Colégio Farol", case_id: "EDU-126",
    staff: [{ name: "Clara Vale", role: "operations" }, { name: "Raul Pina", role: "review" }],
    next_meeting: "2026-09-16T11:00:00", next_meeting_time: "11:00", preview_only: true,
  });
  let settingsState = {
    template: null, groups: [], revision: 0, locale: null, display_locale: "pt-BR",
    last_template: null, group_availability: availability, examples: [],
    templates: [{ id: "education", name: catalogs["pt-BR"]["sample-template-education-name"],
      task: catalogs["pt-BR"]["sample-template-education-task"], company: "Colégio Farol", case_id: "EDU-126",
      staff: [{ name: "Clara Vale", role: "operations" }, { name: "Raul Pina", role: "review" }],
      next_meeting: "2026-09-16T11:00:00", next_meeting_time: "11:00" }],
  };
  const settingsCalls = [];
  settingsWindow.fetch = async (url, init) => {
    const method = (init && init.method) || "GET";
    const headers = (init && init.headers) || {};
    const body = init && init.body ? JSON.parse(init.body) : null;
    settingsCalls.push({ url, method, headers, body });
    const respond = (status, data) => ({ ok: status >= 200 && status < 300, status, headers: { get() { return null; } }, async text() { return JSON.stringify(data); } });
    const loc = headers["X-Locale"] || settingsLocale;
    if (url === "/api/settings/sample" && method === "GET") {
      return respond(200, Object.assign({}, settingsState, {
        display_locale: loc,
        templates: [{ id: "education", name: catalogs[loc]["sample-template-education-name"],
          task: catalogs[loc]["sample-template-education-task"], company: "Colégio Farol", case_id: "EDU-126",
          staff: [{ name: "Clara Vale", role: "operations" }, { name: "Raul Pina", role: "review" }],
          next_meeting: "2026-09-16T11:00:00", next_meeting_time: "11:00" }],
      }));
    }
    if (url.startsWith("/api/settings/sample/preview")) return respond(200, previewFor(loc));
    if (url === "/api/settings/sample" && method === "PUT") {
      settingsState = Object.assign({}, settingsState, {
        template: body.template, groups: body.groups, revision: settingsState.revision + 1,
        locale: loc, display_locale: loc, last_template: body.template,
      });
      return respond(200, Object.assign({}, settingsState, {
        display_locale: loc, examples: previewFor(loc).examples,
        templates: [{ id: "education", name: catalogs[loc]["sample-template-education-name"],
          task: catalogs[loc]["sample-template-education-task"], company: "Colégio Farol", case_id: "EDU-126",
          staff: [{ name: "Clara Vale", role: "operations" }, { name: "Raul Pina", role: "review" }],
          next_meeting: "2026-09-16T11:00:00", next_meeting_time: "11:00" }],
        state: { template: settingsState.template, groups: settingsState.groups, revision: settingsState.revision, locale: loc, last_template: body.template },
      }));
    }
    throw new Error(`unexpected settings fetch ${method} ${url}`);
  };
  const settingsSandbox = {
    window: settingsWindow, document: settingsDocument, console, JSON, String, Number, Object, Array, Boolean,
    RegExp, Date, Error, Promise, Map, Set, isFinite, encodeURIComponent, decodeURIComponent, parseFloat,
    parseInt, setTimeout, clearTimeout,
  };
  vm.createContext(settingsSandbox);
  vm.runInContext(read("botui/ui/suite/settings/settings-sample.js"), settingsSandbox, { filename: "settings-sample.js" });
  const api = settingsWindow.GBSettingsSample;
  await api.load();
  const cardHtml = settingsIds["sample-templates"].innerHTML;
  assert.ok(cardHtml.includes("Colégio Farol"), "card shows company name");
  assert.ok(cardHtml.includes("Clara Vale"), "card shows colleagues");
  assert.ok(cardHtml.includes("11:00"), "card shows next meeting time");
  api.selectTemplate("education");
  await api.preview();
  assert.deepStrictEqual(Array.from(api.state.draft.groups), Object.keys(availability), "Full workday selects every available group by default");
  assert.strictEqual(api.state.mode, "full");
  assert.ok(api.state.preview && api.state.preview.groups.length === 10, "preview reflects full workday");
  const previewMeta = settingsIds["sample-preview-meta"].textContent;
  assert.ok(previewMeta.includes("Colégio Farol") && previewMeta.includes("Clara Vale") && previewMeta.includes("11:00"),
    "preview shows company, colleagues and next meeting");
  await api.setMode("customize");
  assert.deepStrictEqual(Array.from(api.state.draft.groups), ["collaboration", "work", "billing", "utilities"],
    "Customize restores suggested groups");
  await api.setMode("full");
  const applied = await api.apply();
  assert.strictEqual(applied, true);
  assert.strictEqual(settingsCalls.filter((c) => c.method === "PUT").pop().body.groups.length, 10, "PUT starts full workday");
  settingsLocale = "zh-CN";
  (settingsListeners["i18n:localeChanged"] || []).forEach((fn) => fn({ detail: { locale: settingsLocale } }));
  await new Promise((r) => setTimeout(r, 20));
  assert.ok(settingsIds["sample-templates"].innerHTML.includes("教育"), "templates follow zh-CN immediately");
  assert.ok(!settingsIds["sample-templates"].innerHTML.includes("Educação"), "stale pt-BR template name is cleared on locale switch");
  assert.ok(settingsIds["sample-apply-btn"].textContent.includes("开始工作日"), "button copy follows zh-CN");
  api.selectTemplate("education");
  await api.preview();
  assert.ok(settingsIds["sample-preview-name"].textContent.includes("教育"), "preview title follows zh-CN");
  assert.ok(settingsIds["sample-preview-task"].textContent.includes("打开班级文件夹"), "preview task follows zh-CN");
  assert.ok(settingsIds["sample-preview-meta"].textContent.includes("Clara Vale"), "preview metadata stays visible");

  // --- 5. Normal-app sample panel bridge ---
  const body = makeNode("body");
  const containers = [];
  function addContainer(appId, params) {
    const windowEl = makeNode("div"); windowEl.id = `window-${appId}-${containers.length}`;
    const hostBody = makeNode("div"); hostBody.attrs["data-gb-window-app"] = appId; hostBody.__gbWindowParams = params || {};
    const content = makeNode("div"); content.className = "gb-window-content";
    const root = makeNode("div"); root.attrs["data-gb-app"] = appId === "drive" ? "explorer" : appId === "sheet" ? "sheets" : appId;
    if (appId === "drive") root.id = "drive-app"; if (appId === "sheet") root.id = "sheet-app";
    windowEl.appendChild(hostBody); hostBody.appendChild(content); content.appendChild(root);
    body.appendChild(windowEl);
    content.__root = root; content.__host = hostBody;
    containers.push(content);
    return content;
  }
  const bridgeListeners = {};
  const bridgeDocument = {
    readyState: "complete", body,
    querySelectorAll(sel) { return sel === ".gb-window-content" ? containers : []; },
    getElementById() { return null; },
    createElement(tag) { return makeNode(tag); },
    addEventListener(type, fn) { (bridgeListeners[type] = bridgeListeners[type] || []).push(fn); },
  };
  let activeState = {
    template: "education", groups: ["collaboration", "work"], revision: 2,
    run: { id: "run-1", template: "education", company: "Colégio Farol", case_id: "EDU-126", status: "active", revision: 2, enabled_groups: ["collaboration", "work"] },
  };
  const bridgeCalls = [];
  const bridgeWindow = {
    location: { search: "" }, navigator: {}, localStorage: { getItem: () => "en" },
    i18n: { getLocale: () => "en" }, gbT: (key, fallback, params) => translateMap("en")(key, fallback, params),
    addEventListener(type, fn) { (bridgeListeners["win:" + type] = bridgeListeners["win:" + type] || []).push(fn); },
    atob: (s) => Buffer.from(s, "base64").toString("binary"), Blob: function Blob() {},
    URL: { createObjectURL() { return "blob:x"; }, revokeObjectURL() {} },
  };
  bridgeWindow.document = bridgeDocument;
  bridgeWindow.window = bridgeWindow;
  bridgeWindow.fetch = async (url, init) => {
    const method = (init && init.method) || "GET";
    const bodyJson = init && init.body ? JSON.parse(init.body) : null;
    bridgeCalls.push({ url, method, body: bodyJson });
    const respond = (status, data) => ({ ok: status >= 200 && status < 300, status, async text() { return JSON.stringify(data); } });
    if (url === "/api/settings/sample" && method === "GET") return respond(200, activeState);
    if (url.startsWith("/api/settings/sample/runs/run-1/records?app=")) {
      const app = decodeURIComponent(url.split("app=")[1]);
      const map = {
        mail: [{ id: "m1", app_id: "mail", key: "inbox-request", payload: { folder: "INBOX", subject: "EDU-126 Revisão", body: "Corpo", attachments: [{}, {}], decision_due_at: "2026-09-16T16:00:00" } }],
        tasks: [{ id: "t1", app_id: "tasks", key: "review-task", payload: { title: "Revisar pasta", status: "in_progress", due_at: "2026-09-16T16:00:00" } }],
        approvals: [{ id: "a1", app_id: "approvals", key: "returned-exception", payload: { title: "Exceção", status: "returned", reason: "Corrigir" } }],
        analytics: [{ id: "d1", app_id: "analytics", key: "dashboard", payload: { checked: 13, planned: 16, pending: 3, tasks_completed: 1, tasks_pending: 3, approvals_pending: 1, approvals_returned: 1, approvals_approved: 1, mail_unread: 1, files: 8 } }],
        drive: [{ id: "dr1", app_id: "drive", key: "folders", payload: { folders: ["Turmas"] } }],
        sheet: [{ id: "s1", app_id: "sheet", key: "tracker", record_type: "sheet.workbook", payload: { title: "Planilha", file_path: "Casos atuais/EDU-126.xlsx", rows: [{ row: 8, item: "Turmas", planned: 16, checked: 12, pending: 4 }], totals: { checked: 12, planned: 16, pending: 4 } } }],
      };
      return respond(200, { ok: true, records: map[app] || [] });
    }
    if (url === "/api/settings/sample/runs/run-1/drive") return respond(200, { ok: true, enabled: true, folders: ["Turmas"], files: [{ path: "Turmas/EDU-126.xlsx", filename: "EDU-126.xlsx", version: 1, size: 99 }] });
    if (url.includes("/records/") && url.endsWith("/transition") && method === "POST") return respond(200, { ok: true, duplicate: false, record: {} });
    if (url.endsWith("/drive/update") && method === "POST") return respond(200, { ok: true, duplicate: false });
    throw new Error(`unexpected bridge fetch ${method} ${url}`);
  };
  const bridgeSandbox = {
    window: bridgeWindow, document: bridgeDocument, console, JSON, String, Number, Object, Array, Boolean,
    RegExp, Date, Error, Promise, Map, Set, isFinite, encodeURIComponent, decodeURIComponent, parseFloat,
    parseInt, setTimeout, clearTimeout, WeakMap, Uint8Array, Buffer,
    MutationObserver: function MutationObserver() { this.observe = () => {}; },
  };
  vm.createContext(bridgeSandbox);
  vm.runInContext(read("botui/ui/suite/js/sample-app-bridge-render.js"), bridgeSandbox, { filename: "sample-app-bridge-render.js" });
  vm.runInContext(read("botui/ui/suite/js/sample-app-bridge.js"), bridgeSandbox, { filename: "sample-app-bridge.js" });
  const bridge = bridgeWindow.GBSampleAppBridge;
  const mailC = addContainer("mail", { sample: "education", sample_group: "collaboration" });
  const tasksC = addContainer("tasks", { sample: "education", sample_group: "work" });
  const apprC = addContainer("approvals", { sample: "education", sample_group: "work" });
  const analyticsC = addContainer("analytics", { sample: "education", sample_group: "work" });
  const driveC = addContainer("drive", { sample: "education", sample_group: "collaboration" });
  const sheetC = addContainer("sheet", { sample: "education", sample_group: "collaboration" });
  bridge.sync(true);
  await new Promise((r) => setTimeout(r, 50));
  const panel = (c) => c.children.find((n) => String(n.className).includes("gb-sample-app-panel"));
  for (const c of [mailC, tasksC, apprC, analyticsC, driveC, sheetC]) {
    assert.ok(panel(c), `${c.__host.attrs["data-gb-window-app"]} sample panel rendered`);
    assert.ok(panel(c).innerHTML.includes("Colégio Farol"), "panel carries sample label company");
  }
  assert.ok(panel(mailC).innerHTML.includes("EDU-126 Revisão") && panel(mailC).innerHTML.includes("Attachments: 2"), "mail sample records");
  assert.ok(panel(tasksC).innerHTML.includes("Revisar pasta") && panel(tasksC).innerHTML.includes('data-sample-transition="complete"'), "tasks sample records + action");
  assert.ok(panel(apprC).innerHTML.includes("Exceção") && panel(apprC).innerHTML.includes('data-sample-transition="resubmit"'), "approvals sample records + learner resubmit");
  assert.ok(panel(analyticsC).innerHTML.includes("13") && panel(analyticsC).innerHTML.includes("Approvals pending"), "analytics sample dashboard");
  assert.ok(panel(driveC).innerHTML.includes("Turmas/EDU-126.xlsx") && panel(driveC).innerHTML.includes("data-sample-download"), "drive sample files");
  assert.ok(panel(sheetC).innerHTML.includes("Casos atuais/EDU-126.xlsx") && panel(sheetC).innerHTML.includes("data-sample-cell-save"), "sheet sample tracker");
  // click actions on sample panels
  const clickTarget = (container, attrs, panelClosest) => ({
    closest(sel) {
      if (sel === ".gb-sample-app-panel") return panelClosest;
      if (attrs[sel]) return { getAttribute: (name) => attrs[sel][name] };
      return null;
    },
  });
  const tasksPanel = panel(tasksC);
  (bridgeListeners.click || []).forEach((fn) => fn({ target: clickTarget(tasksC, {
    "[data-sample-transition]": { "data-sample-key": "review-task", "data-sample-transition": "complete" },
  }, tasksPanel) }));
  const sheetPanel = panel(sheetC);
  (bridgeListeners.click || []).forEach((fn) => fn({ target: clickTarget(sheetC, {
    "[data-sample-cell-save]": { "data-sample-cell-save": "Casos atuais/EDU-126.xlsx" },
  }, sheetPanel) }));
  await new Promise((r) => setTimeout(r, 40));
  const transitionCall = bridgeCalls.find((c) => c.url.endsWith("/records/review-task/transition"));
  assert.ok(transitionCall && transitionCall.body.action === "complete", "task complete posts sample transition");
  const updateCall = bridgeCalls.find((c) => c.url.endsWith("/drive/update"));
  assert.ok(updateCall && updateCall.body.cell === "E8" && updateCall.body.value === 13, "sheet save posts sample workbook cell update");
  // mismatch and off states never expose another company
  const mismatchC = addContainer("mail", { sample: "finance", sample_group: "collaboration" });
  bridge.sync(true);
  await new Promise((r) => setTimeout(r, 30));
  assert.ok(panel(mismatchC).innerHTML.includes("different company"), "stale company link shows mismatch, not old company");
  activeState = Object.assign({}, activeState, { run: Object.assign({}, activeState.run, { status: "suspended" }) });
  const offC = addContainer("mail", { sample: "education", sample_group: "collaboration" });
  bridge.sync(true);
  await new Promise((r) => setTimeout(r, 30));
  assert.ok(panel(offC).innerHTML.includes("No active sample workday"), "suspended run shows no active state");
  const noSampleC = addContainer("mail", {});
  bridge.sync(true);
  await new Promise((r) => setTimeout(r, 20));
  assert.ok(!panel(noSampleC), "normal app window without sample params stays untouched");

  console.log("issue 4244 UAT gap offline regression: PASS");
})().catch((error) => {
  console.error(error && error.stack ? error.stack : error);
  process.exit(1);
});
