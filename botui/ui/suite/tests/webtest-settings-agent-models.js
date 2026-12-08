"use strict";

// Stub-DOM UI test for #3260 — Settings › AI accounts › per-agent model
// toggles. No browser, no network: the shipped modules run over a minimal DOM
// (settings-panel-stub-dom.js) and `fetch` records every request, so the
// assertions read exactly what the panel renders and exactly what it posts.
//
// The contract under test (read from the Rust router, asserted at the end):
//   GET  /api/ai-accounts/:provider/models           -> { models:[{id,label,enabled,default}] }
//   PUT  /api/ai-accounts/:provider/models {"enabled":[...]}
//        -> user_llm_accounts.metadata.enabled_models is replaced, then read back.

var fs = require("fs");
var path = require("path");
var vm = require("vm");
var stub = require("./settings-panel-stub-dom.js");

var SUITE = path.resolve(__dirname, "..");
var SETTINGS = path.join(SUITE, "settings");
var REPO = path.resolve(SUITE, "..", "..", "..");
var LOCALES = path.join(REPO, "botlib", "locales");
var LOCALE_IDS = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

var PASS = 0;
var FAIL = 0;
function check(name, ok, detail) {
  if (ok) { PASS++; console.log("[PASS] " + name); }
  else { FAIL++; console.log("[FAIL] " + name + (detail ? " — " + detail : "")); }
}
function read(file) { return fs.readFileSync(file, "utf8"); }
var flush = stub.flush;

// ── fixtures and recording sandbox ───────────────────────────────────────
var MODELS = [
  { id: "default", label: "Default", default: true },
  { id: "opus", label: "Opus 5", default: false },
  { id: "haiku", label: "Haiku 4", default: false }
];
function snapshotPayload(enabled) {
  var models = MODELS.map(function (model) {
    return {
      id: model.id,
      label: model.label,
      enabled: enabled.indexOf(model.id) >= 0,
      default: model.default
    };
  });
  return {
    provider: "claude-code",
    label: "Claude Code",
    default_id: "default",
    enabled_count: models.filter(function (row) { return row.enabled; }).length,
    total: models.length,
    models: models
  };
}

function boot(responses) {
  var dom = stub.makeDom();
  var log = [];
  var timers = [];
  var storage = {};

  function fakeFetch(url, config) {
    var options = config || {};
    var entry = {
      path: String(url),
      method: options.method || "GET",
      body: options.body == null ? null : String(options.body),
      headers: options.headers || {}
    };
    log.push(entry);
    var answer = responses[entry.path];
    if (typeof answer === "function") answer = answer(entry);
    answer = answer || {};
    var status = answer.status || 200;
    return Promise.resolve({
      ok: status < 400,
      status: status,
      json: function () { return Promise.resolve(answer.body === undefined ? {} : answer.body); }
    });
  }

  var win = {
    document: dom.document,
    location: { href: "http://localhost:3000/settings", hash: "#ai-accounts", pathname: "/settings", search: "" },
    navigator: { language: "en" },
    gbT: function (key, fallback) { return fallback || key; },
    fetch: fakeFetch,
    localStorage: {
      getItem: function (key) { return Object.prototype.hasOwnProperty.call(storage, key) ? storage[key] : null; },
      setItem: function (key, value) { storage[key] = String(value); },
      removeItem: function (key) { delete storage[key]; }
    },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    setTimeout: function (fn) { timers.push(fn); return timers.length; },
    clearTimeout: function (id) { if (id) timers[id - 1] = null; },
    addEventListener: function () {},
    removeEventListener: function () {}
  };
  win.window = win;
  var box = {
    window: win,
    document: dom.document,
    localStorage: win.localStorage,
    sessionStorage: win.sessionStorage,
    fetch: fakeFetch,
    setTimeout: win.setTimeout,
    clearTimeout: win.clearTimeout,
    navigator: win.navigator,
    Promise: Promise,
    JSON: JSON,
    Error: Error,
    String: String,
    Number: Number,
    Array: Array,
    Object: Object,
    Math: Math,
    Set: Set,
    console: { log: function () {}, warn: function () {}, error: function () {} }
  };
  vm.createContext(box);
  dom.body.appendChild(dom.element("div", { id: "ai-accounts-list" }));
  dom.body.appendChild(dom.element("div", { id: "ai-accounts-status" }));
  return {
    dom: dom,
    win: win,
    log: log,
    runTimers: function () {
      var due = timers.filter(function (fn) { return !!fn; });
      timers = [];
      due.forEach(function (fn) { fn(); });
      return due.length;
    },
    load: function (files) {
      files.forEach(function (file) {
        vm.runInContext(read(path.join(SETTINGS, file)), box, { filename: file });
      });
      return win.loadAiAccounts();
    }
  };
}

function modelsRoute(initialEnabled, putStatus) {
  return function (entry) {
    if (entry.method === "GET") return { body: snapshotPayload(initialEnabled) };
    if (putStatus) return { status: putStatus, body: { error: "boom" } };
    var posted = JSON.parse(entry.body || "{}");
    return { body: snapshotPayload(posted.enabled || []) };
  };
}
function linkedAccounts() {
  return { body: { accounts: [{ provider: "claude-code", status: "linked", account_email: "a@b.c", plan: "Max" }] } };
}
function inputs(dom) {
  return dom.document.querySelectorAll("input[data-ai-model-id]");
}
function inputBy(dom, id) {
  return inputs(dom).filter(function (n) { return n.getAttribute("data-ai-model-id") === id; })[0] || null;
}
function flip(dom, id, on) {
  var input = inputBy(dom, id);
  if (!input) return false;
  input.checked = on;
  input.dispatch("change");
  return true;
}
function putsOf(env) {
  return env.log.filter(function (e) { return e.method === "PUT"; });
}

async function scenarioToggles() {
  console.log("-- linked account: toggles render, flip posts the documented body --");
  var env = boot({
    "/api/ai-accounts": linkedAccounts,
    "/api/ai-accounts/claude-code/models": modelsRoute(["default", "opus"])
  });
  env.load(["settings-ai-agent-models.js", "settings-ai-accounts.js"]);
  await flush();
  await flush();

  check("panel reads GET /api/ai-accounts", env.log[0] && env.log[0].path === "/api/ai-accounts" && env.log[0].method === "GET");
  check("panel reads GET .../models for the linked agent",
    env.log.some(function (e) { return e.path === "/api/ai-accounts/claude-code/models" && e.method === "GET"; }),
    JSON.stringify(env.log.map(function (e) { return e.method + " " + e.path; })));

  var boxes = inputs(env.dom);
  check("one row per reported model", boxes.length === 3, String(boxes.length));
  check("rows keep the server order",
    boxes.map(function (n) { return n.getAttribute("data-ai-model-id"); }).join(",") === "default,opus,haiku",
    boxes.map(function (n) { return n.getAttribute("data-ai-model-id"); }).join(","));
  check("a switched-on model renders checked", inputBy(env.dom, "default").checked === true);
  check("the switched-off model renders unchecked", inputBy(env.dom, "haiku").checked === false);
  var counter = env.dom.document.querySelector("[data-ai-models-count]");
  check("counter is filled from the payload", counter && counter.textContent.trim() === "2 of 3 on", counter && counter.textContent);
  var defaultRow = env.dom.document.querySelector('[data-ai-model-row="claude-code/default"]');
  check("the agent's default model is named and badged",
    defaultRow && defaultRow.textContent.indexOf("Agent default") >= 0 && defaultRow.textContent.indexOf("Default") >= 0,
    defaultRow && defaultRow.textContent);
  var hint = env.dom.document.querySelector("[data-ai-models-off-hint]");
  check("the panel says what a switched-off model does in chat",
    hint && hint.textContent.indexOf("refused as switched off") >= 0, hint && hint.textContent);

  // two flips before the debounce fires: the payload must be the whole set
  flip(env.dom, "haiku", true);
  flip(env.dom, "opus", false);
  env.runTimers();
  await flush();
  await flush();

  var puts = putsOf(env);
  check("saving posts once, to PUT /api/ai-accounts/claude-code/models",
    puts.length === 1 && puts[0].path === "/api/ai-accounts/claude-code/models",
    JSON.stringify(puts.map(function (e) { return e.path; })));
  var body = puts.length ? JSON.parse(puts[0].body) : {};
  check("the body is exactly the documented contract", JSON.stringify(Object.keys(body)) === '["enabled"]', JSON.stringify(body));
  check("enabled_models is replaced, not appended", JSON.stringify(body.enabled) === '["default","haiku"]', JSON.stringify(body.enabled));
  check("no duplicate id in the payload",
    new Set(body.enabled).size === body.enabled.length && body.enabled.length === 2,
    JSON.stringify(body.enabled));
  check("the read-back repaints the switches",
    inputBy(env.dom, "haiku").checked === true && inputBy(env.dom, "opus").checked === false);
  var saved = env.dom.document.querySelector('[data-ai-models-msg="claude-code"]');
  check("the panel reports the save in a status region",
    saved && saved.textContent === "Saved." && saved.getAttribute("role") === "status",
    saved && saved.textContent);

  // a third flip rebuilds the payload from the full state, never from the
  // previous body (which would grow by an id per save)
  flip(env.dom, "opus", true);
  env.runTimers();
  await flush();
  await flush();
  var second = JSON.parse(putsOf(env)[1].body);
  check("the second save carries the full set once, not the union of saves",
    JSON.stringify(second.enabled) === '["default","opus","haiku"]', JSON.stringify(second.enabled));
  var allBodies = putsOf(env).map(function (e) { return JSON.parse(e.body).enabled; });
  check("every saved payload has unique ids and at most one entry per model",
    allBodies.every(function (ids) { return new Set(ids).size === ids.length && ids.length <= 3; }),
    JSON.stringify(allBodies));
}

async function scenarioSaveFailure() {
  console.log("-- a refused save restores the previous state --");
  var env = boot({
    "/api/ai-accounts": linkedAccounts,
    "/api/ai-accounts/claude-code/models": modelsRoute(["default", "opus"], 500)
  });
  env.load(["settings-ai-agent-models.js", "settings-ai-accounts.js"]);
  await flush();
  await flush();

  flip(env.dom, "haiku", true);
  env.runTimers();
  await flush();
  await flush();

  check("the failed PUT happened", putsOf(env).length === 1);
  var msg = env.dom.document.querySelector('[data-ai-models-msg="claude-code"]');
  check("the failure is announced as an alert",
    msg && msg.getAttribute("role") === "alert" && msg.getAttribute("aria-live") === "assertive",
    msg && msg.getAttribute("role"));
  check("the failure text is typed and carries the server reason",
    msg && msg.textContent.indexOf("Could not save:") === 0 && msg.textContent.indexOf("boom") >= 0,
    msg && msg.textContent);
  check("the switch the user flipped is restored",
    inputBy(env.dom, "haiku").checked === false && inputBy(env.dom, "opus").checked === true);
  var counter = env.dom.document.querySelector("[data-ai-models-count]");
  check("the counter is restored with the switches", counter && counter.textContent.trim() === "2 of 3 on", counter && counter.textContent);
}

async function scenarioNoAccount() {
  console.log("-- no account linked: an explanation, not an empty box --");
  var env = boot({
    "/api/ai-accounts": { body: { accounts: [{ provider: "claude-code", status: "off" }] } }
  });
  env.load(["settings-ai-agent-models.js", "settings-ai-accounts.js"]);
  await flush();
  await flush();

  var badge = env.dom.document.querySelector('[data-ai-status="claude-code"]');
  check("the account is shown as not connected", badge && badge.textContent === "Not connected", badge && badge.textContent);
  var box = env.dom.document.querySelector('[data-ai-models="claude-code"]');
  check("the model box still exists", !!box);
  var body = box && box.querySelector("[data-ai-models-body]");
  check("the box explains the state instead of staying empty",
    body && body.textContent.indexOf("No account is linked for this agent yet.") === 0,
    body && body.textContent);
  check("no toggle is rendered without an account", inputs(env.dom).length === 0, String(inputs(env.dom).length));
  /* #3260: an unlinked agent's catalogue IS read now (the server answers it
     without a link check) so the panel can show it read-only. What must never
     happen while unlinked is a WRITE — see
     webtest-settings-agent-models-unlinked.js for the full read-only contract. */
  check("no write is attempted for an unlinked agent",
    !env.log.some(function (e) { return e.method === "PUT"; }),
    JSON.stringify(env.log.map(function (e) { return e.method + " " + e.path; })));
  var connect = env.dom.document.querySelector('[data-ai-connect="claude-code"]');
  check("the action the explanation points at is on the card", connect && connect.hidden === false);
}

async function scenarioNoModels() {
  console.log("-- linked account that reports no models --");
  var env = boot({
    "/api/ai-accounts": linkedAccounts,
    "/api/ai-accounts/claude-code/models": {
      body: { provider: "claude-code", label: "Claude Code", default_id: "default", enabled_count: 0, total: 0, models: [] }
    }
  });
  env.load(["settings-ai-agent-models.js", "settings-ai-accounts.js"]);
  await flush();
  await flush();

  var container = env.dom.document.querySelector('[data-ai-models="claude-code"]');
  var body = container && container.querySelector("[data-ai-models-body]");
  check("an empty list has its own sentence",
    body && body.textContent.trim() === "The agent reported no models.", body && body.textContent.trim());
  check("no toggle is invented", inputs(env.dom).length === 0);
  var counter = env.dom.document.querySelector("[data-ai-models-count]");
  check("the counter stays empty", counter && counter.textContent.trim() === "");
}

function scenarioContract() {
  console.log("-- contract, refusal and catalogs --");
  var router = read(path.join(REPO, "botserver", "src", "main_module", "routes", "ai_accounts.rs"));
  var handlers = read(path.join(REPO, "botserver", "src", "main_module", "routes", "ai_accounts", "models.rs"));
  var store = read(path.join(REPO, "botserver", "src", "core", "ai_accounts", "models.rs"));
  check("the router serves GET+PUT on the models route",
    router.indexOf('"/api/ai-accounts/:provider/models"') >= 0 && router.indexOf("get(list_models).put(save_models)") >= 0);
  check("the handler stores through save_toggles", handlers.indexOf("m::save_toggles(") >= 0);
  check("the store replaces metadata.enabled_models (jsonb merge, not append)",
    store.indexOf("metadata = user_llm_accounts.metadata || jsonb_build_object('enabled_models'") >= 0,
    "expected the ON CONFLICT merge in core/ai_accounts/models.rs");
  var refusal = read(path.join(SUITE, "assistant", "modules", "03g_engine_errors.js"));
  check("chat has a typed refusal for a switched-off model", refusal.indexOf("account_model_off") >= 0);
  check("the refusal sentence points back to Settings", refusal.indexOf("is not switched on for") >= 0);

  var moduleSource = read(path.join(SETTINGS, "settings-ai-agent-models.js"));
  var used = [];
  var re = /\bt\(\s*"([a-z0-9][a-z0-9-]*)"/g;
  var m;
  while ((m = re.exec(moduleSource))) if (used.indexOf(m[1]) < 0) used.push(m[1]);
  ["settings-ai-models-not-linked", "settings-ai-models-off-hint"].forEach(function (key) {
    check("new key " + key + " is in the module", used.indexOf(key) >= 0);
  });
  var missing = [];
  LOCALE_IDS.forEach(function (loc) {
    var catalog = read(path.join(LOCALES, loc, "ui-settings.ftl"));
    used.forEach(function (key) {
      if (catalog.indexOf("\n" + key + " = ") < 0) missing.push(loc + ":" + key);
    });
  });
  check("every key the module asks for exists in all " + LOCALE_IDS.length + " catalogs",
    missing.length === 0, missing.join(", "));
}

(async function main() {
  await scenarioToggles();
  await scenarioSaveFailure();
  await scenarioNoAccount();
  await scenarioNoModels();
  scenarioContract();
  console.log("=".repeat(64));
  console.log("TOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
  console.log("=".repeat(64));
  process.exitCode = FAIL === 0 ? 0 : 1;
})().catch(function (error) {
  console.error("[FAIL] harness crashed: " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
