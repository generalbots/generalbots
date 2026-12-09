"use strict";
// Offline harness for the translation workspace (#3096). Runs the shipped
// modules in a Node vm with stubbed browser globals: no server, no browser.
var fs = require("fs");
var path = require("path");
var vm = require("vm");
var h = require("./00_harness");

var MODULES = [
  "translation/modules/01_state.js",
  "translation/modules/02_api.js",
  "translation/modules/03_render.js",
  "translation/modules/04_events.js",
  "translation/modules/05_actions.js",
  "translation/modules/06_run.js",
  "translation/modules/99_init.js",
];

var LOCALES = ["en", "pt-BR", "es", "fr", "de", "it", "ru", "ja", "ko", "zh-CN"];

function catalog(locale) {
  var file = path.resolve(
    h.SUITE_DIR, "..", "..", "..", "botlib", "locales", locale, "translation.ftl"
  );
  var text = fs.readFileSync(file, "utf8");
  var keys = {};
  text.split("\n").forEach(function (line) {
    var match = /^([A-Za-z0-9_.-]+)\s*=\s*(.*)$/.exec(line);
    if (match) keys[match[1]] = match[2];
  });
  return keys;
}

function appSandbox() {
  var doc = h.makeDocument({
    readyState: "complete",
    ids: [
      "trBudget", "trStatus", "trSourceLang", "trTargetLang", "trStrategy",
      "trStrategyHint", "trGlossaryList", "trDrafts", "trDraftMeta", "trSegments",
      "trVersions", "trDetected",
    ],
  });
  var sandbox = {
    document: doc,
    console: { warn: function () {}, error: function () {}, log: function () {} },
    setTimeout: setTimeout,
    clearTimeout: clearTimeout,
    JSON: JSON,
    Date: Date,
    Math: Math,
    Promise: Promise,
    URL: URL,
    Blob: function (parts, opts) { this.parts = parts; this.opts = opts; },
    fetch: function () { return Promise.reject(new Error("offline")); },
    localStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    sessionStorage: { getItem: function () { return null; }, setItem: function () {}, removeItem: function () {} },
    gbT: function (key, fallback) { return fallback === undefined ? key : fallback; },
  };
  sandbox.window = sandbox;
  sandbox.window.addEventListener = function () {};
  return sandbox;
}

function loadAll() {
  var sandbox = appSandbox();
  h.loadScript(MODULES[0], sandbox);
  ["02_api.js", "03_render.js", "04_events.js", "05_actions.js", "06_run.js"].forEach(function (name) {
    h.loadScript("translation/modules/" + name, sandbox);
  });
  return sandbox;
}

h.test("[TRANSLATION] files exist", function () {
  ["translation/translation.html", "translation/translation.css", "translation/translation-review.css"]
    .forEach(function (file) {
      h.assert(h.fileExists(file), file + " missing");
    });
  MODULES.forEach(function (file) {
    h.assert(h.fileExists(file), file + " missing");
  });
});

h.test("[TRANSLATION] every module parses", function () {
  MODULES.forEach(function (file) {
    new vm.Script(h.readFile(file), { filename: file });
  });
});

h.test("[TRANSLATION] every data-i18n key is in the en catalog", function () {
  var keys = catalog("en");
  var html = h.readFile("translation/translation.html");
  var found = html.match(/data-i18n(?:-[a-z-]+)?="([^"]+)"/g) || [];
  h.assert(found.length > 20, "expected the shell to be fully keyed, got " + found.length);
  found.forEach(function (attr) {
    var key = attr.replace(/^[^=]+="/, "").replace(/"$/, "");
    h.assert(keys[key], "key not authored in en catalog: " + key);
  });
});

h.test("[TRANSLATION] every key the modules ask for is in the en catalog", function () {
  var keys = catalog("en");
  var used = {};
  MODULES.forEach(function (file) {
    var src = h.readFile(file);
    var re = /(?:A\.t|t|window\.gbT)\(\s*"(translation-[a-z0-9-]+)"/g;
    var match;
    while ((match = re.exec(src)) !== null) used[match[1]] = true;
  });
  Object.keys(used).forEach(function (key) {
    h.assert(keys[key], "key not authored in en catalog: " + key);
  });
  h.assert(Object.keys(used).length >= 20, "expected the modules to ask for keys");
});

h.test("[TRANSLATION] the ten catalogs define the same keys", function () {
  var base = Object.keys(catalog("en")).sort();
  LOCALES.forEach(function (locale) {
    var keys = Object.keys(catalog(locale)).sort();
    h.assert(keys.length === base.length, locale + " has " + keys.length + " keys, en has " + base.length);
    h.assert(keys.join(",") === base.join(","), locale + " key set differs from en");
  });
});

h.test("[TRANSLATION] segment source is rendered as text, never as markup", function () {
  var sandbox = loadAll();
  var A = sandbox.GBTranslation;
  h.assert(A && A.render, "render module did not mount");
  A.state.draft = {
    id: "d1",
    title: "t",
    status: "draft",
    version: 1,
    cost_micro: 0,
    source_language: "en",
    target_language: "pt-BR",
    segments: [
      {
        id: "s1",
        position: 0,
        source: '<img src=x onerror="alert(1)">',
        target: "<script>bad()</script>",
        status: "translated",
        glossary_hits: []
      }
    ]
  };
  A.render.segments(A.state.draft);
  var html = sandbox.document.getElementById("trSegments").innerHTML;
  h.assert(html.indexOf("<img") === -1, "source markup reached the DOM");
  h.assert(html.indexOf("<script") === -1, "target markup reached the DOM");
  h.assert(html.indexOf("&lt;img") !== -1, "source was not escaped");
  h.assert(html.indexOf("&lt;script") !== -1, "target was not escaped");
});

h.test("[TRANSLATION] the budget chip names an unlimited budget at a zero cap", function () {
  var sandbox = loadAll();
  var A = sandbox.GBTranslation;
  A.render.budget({ cap_micro: 0, spent_micro: 5, remaining_micro: 0, cap_reached: false });
  var chip = sandbox.document.getElementById("trBudget");
  h.assert(chip.textContent === "Budget: unlimited", "unexpected chip: " + chip.textContent);
  A.render.budget({ cap_micro: 1000000, spent_micro: 250000, remaining_micro: 750000, cap_reached: false });
  h.assert(/0\.75/.test(chip.textContent), "remaining budget not shown: " + chip.textContent);
});

h.test("[TRANSLATION] a strategy choice explains itself in words, never a model id", function () {
  var sandbox = loadAll();
  var A = sandbox.GBTranslation;
  A.render.strategies([
    { id: "direct", name: "Direct", summary: "One pass.", cost: "lowest cost", speed: "fastest", passes: 1 }
  ]);
  var select = sandbox.document.getElementById("trStrategy");
  h.assert(select.innerHTML.indexOf("direct") !== -1, "strategy option missing");
  var hint = sandbox.document.getElementById("trStrategyHint");
  h.assert(hint.textContent.indexOf("lowest cost") !== -1, "hint does not name the cost");
});

h.test("[TRANSLATION] the stream and export actions are wired", function () {
  var sandbox = loadAll();
  var actions = sandbox.GBTranslation.actions;
  ["translate", "exportCsv", "exportText", "approve", "restore", "saveSegment"].forEach(function (name) {
    h.assert(typeof actions[name] === "function", name + " is not wired");
  });
});

h.test("[TRANSLATION] the draft list and the glossaries render from the API contract", function () {
  var sandbox = appSandbox();
  var calls = [];
  sandbox.fetch = function (url) {
    calls.push(String(url));
    var body = {};
    if (String(url).indexOf("/strategies") !== -1) {
      body = {
        strategies: [{ id: "direct", name: "Direct", summary: "One pass.", cost: "lowest cost", speed: "fastest", passes: 1 }],
        languages: [{ id: "en", label: "English" }, { id: "pt-BR", label: "Portuguese (Brazil)" }],
      };
    } else if (String(url).indexOf("/glossaries") !== -1) {
      body = { glossaries: [{ id: "g1", name: "Legal", description: "", terms: [{ source: "a", target: "b" }] }] };
    } else if (String(url).indexOf("/jobs") !== -1) {
      body = {
        drafts: [{
          id: "d1", title: "Contract", source_language: "en", target_language: "pt-BR",
          strategy: "direct", status: "draft", version: 1, segment_count: 3, cost_micro: 0,
          updated_at: "2026-12-09",
        }],
      };
    } else if (String(url).indexOf("/budget") !== -1) {
      body = { budget: { cap_micro: 0, spent_micro: 0, remaining_micro: 0, cap_reached: false } };
    }
    return Promise.resolve({
      ok: true,
      status: 200,
      text: function () { return Promise.resolve(JSON.stringify(body)); },
    });
  };
  h.loadScript(MODULES[0], sandbox);
  ["02_api.js", "03_render.js", "04_events.js", "05_actions.js", "06_run.js"].forEach(function (name) {
    h.loadScript("translation/modules/" + name, sandbox);
  });
  return sandbox.GBTranslation.actions.loadAll().then(function () {
    var drafts = sandbox.document.getElementById("trDrafts").innerHTML;
    h.assert(drafts.indexOf("Contract") !== -1, "the draft list did not render: " + drafts);
    h.assert(drafts.indexOf("pt-BR") !== -1, "the draft row lost its target language");
    var glossaries = sandbox.document.getElementById("trGlossaryList").innerHTML;
    h.assert(glossaries.indexOf("Legal") !== -1, "the glossary list did not render: " + glossaries);
    var targets = sandbox.document.getElementById("trTargetLang").innerHTML;
    h.assert(targets.indexOf("pt-BR") !== -1, "the target language picker is empty");
    h.assert(calls.length >= 4, "expected four reads, got " + calls.join(", "));
  });
});

h.test("[TRANSLATION] binding connects the buttons to the loaded actions", function () {
  var sandbox = loadAll();
  var calls = [];
  sandbox.fetch = function (url) {
    calls.push(String(url));
    return Promise.resolve({
      ok: true,
      status: 200,
      text: function () { return Promise.resolve("{}"); },
    });
  };
  sandbox.GBTranslation.events.bind();
  ["trRefresh", "trStart", "trDetect", "trGlossaryCreate", "trTranslate",
    "trCancel", "trApprove", "trExportCsv", "trExportText"].forEach(function (id) {
    var listeners = h.countListeners(sandbox.document.getElementById(id), "click");
    h.assert(listeners === 1, id + " has " + listeners + " click listeners");
  });
  sandbox.document.getElementById("trRefresh").click();
  h.assert(calls.length >= 4, "refresh did not reach the API: " + calls.join(", "));
});

h.test("[TRANSLATION] the stylesheet uses identity tokens only", function () {
  ["translation/translation.css", "translation/translation-review.css"].forEach(function (file) {
    var css = h.readFile(file).replace(/\/\*[\s\S]*?\*\//g, "");
    h.assert(!/#[0-9a-fA-F]{3,8}\b/.test(css), file + " hardcodes a hex colour");
    h.assert(!/rgba?\(/.test(css), file + " hardcodes an rgb colour");
    h.assert(css.indexOf("var(--id-") !== -1, file + " does not use the identity tokens");
  });
});
