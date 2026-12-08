"use strict";

// Stub-DOM UI test for #3236, bullet 1: "model/provider/url/key already
// editable — verified by a UI test; key stored in Vault only".
//
// Plain Node: no browser, no network. The page markup is parsed from
// partials/12_model.html, the modules that save from that page run over a
// minimal DOM, and `fetch` records every request so the test can say exactly
// which endpoint received the API key. The server side is read from the Rust
// router, so the UI and the server cannot drift apart unnoticed.

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var SUITE = path.resolve(__dirname, "..");
var SETTINGS = path.join(SUITE, "settings");
var REPO = path.resolve(SUITE, "..", "..", "..");

var PASS = 0;
var FAIL = 0;
function check(name, ok, detail) {
  if (ok) { PASS++; console.log("[PASS] " + name); }
  else { FAIL++; console.log("[FAIL] " + name + (detail ? " — " + detail : "")); }
}
function info(text) { console.log("[INFO] " + text); }
function read(file) { return fs.readFileSync(file, "utf8"); }
function lines(file) { return read(file).split(/\r?\n/).length; }
function flush() {
  return new Promise(function (resolve) {
    var left = 6;
    (function tick() { if (left-- <= 0) return resolve(); setImmediate(tick); })();
  });
}

// ── stub DOM ──────────────────────────────────────────────────────────────
// Just enough for a settings panel: ids registered by `innerHTML` and by the
// page markup, class filtering for `querySelectorAll(".mdl-mode")`, click
// handlers. Nothing renders; the values the modules write are the assertions.
function attrMap(text) {
  var out = {};
  var re = /([a-zA-Z_:][-a-zA-Z0-9_:.]*)(?:="([^"]*)")?/g;
  var m;
  while ((m = re.exec(text || ""))) out[m[1].toLowerCase()] = m[2] == null ? "" : m[2];
  return out;
}

function makeDom() {
  var byId = {};

  function collect(nodes, selector) {
    var sel = String(selector || "");
    if (sel.charAt(0) === ".") {
      var cls = sel.slice(1);
      return nodes.filter(function (n) { return (" " + n.className + " ").indexOf(" " + cls + " ") >= 0; });
    }
    if (sel.charAt(0) === "#") {
      var hit = byId[sel.slice(1)];
      return hit ? [hit] : [];
    }
    return [];
  }
  function all() {
    return Object.keys(byId).map(function (k) { return byId[k]; });
  }

  function element(tag, attrs) {
    var a = attrs || {};
    var el = {
      tagName: String(tag || "div").toUpperCase(),
      attrs: a,
      id: a.id || "",
      className: a.class || "",
      children: [],
      handlers: {},
      dataset: {},
      style: {},
      hidden: Object.prototype.hasOwnProperty.call(a, "hidden"),
      disabled: Object.prototype.hasOwnProperty.call(a, "disabled"),
      value: Object.prototype.hasOwnProperty.call(a, "value") ? a.value : "",
      checked: Object.prototype.hasOwnProperty.call(a, "checked"),
      textContent: "",
      classList: { add: function () {}, remove: function () {}, contains: function () { return false; }, toggle: function () {} },
      setAttribute: function (key, value) { this.attrs[key] = String(value); },
      getAttribute: function (key) { return Object.prototype.hasOwnProperty.call(this.attrs, key) ? this.attrs[key] : null; },
      hasAttribute: function (key) { return Object.prototype.hasOwnProperty.call(this.attrs, key); },
      removeAttribute: function (key) { delete this.attrs[key]; },
      addEventListener: function (type, fn) { (this.handlers[type] = this.handlers[type] || []).push(fn); },
      removeEventListener: function () {},
      focus: function () {},
      blur: function () {},
      dispatch: function (type) {
        var self = this;
        (this.handlers[type] || []).forEach(function (fn) {
          fn({ currentTarget: self, target: self, preventDefault: function () {} });
        });
      },
      click: function () { this.dispatch("click"); },
      querySelector: function (selector) { return collect(all(), selector)[0] || null; },
      querySelectorAll: function (selector) { return collect(this.children, selector); },
      contains: function () { return false; }
    };
    Object.defineProperty(el, "innerHTML", {
      get: function () { return this._html || ""; },
      set: function (value) {
        this._html = String(value == null ? "" : value);
        this.children = parse(this._html);
      }
    });
    return el;
  }

  function parse(html) {
    var out = [];
    var re = /<([a-zA-Z][a-zA-Z0-9-]*)([^>]*)>/g;
    var m;
    while ((m = re.exec(String(html || "")))) {
      var el = element(m[1], attrMap(m[2]));
      if (el.id) byId[el.id] = el;
      out.push(el);
    }
    return out;
  }

  var document = {
    readyState: "complete",
    documentElement: element("html", {}),
    body: element("body", {}),
    head: element("head", {}),
    getElementById: function (id) { return byId[id] || null; },
    querySelector: function (selector) { return collect(all(), selector)[0] || null; },
    querySelectorAll: function (selector) { return collect(all(), selector); },
    addEventListener: function () {},
    createElement: function (tag) { return element(tag, {}); }
  };

  return { document: document, parse: parse, get: function (id) { return byId[id] || null; } };
}

// ── fetch recorder ────────────────────────────────────────────────────────
function makeFetch(responses, log) {
  return function (url, options) {
    var opts = options || {};
    var entry = { path: String(url), method: opts.method || "GET", body: opts.body == null ? null : String(opts.body) };
    log.push(entry);
    var payload = responses[entry.path];
    if (typeof payload === "function") payload = payload(entry);
    payload = payload || {};
    var status = payload.status || 200;
    return Promise.resolve({
      ok: status < 400,
      status: status,
      json: function () { return Promise.resolve(payload.body === undefined ? {} : payload.body); }
    });
  };
}

function sandbox(dom, log, responses) {
  var win = {
    document: dom.document,
    location: { href: "http://localhost:3000/settings", hash: "", search: "", pathname: "/settings" },
    navigator: { language: "en" },
    confirmed: []
  };
  win.GBModal = {
    confirm: function (message, run) {
      win.confirmed.push(String(message));
      if (typeof run === "function") run();
    }
  };
  win.gbT = function (key, fallback) { return fallback || key; };
  win.window = win;
  var box = {
    window: win,
    document: dom.document,
    localStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    fetch: makeFetch(responses, log),
    URL: URL,
    Promise: Promise,
    JSON: JSON,
    Error: Error,
    String: String,
    Number: Number,
    Math: Math,
    console: console
  };
  vm.createContext(box);
  return { box: box, win: win };
}

// ── fixtures ──────────────────────────────────────────────────────────────
var KEY_SENTINEL = "sk-unit-test-3236-not-a-real-key";
var MODEL_CONFIG = {
  mode: "own_key",
  provider: "openai",
  endpoint_host: "api.openai.com",
  endpoint_scope: "external",
  model: "gpt-5-mini",
  has_key: true,
  local_runtime: {}
};
var TUNING = {
  settings: { temperature: 0.4, cache: { enabled: true, semantic: false, threshold: 0.85, ttl: 86400 } },
  defaults: { temperature: 0.7, cache: { threshold: 0.9 } },
  limits: {
    min_temperature: 0, max_temperature: 2,
    min_cache_threshold: 0.01, max_cache_threshold: 1,
    min_cache_ttl: 60, max_cache_ttl: 2592000
  },
  engine: { rows: [{ key: "llm-server-ctx-size", value: null, source: "engine" }] }
};

function loadModule(file, box) {
  vm.runInContext(read(file), box, { filename: file });
}

async function main() {
  var dom = makeDom();
  dom.parse(read(path.join(SETTINGS, "partials", "12_model.html")));

  // ── the page markup: the model card that shows model, provider and host ──
  ["model-section", "mdl-model-name", "mdl-provider", "mdl-scope", "mdl-host", "mdl-temp-card"]
    .forEach(function (id) { check("12_model.html renders #" + id, !!dom.get(id)); });
  check(
    "the page ships no key field of its own",
    read(path.join(SETTINGS, "partials", "12_model.html")).indexOf('id="mdl-key"') < 0
  );

  // ── the modules that save from this page ────────────────────────────────
  var log = [];
  var responses = {
    "/api/llm/config": { body: MODEL_CONFIG },
    "/api/llm/config/modes": { body: { modes: [{ id: "local", available: true }] } },
    "/api/ui/settings/model": { body: TUNING }
  };
  var env = sandbox(dom, log, responses);
  loadModule(path.join(SETTINGS, "settings-model.js"), env.box);
  loadModule(path.join(SETTINGS, "settings-model-tuning.js"), env.box);

  await env.win.loadModelPanel();
  await flush();

  check("panel reads GET /api/llm/config", log[0] && log[0].path === "/api/llm/config" && log[0].method === "GET");
  check("panel reads GET /api/llm/config/modes", !!(log[1] && log[1].path === "/api/llm/config/modes"));
  check("model is readable", dom.get("mdl-model-name").textContent === "gpt-5-mini", dom.get("mdl-model-name").textContent);
  check("provider is readable", dom.get("mdl-host").textContent === "openai", dom.get("mdl-host").textContent);
  check("stored key is announced, not echoed", dom.get("mdl-provider").textContent === "key stored", dom.get("mdl-provider").textContent);
  check(
    "endpoint host is readable",
    String(dom.get("mdl-scope").textContent).indexOf("api.openai.com") >= 0,
    dom.get("mdl-scope").textContent
  );

  // Pick the "your server or provider key" engine, the tab that owns the form.
  var ownTab = dom.get("mdl-modes").children.filter(function (n) {
    return n.getAttribute("data-mode") === "own_key";
  })[0];
  check("the own-key engine tab is rendered", !!ownTab);
  if (ownTab) ownTab.dispatch("click");
  check("url field rendered", !!dom.get("mdl-endpoint"));
  check("model field rendered", !!dom.get("mdl-model"));
  check("key field rendered as a password input", !!dom.get("mdl-key") && dom.get("mdl-key").getAttribute("type") === "password");
  check("url field readable", dom.get("mdl-endpoint").value === "api.openai.com", dom.get("mdl-endpoint").value);
  check("model field readable", dom.get("mdl-model").value === "gpt-5-mini", dom.get("mdl-model").value);

  // Save with a key: the body goes to the Vault-backed route.
  dom.get("mdl-endpoint").value = "https://api.example.com/v1/chat/completions";
  dom.get("mdl-model").value = "unit-model";
  dom.get("mdl-key").value = KEY_SENTINEL;
  dom.get("mdl-save").dispatch("click");
  await flush();

  var puts = log.filter(function (e) { return e.method === "PUT"; });
  var body = puts.length ? JSON.parse(puts[0].body) : {};
  check("saving posts once, to PUT /api/llm/config", puts.length === 1 && puts[0].path === "/api/llm/config", JSON.stringify(puts.map(function (e) { return e.path; })));
  check("body carries the engine switch", body.mode === "own_key", JSON.stringify(body));
  check("body carries the url", body.endpoint === "https://api.example.com/v1/chat/completions", body.endpoint);
  check("body carries the model", body.model === "unit-model", body.model);
  check("body carries the key to the Vault route", body.api_key === KEY_SENTINEL);
  check("the key field is cleared after saving", dom.get("mdl-key").value === "", dom.get("mdl-key").value);
  check("the panel reports the save", dom.get("mdl-status").textContent === "Saved. Takes effect from the next message.", dom.get("mdl-status").textContent);

  // The plain bot-config endpoint must never see it.
  var plain = log.filter(function (e) { return e.path.indexOf("/api/bots/config") >= 0; });
  var elsewhere = log.filter(function (e) { return e.body && e.body.indexOf(KEY_SENTINEL) >= 0 && e.path !== "/api/llm/config"; });
  check("nothing is posted to /api/bots/config", plain.length === 0, JSON.stringify(plain));
  check("no other endpoint receives the key", elsewhere.length === 0, JSON.stringify(elsewhere.map(function (e) { return e.path; })));

  // Negative control: the two detectors above must fire when a key really is
  // posted to the plain body, so the PASS rows are not vacuous.
  log.push({ path: "/api/bots/config", method: "PUT", body: JSON.stringify({ api_key: KEY_SENTINEL }) });
  var caught = log.filter(function (e) { return e.path.indexOf("/api/bots/config") >= 0; }).length +
    log.filter(function (e) { return e.body && e.body.indexOf(KEY_SENTINEL) >= 0 && e.path !== "/api/llm/config"; }).length;
  check("the leak detector catches a key posted to the plain body", caught === 2, String(caught));
  log.pop();

  // Saving again with an empty key must not invent one.
  dom.get("mdl-endpoint").value = "https://api.example.com/v1/chat/completions";
  dom.get("mdl-model").value = "unit-model";
  dom.get("mdl-key").value = "";
  dom.get("mdl-save").dispatch("click");
  await flush();
  var lastPut = log.filter(function (e) { return e.method === "PUT"; }).slice(-1)[0];
  var lastBody = lastPut ? JSON.parse(lastPut.body) : {};
  check("an empty key field sends no api_key", !Object.prototype.hasOwnProperty.call(lastBody, "api_key"), JSON.stringify(lastBody));

  // ── the sampling/cache module that shares the page ──────────────────────
  log.length = 0;
  await env.win.loadModelTuning();
  await flush();
  check("tuning card reads GET /api/ui/settings/model", log[0] && log[0].path === "/api/ui/settings/model");
  check("stored temperature is shown", dom.get("mdl-temperature").value === "0.4", dom.get("mdl-temperature").value);
  check("stored threshold is shown", dom.get("mdl-cache-threshold").value === "0.85", dom.get("mdl-cache-threshold").value);
  check("derived engine rows are rendered", dom.get("mdl-derived-rows").innerHTML.indexOf("llm-server-ctx-size") >= 0);

  // A key sitting in the form must not travel with a tuning save.
  dom.get("mdl-key").value = KEY_SENTINEL;
  dom.get("mdl-temperature").value = "0.9";
  log.length = 0;
  dom.get("mdl-temp-save").dispatch("click");
  await flush();
  var tempBody = log.length ? JSON.parse(log[0].body) : {};
  check("temperature save posts to PUT /api/ui/settings/model", log[0] && log[0].path === "/api/ui/settings/model" && log[0].method === "PUT");
  check("temperature body holds only the temperature", JSON.stringify(tempBody) === JSON.stringify({ temperature: 0.9 }), JSON.stringify(tempBody));

  dom.get("mdl-cache-enabled").checked = true;
  dom.get("mdl-cache-semantic").checked = false;
  dom.get("mdl-cache-threshold").value = "0.8";
  dom.get("mdl-cache-ttl").value = "3600";
  log.length = 0;
  dom.get("mdl-cache-save").dispatch("click");
  await flush();
  var cacheBody = log.length ? JSON.parse(log[0].body) : {};
  check(
    "cache body holds only the four cache keys",
    JSON.stringify(Object.keys(cacheBody).sort()) === JSON.stringify(["cache_enabled", "cache_semantic", "cache_threshold", "cache_ttl"]),
    JSON.stringify(cacheBody)
  );
  check("cache body keeps the stored values", cacheBody.cache_enabled === true && cacheBody.cache_threshold === 0.8 && cacheBody.cache_ttl === 3600, JSON.stringify(cacheBody));
  check(
    "no tuning body carries the key value",
    [JSON.stringify(tempBody), JSON.stringify(cacheBody)].every(function (text) { return text.indexOf(KEY_SENTINEL) < 0; })
  );

  // ── server contract: same endpoint, and the key lands in Vault ──────────
  var modelConfig = read(path.join(REPO, "botserver/crates/botsettings/src/model_config/mod.rs"));
  var routeLine = modelConfig.split(/\r?\n/).filter(function (line) {
    return line.indexOf('.route("/api/llm/config", put(handle_put_config))') >= 0;
  })[0];
  info("server route: " + (routeLine || "missing").trim());
  check("the server registers PUT /api/llm/config", !!routeLine);
  check(
    "the server writes the key through Vault (put_secret)",
    modelConfig.indexOf("put_secret(CENTRAL_LLM_PATH") >= 0 && modelConfig.indexOf("put_secret(&bot_path") >= 0
  );
  // The plain form handler owns name/description/tabs + llm-model/url and the
  // two platform credentials; it never reads an LLM key, so the plain body
  // cannot carry one even if a client sent it.
  var botConfig = read(path.join(REPO, "botserver/src/main_module/routes/bot_tree/handle_bot_config_get.rs"));
  var keyField = botConfig.match(/\bllm[-_]key\b|\bapi_key\b/);
  check("the plain PUT /api/bots/config reads no LLM key field", !keyField, keyField && keyField[0]);
  var settingsFiles = fs.readdirSync(SETTINGS).filter(function (name) { return /\.js$/.test(name); });
  var offenders = settingsFiles.filter(function (name) {
    return read(path.join(SETTINGS, name)).indexOf("/api/bots/config") >= 0;
  });
  check("no settings module even names /api/bots/config", offenders.length === 0, offenders.join(", "));
  check(
    "the live own-key form saves through putConfig",
    read(path.join(SETTINGS, "settings-model-providers.js")).indexOf("C.saveConfig(body") >= 0
  );

  // ── hygiene ─────────────────────────────────────────────────────────────
  check("this test stays under 450 lines", lines(__filename) < 450, String(lines(__filename)));
  check("this test loads no CDN", !/(https?:)?\/\/(cdn|unpkg|jsdelivr)/i.test(read(__filename)));
  [path.join(SETTINGS, "settings-model.js"), path.join(SETTINGS, "settings-model-tuning.js")].forEach(function (file) {
    check("under 450 lines: " + path.basename(file), lines(file) < 450, String(lines(file)));
  });

  console.log("=".repeat(64));
  console.log("TOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
  console.log("=".repeat(64));
  process.exitCode = FAIL === 0 ? 0 : 1;
}

main().catch(function (error) {
  console.error("webtest-settings-model-key: crashed — " + (error && error.stack || error));
  process.exitCode = 1;
});
