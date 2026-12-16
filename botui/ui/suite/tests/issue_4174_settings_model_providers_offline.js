"use strict";

// Offline regression for #4174: Settings > Model own-key picker shows the saved
// URL (organization server), loads provider models into the model combo, keeps
// the saved model merged, keeps "Other model…" as the manual fallback, lets
// test/fetch use a stored key, and ships every provider string in the ten
// locale catalogs. Plain Node, stub DOM, no network, no browser.

var fs = require("fs");
var path = require("path");
var vm = require("vm");

var SUITE = path.resolve(__dirname, "..");
var SETTINGS = path.join(SUITE, "settings");
var REPO = path.resolve(SUITE, "..", "..", "..");
var LOCALES = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

var PASS = 0;
var FAIL = 0;
function check(name, ok, detail) {
  if (ok) { PASS++; console.log("[PASS] " + name); }
  else { FAIL++; console.log("[FAIL] " + name + (detail ? " — " + detail : "")); }
}
function read(file) { return fs.readFileSync(file, "utf8"); }
function lines(file) { return read(file).split(/\r?\n/).length; }
function flush() {
  var p = Promise.resolve();
  for (var i = 0; i < 16; i++) p = p.then(function () {});
  return p;
}

function decode(value) {
  return String(value == null ? "" : value)
    .replace(/&quot;/g, '"').replace(/&#39;/g, "'")
    .replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&");
}

function makeDom() {
  var byId = {};
  function attrMap(text) {
    var out = {};
    var re = /([a-zA-Z_:][-a-zA-Z0-9_:.]*)(?:="([^"]*)")?/g;
    var m;
    while ((m = re.exec(text || ""))) out[m[1].toLowerCase()] = m[2] == null ? "" : decode(m[2]);
    return out;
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
  function walk(node, out) {
    (node.children || []).forEach(function (child) {
      out.push(child);
      walk(child, out);
    });
    return out;
  }
  function matches(el, token) {
    if (token.charAt(0) === ".") {
      return (" " + el.className + " ").indexOf(" " + token.slice(1) + " ") >= 0;
    }
    if (token.charAt(0) === "#") return el.id === token.slice(1);
    return el.tagName === token.toUpperCase();
  }
  function find(node, selector) {
    if (String(selector).charAt(0) === "#") {
      var hit = byId[selector.slice(1)];
      return hit ? [hit] : [];
    }
    var tokens = String(selector || "").trim().split(/\s+/);
    var last = tokens[tokens.length - 1];
    return walk(node, []).filter(function (el) { return matches(el, last); });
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
      classList: {
        contains: function (cls) { return (" " + el.className + " ").indexOf(" " + cls + " ") >= 0; },
        add: function () {}, remove: function () {}, toggle: function () {}
      },
      setAttribute: function (key, value) { this.attrs[key] = String(value); },
      getAttribute: function (key) { return Object.prototype.hasOwnProperty.call(this.attrs, key) ? this.attrs[key] : null; },
      hasAttribute: function (key) { return Object.prototype.hasOwnProperty.call(this.attrs, key); },
      removeAttribute: function (key) { delete this.attrs[key]; },
      addEventListener: function (type, fn) { (this.handlers[type] = this.handlers[type] || []).push(fn); },
      removeEventListener: function () {},
      focus: function () {}, blur: function () {},
      dispatch: function (type) {
        var self = this;
        (this.handlers[type] || []).forEach(function (fn) {
          fn({ currentTarget: self, target: self, preventDefault: function () {} });
        });
      },
      click: function () { this.dispatch("click"); },
      querySelector: function (selector) { return find(this, selector)[0] || null; },
      querySelectorAll: function (selector) { return find(this, selector); },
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
  var document = {
    readyState: "complete",
    documentElement: element("html", {}),
    body: element("body", {}),
    head: element("head", {}),
    getElementById: function (id) { return byId[id] || null; },
    querySelector: function (selector) { return find(this.documentElement, selector)[0] || null; },
    querySelectorAll: function (selector) { return find(this.documentElement, selector); },
    addEventListener: function () {},
    createElement: function (tag) { return element(tag, {}); }
  };
  return { document: document, get: function (id) { return byId[id] || null; } };
}

function makeFetch(log, handler) {
  return function (url, options) {
    var opts = options || {};
    var entry = { path: String(url), method: opts.method || "GET", body: opts.body == null ? null : String(opts.body) };
    log.push(entry);
    var payload = handler(entry) || {};
    var status = payload.status || 200;
    return Promise.resolve({
      ok: status < 400,
      status: status,
      json: function () { return Promise.resolve(payload.body === undefined ? {} : payload.body); }
    });
  };
}

function makeEnv(handler) {
  var dom = makeDom();
  var log = [];
  var saved = [];
  var fetch = makeFetch(log, handler || function () { return { body: {} }; });
  var win = {
    document: dom.document,
    location: { href: "http://localhost:3000/settings", hash: "", search: "", pathname: "/settings" },
    navigator: { language: "en" }
  };
  win.gbT = function (key, fallback) { return fallback || key; };
  win.window = win;
  var box = {
    window: win, document: dom.document,
    localStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    fetch: fetch, URL: URL, Promise: Promise, JSON: JSON, Error: Error,
    String: String, Number: Number, Math: Math, console: console
  };
  vm.createContext(box);
  vm.runInContext(read(path.join(SETTINGS, "settings-model-providers.js")), box, {
    filename: path.join(SETTINGS, "settings-model-providers.js")
  });
  function json(url, options) {
    return fetch(url, options).then(function (response) {
      return response.json().catch(function () { return {}; }).then(function (body) {
        if (!response.ok) {
          var err = new Error(body.error || "HTTP " + response.status);
          err.status = response.status;
          throw err;
        }
        return body;
      });
    });
  }
  var callbacks = {
    t: function (key, fallback) { return fallback || key; },
    esc: function (value) {
      return String(value == null ? "" : value)
        .replace(/&/g, "&amp;").replace(/</g, "&lt;")
        .replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    },
    json: json,
    saveConfig: function (body, button) { saved.push({ body: JSON.parse(JSON.stringify(body)), button: button }); }
  };
  return {
    dom: dom, log: log, saved: saved, win: win,
    detail: dom.document.createElement("div"),
    provider: function (cfg) {
      win.GBSettingsProviders.render(this.detail, { cfg: cfg }, callbacks);
    }
  };
}

function row(env, provider) {
  var nodes = env.detail.children.filter(function (el) {
    return (" " + el.className + " ").indexOf(" gb-prov-row ") >= 0;
  });
  return nodes.filter(function (el) { return el.getAttribute("data-prov") === provider; })[0] || null;
}

function options(select) {
  return (select ? select.children : []).map(function (el) { return el.getAttribute("value"); });
}

async function main() {
  var providersFile = path.join(SETTINGS, "settings-model-providers.js");
  var keyModelsFile = path.join(SETTINGS, "settings-model-key-models.js");
  var providersSrc = read(providersFile);
  var keyModelsSrc = read(keyModelsFile);
  var modelSrc = read(path.join(SETTINGS, "settings-model.js"));
  var modelMod = read(path.join(REPO, "botserver/crates/botsettings/src/model_config/mod.rs"));
  var accountsRs = read(path.join(REPO, "botserver/crates/botsettings/src/model_config/accounts.rs"));

  // ── source / server contract ───────────────────────────────────────────
  check("own-key picker posts /api/llm/accounts/models",
    providersSrc.indexOf('C.json("/api/llm/accounts/models", { method: "POST"') >= 0);
  check("saved endpoint is prefilled from GET /api/llm/config endpoint",
    providersSrc.indexOf("cfg.endpoint || cfg.endpoint_host") >= 0);
  check("GET /api/llm/config returns the saved endpoint URL",
    /"endpoint":\s*url/.test(modelMod));
  check("server registers POST /api/llm/accounts/models",
    accountsRs.indexOf('.route("/api/llm/accounts/models", routing::post(handle_models))') >= 0);
  check("custom-provider model lookup uses the saved account key",
    accountsRs.indexOf("select_key(&load().await, &req.url, Some(&req.id))") >= 0);
  check("connection test falls back to a saved account key",
    read(path.join(REPO, "botserver/crates/botsettings/src/model_config/test_endpoint.rs"))
      .indexOf("key_for_host_or_provider") >= 0);
  check("per-key model discovery accepts a stored key",
    keyModelsSrc.indexOf("ctx.storedKey") >= 0 && keyModelsSrc.indexOf("account.has_key") >= 0);
  check("legacy own-key fallback shows the saved endpoint URL",
    modelSrc.indexOf("cfg.endpoint || cfg.endpoint_host") >= 0);

  // ── locales: every provider/model string in all ten catalogs ───────────
  var used = {};
  var re = /\bt\("([a-z0-9-]+)"/g;
  var m;
  [providersSrc, keyModelsSrc].forEach(function (src) {
    while ((m = re.exec(src))) used[m[1]] = true;
  });
  var descRe = /dk:\s*"([a-z0-9-]+)"/g;
  while ((m = descRe.exec(providersSrc))) used[m[1]] = true;
  var keys = Object.keys(used).sort();
  check("provider picker has localizable keys", keys.length > 40, String(keys.length));
  var enCatalog = read(path.join(REPO, "botlib/locales/en/ui-settings.ftl"));
  var enIntro = (enCatalog.match(/^mdl-prov-intro = (.+)$/m) || [])[1] || "";
  LOCALES.forEach(function (locale) {
    var catalog = read(path.join(REPO, "botlib/locales", locale, "ui-settings.ftl"));
    var missing = keys.filter(function (key) {
      return !new RegExp("^" + key + " = .+", "m").test(catalog);
    });
    check("provider strings complete: " + locale, missing.length === 0, missing.join(", "));
    if (locale !== "en") {
      var intro = (catalog.match(/^mdl-prov-intro = (.+)$/m) || [])[1] || "";
      check("provider strings translated: " + locale, intro.length > 0 && intro !== enIntro);
    }
  });

  // ── saved organization server: prefill, loaded models, saved merge ─────
  var modelsCalls = [];
  var testCalls = [];
  var env = makeEnv(function (entry) {
    if (entry.path === "/api/llm/accounts/models") {
      modelsCalls.push(JSON.parse(entry.body));
      return { body: { models: ["org-model-a", "org-model-b"] } };
    }
    if (entry.path === "/api/llm/config/test") {
      testCalls.push(JSON.parse(entry.body));
      return { body: { reachable: true, model_responded: true, latency_ms: 42 } };
    }
    return { body: {} };
  });
  var orgEndpoint = "https://llm.internal.example/v1/chat/completions";
  env.provider({
    mode: "own_key", endpoint: orgEndpoint, endpoint_host: "llm.internal.example",
    endpoint_scope: "network", model: "saved-org-model", has_key: true, has_account_key: false
  });
  var orgRow = row(env, "org");
  check("organization server row is present and active",
    !!orgRow && (" " + orgRow.className + " ").indexOf(" is-on ") >= 0);
  if (orgRow) orgRow.dispatch("click");
  await flush();
  check("saved organization URL is prefilled",
    env.dom.get("gbProvUrl") && env.dom.get("gbProvUrl").value === orgEndpoint,
    env.dom.get("gbProvUrl") && env.dom.get("gbProvUrl").value);
  check("saved organization endpoint is sent to POST /api/llm/accounts/models",
    modelsCalls.some(function (req) { return req.id === "org" && req.url === orgEndpoint && !req.api_key; }),
    JSON.stringify(modelsCalls));
  var select = env.dom.get("gbProvModel");
  var opts = options(select);
  check("fetched models fill the model combo", opts.indexOf("org-model-a") >= 0 && opts.indexOf("org-model-b") >= 0, JSON.stringify(opts));
  check("saved model stays merged and selected", opts.indexOf("saved-org-model") >= 0 && select.value === "saved-org-model", select.value + " " + JSON.stringify(opts));
  check("manual fallback option is kept", opts.indexOf("__other") >= 0);

  // ── "Other model…" manual fallback + save ──────────────────────────────
  select.value = "__other";
  select.dispatch("change");
  var other = env.dom.get("gbProvModelOther");
  check("choosing Other model reveals manual entry", other.hidden === false);
  other.value = "manual-org-model";
  env.dom.get("gbProvSave").dispatch("click");
  await flush();
  var savedBody = env.saved.length ? env.saved[0].body : {};
  check("manual model saves with the saved endpoint",
    env.saved.length === 1 && savedBody.mode === "own_key" &&
    savedBody.endpoint === orgEndpoint && savedBody.model === "manual-org-model" &&
    !Object.prototype.hasOwnProperty.call(savedBody, "api_key"), JSON.stringify(savedBody));

  // ── test connection uses the stored key (empty key field) ──────────────
  env.dom.get("gbProvKey").value = "";
  env.dom.get("gbProvTest").dispatch("click");
  await flush();
  check("test connection is allowed with a stored key",
    testCalls.length === 1 && testCalls[0].endpoint === orgEndpoint &&
    testCalls[0].model === "manual-org-model" &&
    !Object.prototype.hasOwnProperty.call(testCalls[0], "api_key"), JSON.stringify(testCalls));
  check("test connection reports success",
    env.dom.get("gbProvMsg").innerHTML.indexOf("Reachable, latency 42 ms") >= 0,
    env.dom.get("gbProvMsg").innerHTML);
  check("test connection also refreshes the model combo",
    modelsCalls.length >= 2);

  // ── keyless organization server still auto-loads its models ───────────
  var keylessCalls = [];
  var envKeyless = makeEnv(function (entry) {
    if (entry.path === "/api/llm/accounts/models") {
      keylessCalls.push(JSON.parse(entry.body));
      return { body: { models: ["local-model-one", "local-model-two"] } };
    }
    return { body: {} };
  });
  var keylessEndpoint = "http://192.168.50.10:8000/v1/chat/completions";
  envKeyless.provider({
    mode: "own_key", endpoint: keylessEndpoint, endpoint_host: "192.168.50.10",
    endpoint_scope: "network", model: "", has_key: false, has_account_key: false
  });
  var keylessRow = row(envKeyless, "org");
  if (keylessRow) keylessRow.dispatch("click");
  await flush();
  check("keyless organization URL is prefilled",
    envKeyless.dom.get("gbProvUrl") && envKeyless.dom.get("gbProvUrl").value === keylessEndpoint);
  check("keyless organization server auto-loads models",
    keylessCalls.some(function (req) { return req.id === "org" && req.url === keylessEndpoint; }),
    JSON.stringify(keylessCalls));
  var keylessSelect = envKeyless.dom.get("gbProvModel");
  check("keyless fetched model is selected when no saved model exists",
    keylessSelect && keylessSelect.value === "local-model-one" && options(keylessSelect).indexOf("__other") >= 0,
    keylessSelect && keylessSelect.value);

  // ── saved provider: saved model merged, stored key works for test/fetch ─
  var providerCalls = [];
  var providerTests = [];
  var envProvider = makeEnv(function (entry) {
    if (entry.path === "/api/llm/accounts/models") {
      providerCalls.push(JSON.parse(entry.body));
      return { body: { models: ["gpt-5-mini", "gpt-5.6-sol"] } };
    }
    if (entry.path === "/api/llm/config/test") {
      providerTests.push(JSON.parse(entry.body));
      return { body: { reachable: true, model_responded: true, latency_ms: 9 } };
    }
    return { body: {} };
  });
  envProvider.provider({
    mode: "own_key", endpoint: "https://api.openai.com/v1/chat/completions",
    endpoint_host: "api.openai.com", endpoint_scope: "external",
    model: "custom-saved-model", has_key: true, has_account_key: false
  });
  var openaiRow = row(envProvider, "openai");
  check("saved provider row is present and active",
    !!openaiRow && (" " + openaiRow.className + " ").indexOf(" is-on ") >= 0);
  if (openaiRow) openaiRow.dispatch("click");
  await flush();
  var providerSelect = envProvider.dom.get("gbProvModel");
  var providerOpts = options(providerSelect);
  check("saved provider model is merged with fetched models",
    providerOpts.indexOf("custom-saved-model") >= 0 && providerOpts.indexOf("gpt-5-mini") >= 0 &&
    providerSelect.value === "custom-saved-model", JSON.stringify(providerOpts));
  check("provider model discovery posts provider id and URL",
    providerCalls.some(function (req) {
      return req.id === "openai" && req.url === "https://api.openai.com/v1/chat/completions" && !req.api_key;
    }), JSON.stringify(providerCalls));
  envProvider.dom.get("gbProvKey").value = "";
  envProvider.dom.get("gbProvTest").dispatch("click");
  await flush();
  check("saved provider test connection works without re-typing the key",
    providerTests.length === 1 &&
    providerTests[0].endpoint === "https://api.openai.com/v1/chat/completions" &&
    providerTests[0].model === "custom-saved-model" &&
    !Object.prototype.hasOwnProperty.call(providerTests[0], "api_key"), JSON.stringify(providerTests));

  // ── hygiene ────────────────────────────────────────────────────────────
  [providersFile, keyModelsFile, __filename].forEach(function (file) {
    check("under 450 lines: " + path.basename(file), lines(file) < 450, String(lines(file)));
  });
  check("this test loads no CDN", !/(https?:)?\/\/(cdn|unpkg|jsdelivr)/i.test(read(__filename)));

  console.log("=".repeat(64));
  console.log("TOTAL: " + (PASS + FAIL) + " | PASS: " + PASS + " | FAIL: " + FAIL);
  console.log("=".repeat(64));
  process.exitCode = FAIL === 0 ? 0 : 1;
}

main().catch(function (error) {
  console.error("issue_4174_settings_model_providers_offline: crashed — " + (error && error.stack || error));
  process.exitCode = 1;
});
