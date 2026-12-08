"use strict";

// Stub-DOM UI test for #3260, second half: the **unlinked but models known**
// state of Settings › AI accounts.
//
// Why this state exists (read from the server, asserted at the end):
//   GET  /api/ai-accounts                       -> every provider as status:"unlinked"
//                                                  (core/ai_accounts/db.rs:251-261)
//   GET  /api/ai-accounts/:provider/models      -> 200 with the whole catalogue even
//                                                  when nothing is linked: the handler
//                                                  never asks for a linked row
//                                                  (routes/ai_accounts/models.rs:47-58)
//   PUT  /api/ai-accounts/:provider/models      -> accepted, but its switches only reach
//                                                  the chat menu for a linked row
//                                                  (core/ai_accounts/models.rs:217)
//
// So the catalogue is real information the panel used to hide, and a writable
// switch there would be a switch that saves and does nothing. This test pins
// the compromise: show the models, disable the switches, explain why, write
// nothing until the account is connected.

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

// ── fixtures ─────────────────────────────────────────────────────────────
var MODELS = [
  { id: "default", label: "Default", default: true },
  { id: "opus", label: "Opus 5", default: false },
  { id: "haiku", label: "Haiku 4", default: false }
];
function snapshot(enabled) {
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

function boot(accounts, catalogues) {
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
    var answer = (catalogues || {})[entry.path];
    if (typeof answer === "function") answer = answer(entry);
    if (entry.path === "/api/ai-accounts") answer = { body: { accounts: accounts } };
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
    mount: function (provider, status) {
      win.GBSettingsAgentModels.mount(provider, status);
    },
    load: function () {
      ["settings-ai-agent-models.js", "settings-ai-accounts.js"].forEach(function (file) {
        vm.runInContext(read(path.join(SETTINGS, file)), box, { filename: file });
      });
      return win.loadAiAccounts();
    }
  };
}

function inputs(dom) {
  return dom.document.querySelectorAll("input[data-ai-model-id]");
}
function inputBy(dom, id) {
  return inputs(dom).filter(function (n) { return n.getAttribute("data-ai-model-id") === id; })[0] || null;
}
function putsOf(env) {
  return env.log.filter(function (e) { return e.method === "PUT"; });
}
function modelsGets(env) {
  return env.log.filter(function (e) {
    return e.method === "GET" && /\/models$/.test(e.path);
  });
}
function text(env, selector) {
  var node = env.dom.document.querySelector(selector);
  return node ? node.textContent.trim() : null;
}

// ── the state under test ─────────────────────────────────────────────────
async function scenarioPreview() {
  console.log("-- unlinked with a known catalogue: models shown, switches read-only --");
  var env = boot(
    [{ provider: "claude-code", status: "unlinked", account_email: null, plan: null }],
    { "/api/ai-accounts/claude-code/models": { body: snapshot(["default"]) } }
  );
  env.load();
  await flush();
  await flush();

  check("the account is shown as not connected", text(env, '[data-ai-status="claude-code"]') === "Not connected");
  check("the catalogue is read even while unlinked",
    modelsGets(env).length === 1 && modelsGets(env)[0].path === "/api/ai-accounts/claude-code/models",
    JSON.stringify(env.log.map(function (e) { return e.method + " " + e.path; })));

  var rows = inputs(env.dom);
  check("the catalogue is visible instead of hidden", rows.length === 3, String(rows.length));
  check("rows keep the server order",
    rows.map(function (n) { return n.getAttribute("data-ai-model-id"); }).join(",") === "default,opus,haiku",
    rows.map(function (n) { return n.getAttribute("data-ai-model-id"); }).join(","));
  check("the agent default is still named and badged",
    text(env, '[data-ai-model-row="claude-code/default"]').indexOf("Agent default") === 0,
    text(env, '[data-ai-model-row="claude-code/default"]'));

  var box = env.dom.document.querySelector('[data-ai-models="claude-code"]');
  check("the read-only state is marked on the group",
    box && box.querySelector("[data-ai-models-body]").getAttribute("data-ai-models-readonly") === "true");
  check("every switch is disabled",
    rows.every(function (n) { return n.hasAttribute("disabled") && n.getAttribute("aria-disabled") === "true"; }),
    JSON.stringify(rows.map(function (n) { return n.getAttribute("aria-disabled"); })));

  // "no dead switch": a disabled control cannot be flipped, and even a
  // programmatic change (the stub dispatches it) must not write.
  rows.forEach(function (input) { input.checked = !input.checked; input.dispatch("change"); });
  env.runTimers();
  await flush();
  await flush();
  check("no write is attempted while unlinked", putsOf(env).length === 0,
    JSON.stringify(env.log.map(function (e) { return e.method + " " + e.path; })));
  check("a programmatic flip is repainted from the stored truth",
    inputBy(env.dom, "haiku").checked === false && inputBy(env.dom, "opus").checked === false,
    "haiku=" + inputBy(env.dom, "haiku").checked + " opus=" + inputBy(env.dom, "opus").checked);
  check("no save message is announced, so nothing claims to have been saved",
    text(env, '[data-ai-models-msg="claude-code"]') === "",
    text(env, '[data-ai-models-msg="claude-code"]'));

  // the explanation
  var hint = env.dom.document.querySelector("[data-ai-models-preview-hint]");
  check("the panel explains why the switches are read-only",
    hint && hint.hidden === false && hint.textContent.indexOf("only lists models of a connected agent") >= 0,
    hint && ("hidden=" + hint.hidden + " " + hint.textContent));
  var offHint = env.dom.document.querySelector("[data-ai-models-off-hint]");
  check("the linked-only rule is not shown while unlinked", offHint && offHint.hidden === true);
  check("the title does not promise a chat menu entry", text(env, "[data-ai-models-title]") === "Models this agent offers",
    text(env, "[data-ai-models-title]"));
  check("the tip points at the connect button", text(env, "[data-ai-models-tip]").indexOf("Connect the account above") === 0,
    text(env, "[data-ai-models-tip]"));
  check("the counter hides a number the chat menu does not back",
    text(env, "[data-ai-models-count]") === "", text(env, "[data-ai-models-count]"));
  var connect = env.dom.document.querySelector('[data-ai-connect="claude-code"]');
  check("the action the explanation names is on the card", connect && connect.hidden === false);
  var useChat = env.dom.document.querySelector('[data-ai-use-chat="claude-code"]');
  check("'Use in chat' is not offered for an unconnected agent", useChat === null);
}

async function scenarioConnecting() {
  console.log("-- a connecting account is read-only too --");
  var env = boot(
    [
      { provider: "claude-code", status: "connecting" },
      { provider: "codex-cli", status: "unlinked" }
    ],
    {
      "/api/ai-accounts/claude-code/models": { body: snapshot(["default"]) },
      "/api/ai-accounts/codex-cli/models": {
        body: {
          provider: "codex-cli", label: "Codex", default_id: "default", enabled_count: 1, total: 2,
          models: [
            { id: "default", label: "Default", enabled: true, default: true },
            { id: "gpt-6.2-sol", label: "GPT-6.2-Sol", enabled: false, default: false }
          ]
        }
      }
    }
  );
  env.load();
  await flush();
  await flush();

  check("both catalogues are read", modelsGets(env).length === 2,
    JSON.stringify(modelsGets(env).map(function (e) { return e.path; })));
  check("both agents render read-only", inputs(env.dom).every(function (n) { return n.hasAttribute("disabled"); }),
    String(inputs(env.dom).length));
  inputs(env.dom).forEach(function (input) { input.checked = true; input.dispatch("change"); });
  env.runTimers();
  await flush();
  check("no write for either agent", putsOf(env).length === 0,
    JSON.stringify(putsOf(env).map(function (e) { return e.path; })));
}

async function scenarioLinkedAfterPreview() {
  console.log("-- connecting the account makes the same switches writable --");
  var env = boot(
    [{ provider: "claude-code", status: "unlinked" }],
    {
      "/api/ai-accounts/claude-code/models": function (entry) {
        if (entry.method === "GET") return { body: snapshot(["default"]) };
        return { body: snapshot(JSON.parse(entry.body || "{}").enabled || []) };
      }
    }
  );
  env.load();
  await flush();
  await flush();
  check("the preview read the catalogue once", modelsGets(env).length === 1);
  check("the switch started read-only", inputBy(env.dom, "opus").hasAttribute("disabled"));

  env.mount("claude-code", "linked");
  await flush();
  await flush();

  check("linking re-reads the list", modelsGets(env).length === 2,
    JSON.stringify(modelsGets(env).map(function (e) { return e.path; })));
  check("the switches become writable", inputs(env.dom).every(function (n) { return !n.hasAttribute("disabled"); }));
  check("the read-only marker is cleared",
    env.dom.document.querySelector("[data-ai-models-body]").getAttribute("data-ai-models-readonly") === "false");
  var offHint = env.dom.document.querySelector("[data-ai-models-off-hint]");
  check("the real rule replaces the preview note", offHint.hidden === false &&
    offHint.textContent.indexOf("refused as switched off") >= 0, offHint && offHint.textContent);

  var opus = inputBy(env.dom, "opus");
  opus.checked = true;
  opus.dispatch("change");
  env.runTimers();
  await flush();
  await flush();
  var puts = putsOf(env);
  check("the first write happens only after linking", puts.length === 1,
    JSON.stringify(puts.map(function (e) { return e.path; })));
  check("and it uses the documented body",
    puts.length === 1 && JSON.stringify(JSON.parse(puts[0].body)) === '{"enabled":["default","opus"]}',
    puts.length ? puts[0].body : "-");
  check("the counter comes back with the write path", text(env, "[data-ai-models-count]") === "2 of 3 on",
    text(env, "[data-ai-models-count]"));
}

async function scenarioUnlinkedEmptyCatalogue() {
  console.log("-- unlinked and no catalogue: the old sentence, no invented rows --");
  var env = boot(
    [{ provider: "antigravity", status: "unlinked" }],
    { "/api/ai-accounts/antigravity/models": { body: { provider: "antigravity", models: [] } } }
  );
  env.load();
  await flush();
  await flush();

  check("no row is invented", inputs(env.dom).length === 0);
  var box = env.dom.document.querySelector('[data-ai-models="antigravity"]');
  var body = box && box.querySelector("[data-ai-models-body]");
  check("the sentence names the missing account",
    body && body.textContent.trim().indexOf("No account is linked for this agent yet.") === 0,
    body && body.textContent.trim());
  check("still no write", putsOf(env).length === 0);
}

function scenarioServerFacts() {
  console.log("-- the states this test relies on, read from the server --");
  var handlers = read(path.join(REPO, "botserver", "src", "main_module", "routes", "ai_accounts", "models.rs"));
  var store = read(path.join(REPO, "botserver", "src", "core", "ai_accounts", "models.rs"));
  var accounts = read(path.join(REPO, "botserver", "src", "core", "ai_accounts", "db.rs"));
  var migration = read(path.join(REPO, "botserver", "migrations", "6.8.4-user-llm-accounts", "up.sql"));

  var listBody = handlers.slice(handlers.indexOf("pub async fn list_models"), handlers.indexOf("pub async fn save_models"));
  check("GET models has no linked check, so the catalogue answers while unlinked",
    listBody.indexOf("linked_account") < 0 && listBody.indexOf("is_linked") < 0, listBody.slice(0, 80));
  check("an unlisted provider is rendered by the panel as status unlinked",
    accounts.indexOf('"status": "unlinked"') >= 0 || accounts.indexOf('"status": "unlinked",') >= 0);
  check("the chat menu only takes models of a linked account",
    store.indexOf("super::linked_account(pool, user_id, provider)?;") >= 0);
  check("a PUT while unlinked would insert a row that defaults to status 'unlinked'",
    store.indexOf("INSERT INTO user_llm_accounts (user_id, provider, metadata, updated_at)") >= 0 &&
      migration.indexOf("status TEXT NOT NULL DEFAULT 'unlinked'") >= 0);
  var markLinked = accounts.slice(accounts.indexOf("pub fn mark_linked"), accounts.indexOf("pub fn is_subscription_provider"));
  check("mark_linked keeps metadata, so a pre-link choice would survive",
    markLinked.indexOf("ON CONFLICT (user_id, provider) DO UPDATE SET") >= 0 &&
      markLinked.indexOf("metadata") < 0,
    "mark_linked must not touch metadata");
}

function scenarioCatalogs() {
  console.log("-- the three new keys exist in every catalog --");
  var moduleSource = read(path.join(SETTINGS, "settings-ai-agent-models.js"));
  var keys = ["settings-ai-models-preview-title", "settings-ai-models-preview-tip", "settings-ai-models-preview-hint"];
  keys.forEach(function (key) {
    check("the module asks for " + key + " through gbT", moduleSource.indexOf('t("' + key + '"') >= 0);
  });
  var missing = [];
  LOCALE_IDS.forEach(function (loc) {
    var catalog = read(path.join(LOCALES, loc, "ui-settings.ftl"));
    keys.forEach(function (key) {
      if (catalog.indexOf("\n" + key + " = ") < 0) missing.push(loc + ":" + key);
    });
  });
  check("all " + keys.length + " keys in all " + LOCALE_IDS.length + " catalogs", missing.length === 0, missing.join(", "));
  // i18n: the sentences may only reach the DOM through gbT(key, fallback) —
  // every preview string is a key plus an English fallback, never a literal.
  var fallbacks = keys.filter(function (key) {
    return new RegExp('t\\("' + key + '", "[^"]+"').test(moduleSource);
  });
  check("every preview sentence is passed to gbT with an English fallback",
    fallbacks.length === keys.length, keys.filter(function (k) { return fallbacks.indexOf(k) < 0; }).join(", "));
  check("no literal text is written into the panel", !/textContent\s*=\s*"/.test(moduleSource));
}

(async function main() {
  await scenarioPreview();
  await scenarioConnecting();
  await scenarioLinkedAfterPreview();
  await scenarioUnlinkedEmptyCatalogue();
  scenarioServerFacts();
  scenarioCatalogs();
  console.log("=".repeat(64));
  console.log("TOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
  console.log("=".repeat(64));
  process.exitCode = FAIL === 0 ? 0 : 1;
})().catch(function (error) {
  console.error("[FAIL] harness crashed: " + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
